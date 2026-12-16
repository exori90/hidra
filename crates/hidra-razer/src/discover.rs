//! Finding devices we know, on a cable or behind their receiver.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hidra_core::descriptor::ReportKind;
use hidra_core::{Device, TransportError};
use hidra_hid::{enumerate, Change, CollectionInfo, Found, Handle, HidApi, Notify, PhysicalDevice, Skipped};

use crate::control::{Parts, RazerMouse, Reports};
use crate::driver::RazerDriver;
use crate::models::Model;
use crate::proto::{command, Fail, Link, Port, REPORT_LEN};

const VID: u16 = 0x1532;

/// How often to look for devices that didn't answer.
const ASK_EVERY: Duration = Duration::from_secs(10);

/// The reports for media keys.
const MEDIA_PAGE: u16 = 0x0C;
const MEDIA_REPORT: u8 = 2;
/// Longest report of those.
const MEDIA_LEN: usize = 64;

struct Collection(Handle);

impl Port for Collection {
    fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), String> {
        self.0.send_feature(report).map_err(|e| e.to_string())
    }

    fn receive(&mut self) -> Result<[u8; REPORT_LEN], String> {
        let mut r = [0; REPORT_LEN];
        self.0.get_feature(&mut r).map_err(|e| e.to_string())?;
        Ok(r)
    }
}

/// The collections that may take commands, the likeliest first. On some
/// devices it isn't the one others wrote down, as that depends on the system.
fn places<'a>(m: &Model, dev: &'a PhysicalDevice) -> Vec<&'a CollectionInfo> {
    let (interface, page, usage) = m.place;
    let mut all: Vec<_> = dev.collections.iter().collect();
    all.sort_by_key(|c| (interface.is_some_and(|i| i != c.interface), (c.usage_page, c.usage) != (page, usage)));
    all
}

/// Find the collection that answers. `Err(Away)`: there is one, but the device
/// behind it is off.
fn connect<P: Port + 'static>(m: &Model, ports: impl Iterator<Item = P>) -> Result<Link, Fail> {
    let mut worst = Fail::Gone("no collection takes commands".into());
    for port in ports {
        let link = Link::new(Box::new(port), m.wait_ms);
        match link.call(m.id, command::FIRMWARE, 2, &[]) {
            Ok(_) => return Ok(link),
            Err(Fail::Gone(_)) => {}
            Err(e) => worst = e,
        }
    }
    Err(worst)
}

/// Where the media keys of a device are reported.
fn media_keys(api: &HidApi, dev: &PhysicalDevice) -> Option<Reports> {
    let is_it = |h: &Handle| h.collections().is_ok_and(|c| c.iter().flat_map(|c| c.reports_of(ReportKind::Input)).any(|r| r.id == MEDIA_REPORT && r.bytes() >= 2));
    let h = dev.collections.iter().filter(|c| c.usage_page == MEDIA_PAGE).find_map(|c| Handle::open(api, c).ok().filter(is_it))?;
    Some(Box::new(move |timeout| {
        let r = h.read_timeout(MEDIA_LEN, timeout).map_err(|e| e.to_string())?;
        // Others can come from the same collection.
        Ok(if r.first() == Some(&MEDIA_REPORT) { r } else { Vec::new() })
    }))
}

fn device(m: &'static Model, link: Link, reports: Option<Reports>, serial: &str, notify: &Notify) -> Result<Device, Fail> {
    let parts = Arc::new(Parts::read(Arc::new(link), m, reports.is_some())?);
    let mouse = parts.model().map(|model| -> Box<dyn hidra_core::Mouse> { Box::new(RazerMouse { model, parts: Arc::clone(&parts), reports }) });
    let driver = RazerDriver { parts, notify: Arc::clone(notify), was_off: false };
    Ok(Device { key: format!("{:04x}-{serial}", m.pid), name: m.short_name(), driver: Box::new(driver), mouse })
}

pub fn discover(api: &HidApi, notify: &Notify) -> Found {
    let mut found = Found::default();
    for dev in enumerate(api, VID) {
        let PhysicalDevice { pid, ref serial, .. } = dev;
        let mut skip = |reason: String| found.skipped.push(Skipped { pid, reason });
        if !dev.is_physical() {
            skip("virtual device".into());
            continue;
        }
        let Some(m) = Model::find(pid) else {
            skip(format!("{:?} is not a device we know how to use", dev.product));
            continue;
        };
        let link = connect(m, places(m, &dev).into_iter().filter_map(|c| Handle::open(api, c).ok()).map(Collection));
        match link.and_then(|link| device(m, link, media_keys(api, &dev), serial, notify)) {
            Ok(d) => found.devices.push(d),
            Err(Fail::Away) => {
                let places: Vec<Handle> = places(m, &dev).into_iter().filter_map(|c| Handle::open(api, c).ok()).collect();
                let links = places.into_iter().map(|h| Link::new(Box::new(Collection(h)), m.wait_ms)).collect();
                skip(format!("{} doesn't answer; off or asleep", m.name));
                found.watchers.push(Box::new(Watcher::start(m, links, ASK_EVERY, Arc::clone(notify))));
            }
            Err(e) => skip(format!("{}: {}", m.name, TransportError::from(e))),
        }
    }
    found
}

/// Notices that a device came back. Windows doesn't announce that, since the
/// receiver stays plugged in. Stops when dropped.
struct Watcher {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    fn start(m: &'static Model, links: Vec<Link>, ask_every: Duration, notify: Notify) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let mut asked = Instant::now();
            while !s.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(250).min(ask_every));
                if asked.elapsed() < ask_every {
                    continue;
                }
                if links.iter().filter(|l| !l.is_gone()).any(|l| l.call(m.id, command::FIRMWARE, 2, &[]).is_ok()) {
                    return notify(Change::Devices); // whoever looks again starts a new watcher
                }
                asked = Instant::now();
            }
        });
        Self { stop, thread: Some(thread) }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;

    fn basilisk() -> &'static Model {
        Model::find(0x00AB).unwrap()
    }

    /// Only asks; changes nothing.
    #[test]
    #[ignore = "shows the Razer devices of this computer"]
    fn on_this_computer() {
        let mut found = discover(&HidApi::new().unwrap(), &(Arc::new(|_| {}) as Notify));
        for d in &mut found.devices {
            println!("{} {}: {:?}, {:#?}", d.key, d.name, d.driver.battery(), d.mouse.as_ref().map(|m| m.model()));
        }
        println!("skipped: {:?}", found.skipped);
    }

    #[test]
    fn the_likeliest_collection_first() {
        let at = |interface, usage_page, usage| CollectionInfo { path: c"".into(), interface, usage_page, usage };
        let dev = PhysicalDevice {
            vid: VID,
            pid: 0x00AB,
            serial: String::new(),
            product: String::new(),
            release: 0,
            bus: hidra_hid::BusType::Usb,
            collections: vec![at(1, 1, 6), at(1, 0x0C, 1), at(0, 1, 2), at(0, 1, 1)],
        };
        let order: Vec<_> = places(basilisk(), &dev).iter().map(|c| (c.interface, c.usage)).collect();
        assert_eq!(order, [(0, 2), (0, 1), (1, 6), (1, 1)]);
    }

    #[test]
    fn finding_the_one_that_answers() {
        struct Deaf;
        impl Port for Deaf {
            fn send(&mut self, _: &[u8; REPORT_LEN]) -> Result<(), String> {
                Err("not supported".into())
            }
            fn receive(&mut self) -> Result<[u8; REPORT_LEN], String> {
                Err("not supported".into())
            }
        }
        assert!(matches!(connect(basilisk(), [Deaf].into_iter()), Err(Fail::Gone(_))));
        let asleep = Fake::default();
        asleep.asleep.store(true, Ordering::SeqCst);
        assert!(matches!(connect(basilisk(), [asleep].into_iter()), Err(Fail::Away)));
        let mouse = || Fake::default().on(command::FIRMWARE, &[], &[1, 0]).on(command::BATTERY, &[], &[0, 255]).on(command::CHARGING, &[], &[0, 0]);
        let link = connect(basilisk(), [mouse()].into_iter()).unwrap();
        let mut d = device(basilisk(), link, None, "1", &(Arc::new(|_| {}) as Notify)).unwrap();
        assert_eq!((d.key.as_str(), d.name.as_str()), ("00ab-1", "Basilisk V3 Pro"));
        assert_eq!(d.driver.battery().unwrap().unwrap().percent, Some(100));
        let model = d.mouse.as_ref().unwrap().model();
        assert_eq!((model.buttons.len(), model.leds.len()), (0, 13), "buttons need the media keys");
    }

    #[test]
    fn a_device_that_was_away_is_found() {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let notify: Notify = Arc::new(move |c| tx.lock().unwrap().send(c).unwrap_or_default());
        let fake = Fake::default().on(command::FIRMWARE, &[], &[1, 0]);
        let asleep = Arc::clone(&fake.asleep);
        asleep.store(true, Ordering::SeqCst);
        let soon = Duration::from_millis(20);
        let _w = Watcher::start(basilisk(), vec![Link::new(Box::new(fake), 0)], soon, notify);
        assert!(rx.recv_timeout(soon * 5).is_err());
        asleep.store(false, Ordering::SeqCst);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Change::Devices));
    }
}
