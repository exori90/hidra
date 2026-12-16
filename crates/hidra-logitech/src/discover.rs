//! Finding devices: plugged in, over Bluetooth, or behind a receiver.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hidra_core::descriptor::{Collection, ReportKind};
use hidra_core::model::Kind;
use hidra_core::{Device, TransportError};
use hidra_hid::{enumerate, Change, CollectionInfo, Found, Handle, HidApi, Notify, PhysicalDevice, Skipped};

use crate::control::{HidppMouse, Parts};
use crate::driver::HidppDriver;
use crate::hidpp::{feature, Fail, Hub, Link, DIRECT, LONG, LONG_LEN, VERY_LONG, VERY_LONG_LEN};

const VID: u16 = 0x046D;
/// Unifying, Nano, Lightspeed and Bolt.
const RECEIVERS: [u16; 14] =
    [0xC52B, 0xC532, 0xC548, 0xC52F, 0xC534, 0xC535, 0xC539, 0xC53A, 0xC53D, 0xC53F, 0xC541, 0xC545, 0xC547, 0xC54D];
const PAIRED: std::ops::RangeInclusive<u8> = 1..=6;

/// How often to look for devices that didn't answer.
const ASK_EVERY: Duration = Duration::from_secs(10);
/// Time a device needs after it shows up before it answers.
const SETTLE: Duration = Duration::from_secs(1);

/// What the collections of one interface have in common in their Windows path:
/// `\\?\HID#VID_046D&PID_C52B&MI_02&Col01#7&1a2b3c&0&0000#{..}` -> `7&1a2b3c&0`.
/// Two receivers without serial numbers are told apart by it.
fn instance(path: &str) -> &str {
    let id = path.split('#').nth(2).unwrap_or(path);
    id.rsplit_once('&').map_or(id, |(i, _)| i)
}

fn has_report(colls: &[Collection], kind: ReportKind, id: u8, len: usize) -> bool {
    colls.iter().flat_map(|c| c.reports_of(kind)).any(|r| r.id == id && r.bytes() == len - 1)
}

/// Open the collections of one interface, if they speak HID++.
fn connect(api: &HidApi, colls: &[&CollectionInfo]) -> Option<Arc<Hub>> {
    let (mut long, mut very_long, mut readers) = (None, None, Vec::new());
    for c in colls {
        let Ok(h) = Handle::open(api, c) else { continue };
        let Ok(d) = h.collections() else { continue };
        if d.iter().flat_map(|c| c.reports_of(ReportKind::Input)).any(|r| (0x10..=VERY_LONG).contains(&r.id)) {
            readers.extend(Handle::open(api, c).ok());
        }
        let takes_long = has_report(&d, ReportKind::Output, LONG, LONG_LEN);
        if has_report(&d, ReportKind::Output, VERY_LONG, VERY_LONG_LEN) {
            very_long = Handle::open(api, c).ok();
        }
        if takes_long {
            long = Some(h);
        }
    }
    let long = long?;
    let hub = Hub::new(very_long.is_some(), |_| {
        Box::new(move |report| {
            let h = very_long.as_ref().filter(|_| report[0] == VERY_LONG).unwrap_or(&long);
            h.write(report).map_err(|e| TransportError(e.to_string()))
        })
    });
    for r in readers {
        let hub = Arc::downgrade(&hub);
        std::thread::spawn(move || read(&r, &hub));
    }
    Some(hub)
}

/// Hand reports to the hub for as long as there is one.
fn read(from: &Handle, hub: &Weak<Hub>) {
    while hub.strong_count() > 0 {
        let r = from.read_timeout(VERY_LONG_LEN, 500);
        let Some(hub) = hub.upgrade() else { return };
        match r {
            Ok(r) => hub.deliver(&r),
            Err(_) => return hub.set_gone(),
        }
    }
}

fn describe(link: &Link, product: &str) -> Result<(String, Option<Kind>), Fail> {
    if !link.has(feature::NAME)? {
        return Ok((clean(product), None));
    }
    let len = usize::from(link.call(feature::NAME, 0, &[])?[0]);
    let mut name = Vec::new();
    while name.len() < len {
        name.extend(link.call(feature::NAME, 1, &[name.len() as u8])?);
    }
    name.truncate(len);
    let kind = match link.call(feature::NAME, 2, &[])?[0] {
        0 | 2 => Some(Kind::Keyboard),
        3 | 5 => Some(Kind::Mouse),
        4 => Some(Kind::Mousepad),
        8 => Some(Kind::Headset),
        _ => None,
    };
    Ok((clean(&String::from_utf8_lossy(&name)), kind))
}

/// "Logitech G502 HERO Gaming Mouse" -> "G502 HERO".
fn clean(name: &str) -> String {
    let name = name.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    let mut short = format!(" {name} ");
    for w in ["Logitech", "Logi", "Wireless Gaming Mouse", "Gaming Mouse", "Gaming Headset", "Mechanical Gaming Keyboard", "Gaming Keyboard", "RGB", "LIGHTSPEED", "Wireless"] {
        short = short.replace(&format!(" {w} "), " ");
    }
    let short = short.split_whitespace().collect::<Vec<_>>().join(" ");
    // "Wireless Mouse" alone says more than "Mouse".
    let says_something = short.chars().any(|c| c.is_ascii_digit()) || short.contains(' ');
    match (says_something, name) {
        (true, _) => short,
        (_, "") => "Logitech device".into(),
        _ => name.into(),
    }
}

fn device(hub: &Arc<Hub>, index: u8, product: &str, key: &str, notify: &Notify) -> Result<(Device, Arc<Parts>), Fail> {
    let link = Arc::new(Link::new(Arc::clone(hub), index));
    let (name, kind) = describe(&link, product)?;
    let parts = Arc::new(Parts::read(link, kind.unwrap_or(Kind::Mousepad))?);
    let driver = HidppDriver::new(Arc::clone(&parts), kind == Some(Kind::Headset), Arc::clone(notify))?;
    let model = kind.and_then(|k| parts.model(&name, k));
    let mouse = model.map(|model| -> Box<dyn hidra_core::Mouse> { Box::new(HidppMouse { model, parts: Arc::clone(&parts), notify: Arc::clone(notify) }) });
    Ok((Device { key: format!("{key}-{index:02x}"), name, driver: Box::new(driver), mouse }, parts))
}

/// Ask who is there, on their own (`DIRECT`) or behind a receiver.
fn ask_all(hub: &Arc<Hub>, receiver: bool, pid: u16, product: &str, key: &str, notify: &Notify, found: &mut Found) {
    let (mut here, mut away) = (BTreeMap::new(), Vec::new());
    for index in if receiver { PAIRED } else { DIRECT..=DIRECT } {
        match hub.ping(index).and_then(|()| device(hub, index, product, key, notify)) {
            Ok((d, parts)) => {
                found.devices.push(d);
                here.insert(index, parts);
            }
            // A Bluetooth device that isn't connected refuses to be written to.
            Err(Fail::Away | Fail::Gone(_)) => away.push(index),
            Err(Fail::Unpaired) => {}
            Err(e) => found.skipped.push(Skipped { pid, reason: TransportError::from(e).0 }),
        }
    }
    if receiver || !away.is_empty() {
        found.watchers.push(Box::new(Watcher::start(Arc::clone(hub), here, away, ASK_EVERY, SETTLE, Arc::clone(notify))));
    }
}

pub fn discover(api: &HidApi, notify: &Notify) -> Found {
    let mut found = Found::default();
    for dev in enumerate(api, VID) {
        let PhysicalDevice { pid, ref product, ref serial, .. } = dev;
        let mut skip = |reason: &str| found.skipped.push(Skipped { pid, reason: reason.into() });
        if !dev.is_physical() {
            skip("virtual device");
            continue;
        }
        let mut interfaces: BTreeMap<String, Vec<&CollectionInfo>> = BTreeMap::new();
        for c in dev.collections.iter().filter(|c| c.is_vendor()) {
            interfaces.entry(instance(&c.path.to_string_lossy()).to_string()).or_default().push(c);
        }
        let hubs: Vec<_> = interfaces.iter().filter_map(|(i, c)| Some((i, connect(api, c)?))).collect();
        if hubs.is_empty() {
            skip("doesn't speak HID++");
        }
        for (i, hub) in &hubs {
            let key = format!("{pid:04x}-{}", if serial.is_empty() { i } else { serial });
            ask_all(hub, RECEIVERS.contains(&pid) || product.contains("Receiver"), pid, product, &key, notify, &mut found);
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
    fn start(hub: Arc<Hub>, here: BTreeMap<u8, Arc<Parts>>, away: Vec<u8>, ask_every: Duration, settle: Duration, notify: Notify) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = Arc::clone(&stop);
        let (tx, links) = channel();
        hub.watch_links(tx);
        let thread = std::thread::spawn(move || {
            let mut asked = Instant::now();
            while !s.load(Ordering::SeqCst) && !hub.is_gone() {
                let came = links.recv_timeout(Duration::from_millis(250).min(ask_every)).ok().filter(|(_, up)| *up).map(|(i, _)| i);
                match came.map(|i| here.get(&i)) {
                    Some(None) => {
                        std::thread::sleep(settle);
                        return notify(Change::Devices); // whoever looks again starts a new watcher
                    }
                    // Most say themselves when they have forgotten us.
                    Some(Some(p)) if p.link.has(feature::WIRELESS_STATUS) == Ok(false) => {
                        p.lost.store(true, Ordering::SeqCst);
                        notify(Change::Woke);
                    }
                    _ => {}
                }
                if !away.is_empty() && asked.elapsed() >= ask_every {
                    if away.iter().any(|i| hub.ping(*i).is_ok()) {
                        return notify(Change::Devices);
                    }
                    asked = Instant::now();
                }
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
    use crate::fake::{Fake, INDEX};

    fn mouse() -> Fake {
        Fake::default()
            .on(feature::NAME, 0, &[], &[26])
            .on(feature::NAME, 1, &[0], b"G305 Wireless Ga")
            .on(feature::NAME, 1, &[16], b"ming Mouse")
            .on(feature::NAME, 2, &[], &[3])
            .on(feature::UNIFIED_BATTERY, 1, &[], &[80, 8, 0])
            .on(feature::BUTTONS, 0, &[], &[6])
            .takes(feature::BUTTONS, &[1, 2, 4])
    }

    fn notes() -> (Notify, std::sync::mpsc::Receiver<Change>) {
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        (Arc::new(move |c| tx.lock().unwrap().send(c).unwrap_or_default()), rx)
    }

    const SOON: Duration = Duration::from_millis(20);

    #[test]
    fn interfaces() {
        assert_eq!(instance(r"\\?\HID#VID_046D&PID_C52B&MI_02&Col01#7&1a2b3c&0&0000#{4d1e55b2}"), "7&1a2b3c&0");
        assert_eq!(instance(r"\\?\HID#VID_046D&PID_C52B&MI_02&Col02#7&1a2b3c&0&0001#{4d1e55b2}"), "7&1a2b3c&0");
        assert_eq!(instance("/dev/hidraw3"), "/dev/hidraw3");
    }

    #[test]
    fn names() {
        assert_eq!(clean("Logitech G502 HERO Gaming Mouse"), "G502 HERO");
        assert_eq!(clean("G915 TKL LIGHTSPEED Wireless RGB Mechanical Gaming Keyboard\0"), "G915 TKL");
        assert_eq!(clean("Wireless Mouse MX Master 3"), "Mouse MX Master 3");
        assert_eq!(clean("Wireless Mouse"), "Wireless Mouse");
        assert_eq!(clean(""), "Logitech device");
    }

    /// Only asks; changes nothing.
    #[test]
    #[ignore = "shows the Logitech devices of this computer"]
    fn on_this_computer() {
        let mut found = discover(&HidApi::new().unwrap(), &notes().0);
        for d in &mut found.devices {
            println!("{} {}: {:?}, {:#?}", d.key, d.name, d.driver.battery(), d.mouse.as_ref().map(|m| m.model()));
        }
        println!("skipped: {:?}", found.skipped);
    }

    #[test]
    fn behind_a_receiver() {
        let (notify, _rx) = notes();
        let mut found = Found::default();
        ask_all(&mouse().hub(), true, 0xC539, "USB Receiver", "c539-1", &notify, &mut found);
        assert_eq!((found.devices.len(), found.skipped.len(), found.watchers.len()), (1, 0, 1));
        let d = &mut found.devices[0];
        assert_eq!((d.key.as_str(), d.name.as_str()), ("c539-1-01", "G305"));
        assert_eq!(d.driver.battery().unwrap().unwrap().percent, Some(80));
        assert_eq!(d.mouse.as_ref().unwrap().model().buttons.len(), 6);
    }

    #[test]
    fn a_device_that_was_away_is_found() {
        let (notify, rx) = notes();
        let fake = mouse();
        let asleep = Arc::clone(&fake.asleep);
        asleep.store(true, Ordering::SeqCst);
        let hub = fake.hub();
        let w = Watcher::start(hub, BTreeMap::new(), vec![INDEX], SOON, SOON, notify);
        assert!(rx.recv_timeout(SOON * 5).is_err());
        asleep.store(false, Ordering::SeqCst);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Change::Devices));
        drop(w);
    }

    #[test]
    fn link_events() {
        let (notify, rx) = notes();
        let hub = mouse().hub();
        let (_, parts) = device(&hub, INDEX, "", "k", &notify).unwrap();
        let _w = Watcher::start(Arc::clone(&hub), BTreeMap::from([(INDEX, Arc::clone(&parts))]), Vec::new(), SOON, SOON, notify);
        hub.deliver(&[0x10, INDEX, 0x41, 4, 0x01, 0, 0]);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Change::Woke));
        assert!(parts.lost.load(Ordering::SeqCst));
        hub.deliver(&[0x10, 2, 0x41, 4, 0x01, 0, 0]);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Change::Devices));
    }
}
