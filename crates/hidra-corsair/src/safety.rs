//! Software mode, entered only through [`SoftwareModeGuard`].
//!
//! The guard switches a Bragi device to software mode, keeps it alive with
//! heartbeats (see `heartbeat`), and on drop undoes what it changed (key map,
//! DPI, open lighting handle) and restores hardware mode. Every live guard is also listed in a
//! process-wide registry so [`restore_all`] can undo everything from a panic
//! hook or a console/session-end handler.

use std::sync::{Arc, Mutex};

use corsair_proto::bragi::{self, Mode, Property, Resource, Status};

use hidra_core::{SharedTransport, TransportError};

/// Handle number used for short key-map writes (closed right after use).
const KEY_MAP_HANDLE: u8 = 0x01;
/// Handle kept open on the lighting resource while we show colours.
const LIGHTING_HANDLE: u8 = 0x00;

struct Entry {
    id: u64,
    transport: SharedTransport,
    target: u8,
    /// What to put back in the key map, if we changed it.
    key_map: Option<Vec<u8>>,
    lighting_open: bool,
    /// The DPI properties the mouse has and their values before our first
    /// change; empty until then.
    dpi_before: Vec<(Property, u16)>,
    packet_size: usize,
}

static REGISTRY: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static NEXT_ID: Mutex<u64> = Mutex::new(1);

fn send(t: &SharedTransport, payload: &[u8], cmd: u8) -> Result<Status, TransportError> {
    let reply = t
        .lock()
        .map_err(|_| TransportError("transport lock poisoned".into()))?
        .request(payload, &|p| p.get(1) == Some(&cmd))?;
    let r = reply.ok_or_else(|| TransportError(format!("no reply to command {cmd:#04x}")))?;
    Ok(bragi::parse_reply(&r).map_or(Status::Other(0xFF), |r| r.status))
}

fn expect_ok(t: &SharedTransport, payload: &[u8], cmd: u8, what: &str) -> Result<(), TransportError> {
    match send(t, payload, cmd)? {
        Status::Ok => Ok(()),
        s => Err(TransportError(format!("{what}: device answered {s:?}"))),
    }
}

/// Send the packets of one write.
fn write(t: &SharedTransport, packets: &[Vec<u8>], what: &str) -> Result<(), TransportError> {
    packets.iter().try_for_each(|p| expect_ok(t, p, p[1], what))
}

fn write_key_map(t: &SharedTransport, target: u8, map: &[u8], packet_size: usize) -> Result<(), TransportError> {
    expect_ok(t, &bragi::open_handle_request(target, KEY_MAP_HANDLE, Resource::KeyEnableMap), bragi::CMD_OPEN_HANDLE, "open key map")?;
    let result = write(t, &bragi::write_requests(target, KEY_MAP_HANDLE, map, packet_size), "write key map");
    // Always close the handle, even if the write failed.
    let closed = expect_ok(t, &bragi::close_handle_request(target, KEY_MAP_HANDLE), bragi::CMD_CLOSE_HANDLE, "close key map");
    result.and(closed)
}

fn write_dpi(t: &SharedTransport, target: u8, values: &[(Property, u16)]) -> Result<(), TransportError> {
    for &(prop, v) in values {
        expect_ok(t, &bragi::set_dpi_request(target, prop, v), bragi::CMD_SET, "set DPI")?;
    }
    Ok(())
}

/// Which DPI properties the mouse has, and their values: one per axis, or one
/// for both on simpler mice (olh).
fn read_dpi(t: &SharedTransport, target: u8) -> Result<Vec<(Property, u16)>, TransportError> {
    if let Some((x, y)) = get(t, target, Property::DPI_X)?.zip(get(t, target, Property::DPI_Y)?) {
        return Ok(vec![(Property::DPI_X, x), (Property::DPI_Y, y)]);
    }
    Ok(get(t, target, Property::DPI)?.map(|v| (Property::DPI, v)).into_iter().collect())
}

/// GET the live DPI (X, Y).
pub fn dpi(t: &SharedTransport, target: u8) -> Result<Option<(u16, u16)>, TransportError> {
    let v = read_dpi(t, target)?;
    Ok(v.first().zip(v.last()).map(|(x, y)| (x.1, y.1)))
}

fn restore(e: &Entry) -> Result<(), TransportError> {
    // A mouse behind a receiver may be asleep or gone. Then there is nothing
    // to undo, and each step would wait for an answer.
    if e.target != bragi::TARGET_SELF {
        send(&e.transport, &bragi::heartbeat_request(e.target), bragi::CMD_HEARTBEAT)?;
    }
    let mut first_err = None;
    if e.lighting_open {
        let _ = send(&e.transport, &bragi::close_handle_request(e.target, LIGHTING_HANDLE), bragi::CMD_CLOSE_HANDLE);
    }
    if let Err(err) = write_dpi(&e.transport, e.target, &e.dpi_before) {
        first_err = Some(err);
    }
    if let Some(normal) = &e.key_map {
        // Key-map writes may be refused outside software mode, so make sure
        // we're in it first (harmless if we already are).
        let _ = send(&e.transport, &bragi::set_mode_request(e.target, Mode::Software), bragi::CMD_SET);
        if let Err(err) = write_key_map(&e.transport, e.target, normal, e.packet_size) {
            first_err.get_or_insert(err);
        }
    }
    if let Err(err) = expect_ok(&e.transport, &bragi::set_mode_request(e.target, Mode::Hardware), bragi::CMD_SET, "hardware mode") {
        first_err.get_or_insert(err);
    }
    first_err.map_or(Ok(()), Err)
}

/// Restore every device still held in software mode. Safe to call more than
/// once; meant for panic hooks and shutdown handlers.
pub fn restore_all() {
    let entries: Vec<Entry> = REGISTRY.lock().map(|mut r| std::mem::take(&mut *r)).unwrap_or_default();
    // Last in, first out: a mouse before its receiver.
    for e in entries.iter().rev() {
        let _ = restore(e);
    }
}

pub struct SoftwareModeGuard {
    id: u64,
    transport: SharedTransport,
    target: u8,
    packet_size: usize,
    restored: bool,
}

impl SoftwareModeGuard {
    /// Switch `target` to software mode. Fails without leaving anything
    /// behind if the device refuses.
    pub fn enter(transport: SharedTransport, target: u8, packet_size: usize) -> Result<Self, TransportError> {
        let id = {
            let mut n = NEXT_ID.lock().map_err(|_| TransportError("poisoned".into()))?;
            *n += 1;
            *n
        };
        // Register first, so a crash between the SET and the push can't leak.
        REGISTRY.lock().map_err(|_| TransportError("poisoned".into()))?.push(Entry {
            id,
            transport: Arc::clone(&transport),
            target,
            key_map: None,
            lighting_open: false,
            dpi_before: Vec::new(),
            packet_size,
        });
        let guard = Self { id, transport, target, packet_size, restored: false };
        expect_ok(&guard.transport, &bragi::set_mode_request(target, Mode::Software), bragi::CMD_SET, "software mode")?;
        Ok(guard)
    }

    /// Send one heartbeat. Call at least every 20 s while holding the guard.
    pub fn heartbeat(&self) -> Result<(), TransportError> {
        send(&self.transport, &bragi::heartbeat_request(self.target), bragi::CMD_HEARTBEAT).map(|_| ())
    }

    /// Seconds since the device was last used; wireless devices only.
    pub fn idle(&self) -> Result<Option<u16>, TransportError> {
        get(&self.transport, self.target, Property::IDLE)
    }

    /// Switch a wireless device off until it is touched.
    pub fn sleep(&self) -> Result<(), TransportError> {
        expect_ok(&self.transport, &bragi::set_mode_request(self.target, Mode::Sleep), bragi::CMD_SET, "sleep")
    }

    /// Write the key enable map (1 = normal, 0 = report as event). Protected
    /// buttons are forced to 1.
    pub fn set_key_map(&self, map: &[u8], protected: &[u8]) -> Result<(), TransportError> {
        let mut m: Vec<u8> = map.iter().map(|&b| u8::from(b != 0)).collect();
        for &p in protected {
            if let Some(b) = m.get_mut(usize::from(p)) {
                *b = 1;
            }
        }
        self.set_raw_key_map(&m, vec![1; m.len()])
    }

    /// Write a key map as it is; `normal` is put back on restore.
    pub fn set_raw_key_map(&self, map: &[u8], normal: Vec<u8>) -> Result<(), TransportError> {
        self.note(|e| e.key_map = Some(normal));
        write_key_map(&self.transport, self.target, map, self.packet_size)
    }

    /// Update what `restore` has to undo. Returns `f`'s result, or `None`
    /// once the device has been restored.
    fn note<T>(&self, f: impl FnOnce(&mut Entry) -> T) -> Option<T> {
        REGISTRY.lock().ok()?.iter_mut().find(|e| e.id == self.id).map(f)
    }

    /// Show live colours, one per LED in the model's order.
    pub fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        self.write_lighting(Resource::Lighting, &bragi::planar_colors(leds))
    }

    /// The same for keyboards that want red, green and blue in turn.
    pub fn set_key_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        self.write_lighting(Resource::KeyLighting, &bragi::rgb_colors(leds))
    }

    /// The handle stays open, so a device must always get the same resource.
    fn write_lighting(&self, resource: Resource, data: &[u8]) -> Result<(), TransportError> {
        match self.note(|e| std::mem::replace(&mut e.lighting_open, true)) {
            None => return Err(TransportError("device already restored".into())),
            Some(true) => {}
            Some(false) => {
                // A crashed run may have left the handle open.
                let _ = send(&self.transport, &bragi::close_handle_request(self.target, LIGHTING_HANDLE), bragi::CMD_CLOSE_HANDLE);
                let open = bragi::open_handle_request(self.target, LIGHTING_HANDLE, resource);
                if let Err(e) = expect_ok(&self.transport, &open, bragi::CMD_OPEN_HANDLE, "open lighting") {
                    self.note(|e| e.lighting_open = false);
                    return Err(e);
                }
            }
        }
        write(&self.transport, &bragi::write_requests(self.target, LIGHTING_HANDLE, data, self.packet_size), "write lighting")
    }

    /// Make sure the device's own brightness doesn't dim our colours; effects
    /// do their own dimming. Returns true if it had to be changed. It is a
    /// stored setting, so it is written only when needed and not put back:
    /// that would wear the memory on every start and stop.
    pub fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        match get(&self.transport, self.target, Property::BRIGHTNESS)? {
            Some(b) if b != bragi::BRIGHTNESS_MAX => {
                expect_ok(&self.transport, &bragi::set_full_brightness_request(self.target), bragi::CMD_SET, "set brightness")?;
                Ok(true)
            }
            Some(_) => Ok(false),
            // Some keyboards only have four steps.
            None => match get(&self.transport, self.target, Property::COARSE_BRIGHTNESS)? {
                Some(b) if b != bragi::COARSE_BRIGHTNESS_MAX => {
                    expect_ok(&self.transport, &bragi::set_full_coarse_brightness_request(self.target), bragi::CMD_SET, "set brightness")?;
                    Ok(true)
                }
                _ => Ok(false),
            },
        }
    }

    /// Set the live DPI on both axes. The value from before the first call is
    /// put back on restore. The caller keeps `value` inside the model's range.
    pub fn set_dpi(&self, value: u16) -> Result<(), TransportError> {
        let mut known = self.note(|e| e.dpi_before.clone()).unwrap_or_default();
        if known.is_empty() {
            known = read_dpi(&self.transport, self.target)?;
            if known.is_empty() {
                return Err(TransportError("the mouse has no DPI setting we know".into()));
            }
            self.note(|e| e.dpi_before = known.clone());
        }
        let new: Vec<_> = known.iter().map(|&(p, _)| (p, value)).collect();
        write_dpi(&self.transport, self.target, &new)
    }

    pub fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        dpi(&self.transport, self.target)
    }

    /// Switch to hardware mode while keeping the guard (and its restore
    /// duty) alive. Used by experiments that check what survives the switch.
    pub fn switch_to_hardware_mode(&self) -> Result<(), TransportError> {
        expect_ok(&self.transport, &bragi::set_mode_request(self.target, Mode::Hardware), bragi::CMD_SET, "hardware mode")
    }

    /// Read the device's mode (GET 0x03).
    pub fn mode(&self) -> Result<Option<u16>, TransportError> {
        mode(&self.transport, self.target)
    }

    /// Restore now and report errors (drop does the same silently).
    pub fn release(mut self) -> Result<(), TransportError> {
        self.restored = true;
        let entry = take_entry(self.id);
        entry.map_or(Ok(()), |e| restore(&e))
    }
}

/// GET the mode property.
pub fn mode(t: &SharedTransport, target: u8) -> Result<Option<u16>, TransportError> {
    get(t, target, Property::MODE)
}

pub(crate) fn get(t: &SharedTransport, target: u8, prop: Property) -> Result<Option<u16>, TransportError> {
    let reply = t
        .lock()
        .map_err(|_| TransportError("transport lock poisoned".into()))?
        .request(&bragi::get_request(target, prop), &|p| p.get(1) == Some(&bragi::CMD_GET))?;
    Ok(reply.as_deref().and_then(bragi::parse_reply).filter(|r| r.status == Status::Ok).and_then(|r| r.u16()))
}

fn take_entry(id: u64) -> Option<Entry> {
    let mut r = REGISTRY.lock().ok()?;
    let i = r.iter().position(|e| e.id == id)?;
    Some(r.swap_remove(i))
}

impl Drop for SoftwareModeGuard {
    fn drop(&mut self) {
        if !self.restored {
            if let Some(e) = take_entry(self.id) {
                let _ = restore(&e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::fake::FakeTransport;
    use hidra_core::share;
    use std::sync::Arc;

    const OK_SET: &[u8] = &[0x00, 0x01, 0x00];
    const OK_OPEN: &[u8] = &[0x00, 0x0D, 0x00];
    const OK_WRITE: &[u8] = &[0x00, 0x06, 0x00];
    const OK_CLOSE: &[u8] = &[0x00, 0x05, 0x00];

    fn device() -> FakeTransport {
        FakeTransport::new()
            .on(&[0x08, 0x01], Some(OK_SET))
            .on(&[0x08, 0x0D], Some(OK_OPEN))
            .on(&[0x08, 0x06], Some(OK_WRITE))
            .on(&[0x08, 0x05], Some(OK_CLOSE))
            .on(&[0x08, 0x12], Some(&[0x00, 0x12, 0x00]))
    }

    #[test]
    fn drop_restores_key_map_then_hardware_mode() {
        let dev = device();
        let log = Arc::clone(&dev.sent);
        let t = share(dev);
        {
            let g = SoftwareModeGuard::enter(Arc::clone(&t), 0x08, 128).unwrap();
            g.set_key_map(&[0, 0, 0], &[0]).unwrap();
        }
        let s = log.lock().unwrap().clone();
        assert_eq!(s[0], vec![0x08, 0x01, 0x03, 0x00, 0x02]); // software
        assert_eq!(s[2], vec![0x08, 0x06, 0x01, 0x03, 0x00, 0x00, 0x00, 1, 0, 0]); // left protected
        let n = s.len();
        assert_eq!(s[n - 5], vec![0x08, 0x01, 0x03, 0x00, 0x02]); // software again before the map write
        assert_eq!(s[n - 3], vec![0x08, 0x06, 0x01, 0x03, 0x00, 0x00, 0x00, 1, 1, 1]); // all enabled
        assert_eq!(s[n - 1], vec![0x08, 0x01, 0x03, 0x00, 0x01]); // hardware
    }

    #[test]
    fn lighting_and_dpi_are_undone() {
        let dev = device()
            .on(&[0x08, 0x02, 0x21], Some(&[0x00, 0x02, 0x00, 0xDC, 0x05]))
            .on(&[0x08, 0x02, 0x22], Some(&[0x00, 0x02, 0x00, 0xDC, 0x05]));
        let log = Arc::clone(&dev.sent);
        let t = share(dev);
        {
            let g = SoftwareModeGuard::enter(Arc::clone(&t), 0x08, 128).unwrap();
            g.set_lighting(&[[1, 2, 3]]).unwrap();
            g.set_lighting(&[[4, 5, 6]]).unwrap();
            g.set_dpi(3000).unwrap();
            g.set_dpi(6000).unwrap();
        }
        let s = log.lock().unwrap().clone();
        assert_eq!(s.iter().filter(|p| p[1] == 0x0D).count(), 1); // opened once
        assert_eq!(s.iter().filter(|p| p[1] == 0x02).count(), 2); // original DPI read once
        let n = s.len();
        assert_eq!(s[n - 4], vec![0x08, 0x05, 0x01, 0x00]);
        assert_eq!(s[n - 3], vec![0x08, 0x01, 0x21, 0x00, 0xDC, 0x05]);
        assert_eq!(s[n - 2], vec![0x08, 0x01, 0x22, 0x00, 0xDC, 0x05]);
        assert_eq!(s[n - 1], vec![0x08, 0x01, 0x03, 0x00, 0x01]);
    }

    #[test]
    fn one_dpi_property_for_both_axes() {
        let dev = device()
            .on(&[0x08, 0x02, 0x21], Some(&[0x00, 0x02, 0x05]))
            .on(&[0x08, 0x02, 0x22], Some(&[0x00, 0x02, 0x05]))
            .on(&[0x08, 0x02, 0x20], Some(&[0x00, 0x02, 0x00, 0xDC, 0x05]));
        let log = Arc::clone(&dev.sent);
        {
            let g = SoftwareModeGuard::enter(share(dev), 0x08, 64).unwrap();
            g.set_dpi(3000).unwrap();
        }
        let sets: Vec<_> = log.lock().unwrap().iter().filter(|p| p[1] == 0x01 && p[2] != 0x03).cloned().collect();
        assert_eq!(sets, vec![vec![0x08, 0x01, 0x20, 0x00, 0xB8, 0x0B], vec![0x08, 0x01, 0x20, 0x00, 0xDC, 0x05]]);
    }

    #[test]
    fn brightness_is_written_only_when_needed() {
        for (stored, writes) in [([0x00, 0x00], true), ([0xE8, 0x03], false)] {
            let dev = device().on(&[0x08, 0x02, 0x02], Some(&[0x00, 0x02, 0x00, stored[0], stored[1]]));
            let log = Arc::clone(&dev.sent);
            let g = SoftwareModeGuard::enter(share(dev), 0x08, 128).unwrap();
            assert_eq!(g.ensure_full_brightness().unwrap(), writes);
            assert_eq!(log.lock().unwrap().contains(&vec![0x08, 0x01, 0x02, 0x00, 0xE8, 0x03]), writes);
        }
    }

    #[test]
    fn refused_software_mode_is_an_error_and_restores() {
        let dev = device().on(&[0x08, 0x01, 0x03, 0x00, 0x02], Some(&[0x00, 0x01, 0x09]));
        let log = Arc::clone(&dev.sent);
        let t = share(dev);
        assert!(SoftwareModeGuard::enter(Arc::clone(&t), 0x08, 128).is_err());
        assert_eq!(log.lock().unwrap().last().unwrap(), &vec![0x08, 0x01, 0x03, 0x00, 0x01]);
    }
}
