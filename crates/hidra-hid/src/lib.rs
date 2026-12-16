//! HID transport: list the collections of a brand's devices, group them per
//! physical device, read their report descriptors, and run one request/reply
//! exchange at a time on a vendor collection. Also the [`Brand`] trait.

#[cfg(target_os = "linux")]
pub mod linux;
pub mod raw;

use std::ffi::CString;
use std::time::{Duration, Instant};

use hidra_core::descriptor::{self, Collection, Report, ReportKind};
use hidra_core::framing::Framing;
use hidra_core::Device;
pub use hidapi::{BusType, HidApi, HidError};

/// One HID top-level collection as the OS lists it. On Windows each collection
/// has its own device path.
#[derive(Debug, Clone)]
pub struct CollectionInfo {
    pub path: CString,
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
}

impl CollectionInfo {
    pub fn is_vendor(&self) -> bool {
        self.usage_page >= 0xFF00
    }
}

/// All collections of one physical USB device.
#[derive(Debug, Clone)]
pub struct PhysicalDevice {
    pub vid: u16,
    pub pid: u16,
    pub serial: String,
    pub product: String,
    pub release: u16,
    /// USB, Bluetooth, ... iCUE's virtual input driver shows up as "Unknown".
    pub bus: hidapi::BusType,
    pub collections: Vec<CollectionInfo>,
}

/// List the devices of one vendor, grouped by (product ID, serial number).
pub fn enumerate(api: &HidApi, vid: u16) -> Vec<PhysicalDevice> {
    let mut out: Vec<PhysicalDevice> = Vec::new();
    for d in api.device_list().filter(|d| d.vendor_id() == vid) {
        #[cfg(target_os = "linux")]
        if linux::behind_receiver(d.path()) {
            continue;
        }
        let serial = d.serial_number().unwrap_or_default().to_string();
        let info = CollectionInfo {
            path: d.path().to_owned(),
            interface: d.interface_number(),
            usage_page: d.usage_page(),
            usage: d.usage(),
        };
        match out.iter_mut().find(|p| p.pid == d.product_id() && p.serial == serial) {
            Some(p) => p.collections.push(info),
            None => out.push(PhysicalDevice {
                vid: d.vendor_id(),
                pid: d.product_id(),
                serial,
                product: d.product_string().unwrap_or_default().to_string(),
                release: d.release_number(),
                #[cfg(not(target_os = "linux"))]
                bus: d.bus_type(),
                #[cfg(target_os = "linux")]
                bus: linux::bus(d),
                collections: vec![info],
            }),
        }
    }
    for p in &mut out {
        p.collections.sort_by_key(|c| (c.interface, c.usage_page, c.usage));
    }
    out.sort_by_key(|p| (p.pid, p.serial.clone()));
    out
}

#[derive(Debug)]
pub enum Error {
    Hid(HidError),
    Descriptor(descriptor::ParseError),
    PayloadTooLong,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hid(e) => write!(f, "HID: {e}"),
            Self::Descriptor(e) => write!(f, "report descriptor: {e}"),
            Self::PayloadTooLong => f.write_str("payload longer than the output report"),
        }
    }
}

impl std::error::Error for Error {}

impl From<HidError> for Error {
    fn from(e: HidError) -> Self {
        Self::Hid(e)
    }
}

/// An opened collection. Opening and reading the descriptor send nothing to
/// the device (on Windows the descriptor is rebuilt from cached data).
pub struct Handle {
    dev: hidapi::HidDevice,
    /// `None` on Windows, where each collection has its own path.
    part: Option<Part>,
}

/// One collection of an interface. Other systems only give us the interface as a
/// whole, so we do what Windows does: only this collection's reports come in,
/// and what we send is made as long as the device wants it.
struct Part {
    collections: Vec<Collection>,
    /// Whether any report of the interface has a number.
    numbered: bool,
}

impl Part {
    fn new(all: Vec<Collection>, usage_page: u16, usage: u16) -> Self {
        let numbered = all.iter().flat_map(|c| &c.reports).any(|r| r.id != 0);
        let ours = |c: &Collection| (c.usage_page, c.usage) == (usage_page, usage);
        let collections = if all.iter().any(ours) { all.into_iter().filter(ours).collect() } else { all };
        Self { collections, numbered }
    }

    fn reports(&self, kind: ReportKind) -> impl Iterator<Item = &Report> {
        self.collections.iter().flat_map(move |c| c.reports_of(kind))
    }

    fn has_input(&self, report: &[u8]) -> bool {
        !self.numbered || self.reports(ReportKind::Input).any(|r| report.first() == Some(&r.id))
    }

    fn full(&self, kind: ReportKind, report: &[u8]) -> Vec<u8> {
        let len = self.reports(kind).find(|r| report.first() == Some(&r.id)).map_or(0, |r| r.bytes() + 1);
        let mut full = report.to_vec();
        full.resize(len.max(report.len()), 0);
        full
    }
}

impl PhysicalDevice {
    /// True for devices on a real bus (USB or Bluetooth).
    pub fn is_physical(&self) -> bool {
        matches!(self.bus, hidapi::BusType::Usb | hidapi::BusType::Bluetooth)
    }
}

impl Handle {
    pub fn open(api: &HidApi, info: &CollectionInfo) -> Result<Self, Error> {
        let mut handle = Self { dev: api.open_path(&info.path)?, part: None };
        if !cfg!(windows) {
            handle.part = Some(Part::new(handle.collections()?, info.usage_page, info.usage));
        }
        Ok(handle)
    }

    pub fn raw_descriptor(&self) -> Result<Vec<u8>, Error> {
        let mut buf = vec![0u8; 4096];
        let n = self.dev.get_report_descriptor(&mut buf)?;
        buf.truncate(n);
        Ok(buf)
    }

    /// Read one input report (report ID first if the device numbers them).
    /// Returns an empty vector on timeout.
    pub fn read_timeout(&self, buf_len: usize, timeout_ms: i32) -> Result<Vec<u8>, Error> {
        let mut buf = vec![0u8; buf_len];
        let n = self.read_into(&mut buf, timeout_ms)?;
        buf.truncate(n);
        Ok(buf)
    }

    /// Like `read_timeout`; returns the length, 0 on timeout.
    fn read_into(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, Error> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(0) as u64);
        let mut left = timeout_ms;
        loop {
            let n = self.dev.read_timeout(buf, left)?;
            if n == 0 || self.part.as_ref().is_none_or(|p| p.has_input(&buf[..n])) {
                return Ok(n);
            }
            // Below 0 means to wait forever.
            if timeout_ms > 0 {
                left = deadline.saturating_duration_since(Instant::now()).as_millis() as i32;
            }
        }
    }

    fn full<'a>(&self, kind: ReportKind, report: &'a [u8]) -> std::borrow::Cow<'a, [u8]> {
        self.part.as_ref().map_or(report.into(), |p| p.full(kind, report).into())
    }

    /// Send one output report, report ID first (0 if the device has none).
    pub fn write(&self, report: &[u8]) -> Result<(), Error> {
        self.dev.write(&self.full(ReportKind::Output, report))?;
        Ok(())
    }

    /// Send one feature report, report ID first (0 if the device has none).
    pub fn send_feature(&self, report: &[u8]) -> Result<(), Error> {
        self.dev.send_feature_report(&self.full(ReportKind::Feature, report))?;
        Ok(())
    }

    /// Ask for the feature report whose ID is the first byte of `report`.
    pub fn get_feature(&self, report: &mut [u8]) -> Result<(), Error> {
        self.dev.get_feature_report(report)?;
        Ok(())
    }

    pub fn collections(&self) -> Result<Vec<Collection>, Error> {
        match &self.part {
            Some(p) => Ok(p.collections.clone()),
            None => descriptor::parse(&self.raw_descriptor()?).map_err(Error::Descriptor),
        }
    }
}

/// Everything that happened in one exchange, for `--raw` output.
#[derive(Debug, Default, Clone)]
pub struct Exchange {
    /// Reports discarded before the request was sent.
    pub drained: Vec<Vec<u8>>,
    /// Bytes handed to `hid_write` (report ID first).
    pub sent: Vec<u8>,
    /// Every report read after the request, raw (report ID first if any).
    pub received: Vec<Vec<u8>>,
    /// The matching reply payload, report ID removed.
    pub reply: Option<Vec<u8>>,
}

/// A command channel: a handle plus its framing.
pub struct Channel {
    pub handle: Handle,
    pub framing: Framing,
    pub timeout: Duration,
}

impl Channel {
    fn read_buf(&self) -> Vec<u8> {
        let in_len = match self.framing {
            Framing::Unnumbered { in_len, .. } | Framing::Numbered { in_len, .. } => in_len,
        };
        vec![0u8; in_len.max(self.framing.packet_size()) + 1]
    }

    /// Send one request and wait for the reply that `is_reply` accepts.
    /// Unrelated reports are kept in the exchange and skipped.
    pub fn transact(
        &self,
        payload: &[u8],
        is_reply: impl Fn(&[u8]) -> bool,
    ) -> Result<Exchange, Error> {
        let mut ex = Exchange::default();
        let mut buf = self.read_buf();

        // Drain stale input so an old report isn't taken for the reply.
        for _ in 0..64 {
            let n = self.handle.read_into(&mut buf, 0)?;
            if n == 0 {
                break;
            }
            ex.drained.push(buf[..n].to_vec());
        }

        ex.sent = self.framing.frame(payload).ok_or(Error::PayloadTooLong)?;
        self.handle.write(&ex.sent)?;

        let deadline = Instant::now() + self.timeout;
        while ex.received.len() < 32 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let n = self.handle.read_into(&mut buf, left.as_millis().max(1) as i32)?;
            if n == 0 {
                break;
            }
            let data = buf[..n].to_vec();
            let reply = self.framing.unframe(&data).filter(|p| is_reply(p)).map(<[u8]>::to_vec);
            ex.received.push(data);
            if reply.is_some() {
                ex.reply = reply;
                break;
            }
        }
        Ok(ex)
    }
}

impl hidra_core::Transport for Channel {
    fn request(
        &mut self,
        payload: &[u8],
        is_reply: &dyn Fn(&[u8]) -> bool,
    ) -> Result<Option<Vec<u8>>, hidra_core::TransportError> {
        self.transact(payload, is_reply)
            .map(|ex| ex.reply)
            .map_err(|e| hidra_core::TransportError(e.to_string()))
    }

    fn send(&mut self, payload: &[u8]) -> Result<(), hidra_core::TransportError> {
        let framed = self.framing.frame(payload).ok_or(Error::PayloadTooLong);
        framed.and_then(|f| self.handle.write(&f)).map_err(|e| hidra_core::TransportError(e.to_string()))
    }
}

/// Why a device the system lists produced no [`Device`].
#[derive(Debug)]
pub struct Skipped {
    pub pid: u16,
    pub reason: String,
}

/// Something happened that the system doesn't announce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A device came or went behind a receiver.
    Devices,
    /// A device we hold woke up and may have forgotten us.
    Woke,
}

pub type Notify = std::sync::Arc<dyn Fn(Change) + Send + Sync>;

#[derive(Default)]
pub struct Found {
    pub devices: Vec<Device>,
    pub skipped: Vec<Skipped>,
    /// Whatever calls `notify`; drop it to stop that.
    pub watchers: Vec<Box<dyn Send>>,
}

/// A device in docs/supported-devices.md.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Supported {
    pub kind: String,
    pub name: String,
    /// What the app can do with it; empty if that is still to come.
    pub features: Vec<&'static str>,
    /// Used with the real device. Otherwise built from what others found out.
    pub tested: bool,
}

/// One brand's devices. The app knows nothing else about a brand.
pub trait Brand: Send {
    fn name(&self) -> &'static str;
    /// Running programs that use the same devices and don't go together with
    /// us. While there are any, the app leaves this brand alone.
    fn blocked_by(&self) -> Vec<String>;
    /// Every device of this brand we know of and want to support.
    fn supported(&self) -> Vec<Supported>;
    /// Open the connected devices we know. Only harmless requests may be sent.
    /// `notify` is for changes the system doesn't announce.
    fn discover(&self, api: &HidApi, notify: &Notify) -> Found;
    /// Undo everything on every device, also from a panic or at shutdown.
    fn restore_all(&self);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_collection_of_an_interface() {
        // A mouse in report 1, and vendor reports 6 (3 bytes in) and 7 (4 bytes out).
        let desc = [
            0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, 1, 0x75, 8, 0x95, 4, 0x81, 2, 0xC0, //
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 6, 0x95, 3, 0x81, 2, 0x85, 7, 0x95, 4, 0x91, 2, 0xC0,
        ];
        let p = Part::new(descriptor::parse(&desc).unwrap(), 0xFF00, 1);
        assert_eq!(p.collections.len(), 1);
        assert!(p.has_input(&[6, 1, 2, 3]) && !p.has_input(&[1, 0, 0, 0, 0]));
        assert_eq!(p.full(ReportKind::Output, &[7, 9]), [7, 9, 0, 0, 0]);
        assert_eq!(p.full(ReportKind::Feature, &[7, 9]), [7, 9], "there is none, so as it is");
        let p = Part::new(descriptor::parse(&desc).unwrap(), 0, 0);
        assert_eq!(p.collections.len(), 2, "the system doesn't say which");
    }

    #[test]
    fn reports_without_numbers() {
        let desc = [0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x75, 8, 0x95, 3, 0x81, 2, 0x95, 2, 0x91, 2, 0xC0];
        let p = Part::new(descriptor::parse(&desc).unwrap(), 0xFF00, 1);
        assert!(p.has_input(&[6, 1, 2]));
        assert_eq!(p.full(ReportKind::Output, &[0, 9]), [0, 9, 0]);
    }
}
