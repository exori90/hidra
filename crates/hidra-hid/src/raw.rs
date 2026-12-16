//! Reports sent and read as they are, for devices without one command channel.

use std::time::Duration;

use hidra_core::descriptor::{Report, ReportKind};
use hidra_core::TransportError;

use crate::{CollectionInfo, Handle, HidApi, PhysicalDevice};

/// Raw access to a device or its receiver. Reports start with their ID, 0 if the
/// device doesn't number them, and are made as long as the device wants them.
pub trait Wire: Send {
    fn write(&mut self, report: &[u8]) -> Result<(), TransportError>;
    fn feature(&mut self, report: &[u8]) -> Result<(), TransportError>;
    /// One report as it came in, or an empty vector after `timeout_ms`.
    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError>;
    /// Ask for the feature report with this ID.
    fn get_feature(&mut self, _id: u8) -> Result<Vec<u8>, TransportError> {
        Err(TransportError("no feature reports to read".into()))
    }
    /// How long the output report with this ID is, without the ID.
    fn output_len(&self, _id: u8) -> Option<usize> {
        None
    }
    /// Time the device needs between two reports.
    fn pause(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// A [`Wire`] to a real device.
pub struct RawLink {
    handle: Handle,
    reports: Vec<Report>,
}

fn len(reports: &[Report], kind: ReportKind, id: u8) -> Option<usize> {
    reports.iter().find(|r| r.kind == kind && r.id == id).map(Report::bytes)
}

/// `report` with zeros up to the length the device says, or `None` if it has no
/// such report or it is too long.
fn fit(reports: &[Report], kind: ReportKind, report: &[u8]) -> Option<Vec<u8>> {
    let len = len(reports, kind, report[0])? + 1;
    let mut full = report.to_vec();
    full.resize(len.max(report.len()), 0);
    (full.len() == len).then_some(full)
}

impl RawLink {
    /// Find the collection with a report of this kind and number, at least `len`
    /// bytes long. `None` = any interface or usage page.
    pub fn connect(api: &HidApi, dev: &PhysicalDevice, interface: Option<i32>, usage_page: Option<u16>, (kind, id, len): (ReportKind, u8, usize)) -> Result<Self, String> {
        let mut reason = "no command collection".to_string();
        let fits = |c: &&CollectionInfo| interface.is_none_or(|i| i == c.interface) && usage_page.is_none_or(|u| u == c.usage_page);
        for c in dev.collections.iter().filter(fits) {
            match Handle::open(api, c).and_then(|h| Ok((h.collections()?, h))) {
                Ok((colls, handle)) => {
                    let reports: Vec<Report> = colls.into_iter().flat_map(|c| c.reports).collect();
                    if reports.iter().any(|r| r.kind == kind && r.id == id && r.bytes() >= len) {
                        return Ok(Self { handle, reports });
                    }
                }
                Err(e) => reason = e.to_string(),
            }
        }
        Err(reason)
    }

    fn fit(&self, kind: ReportKind, report: &[u8]) -> Result<Vec<u8>, TransportError> {
        fit(&self.reports, kind, report).ok_or_else(|| TransportError(format!("no room for report {:02X}", report[0])))
    }
}

impl Wire for RawLink {
    fn write(&mut self, report: &[u8]) -> Result<(), TransportError> {
        self.handle.write(&self.fit(ReportKind::Output, report)?).map_err(|e| TransportError(e.to_string()))
    }

    fn feature(&mut self, report: &[u8]) -> Result<(), TransportError> {
        self.handle.send_feature(&self.fit(ReportKind::Feature, report)?).map_err(|e| TransportError(e.to_string()))
    }

    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError> {
        let longest = self.reports.iter().filter(|r| r.kind == ReportKind::Input).map(Report::bytes).max().unwrap_or(0);
        self.handle.read_timeout(longest + 1, timeout_ms).map_err(|e| TransportError(e.to_string()))
    }

    fn get_feature(&mut self, id: u8) -> Result<Vec<u8>, TransportError> {
        let mut report = self.fit(ReportKind::Feature, &[id])?;
        self.handle.get_feature(&mut report).map_err(|e| TransportError(e.to_string()))?;
        Ok(report)
    }

    fn output_len(&self, id: u8) -> Option<usize> {
        len(&self.reports, ReportKind::Output, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_are_made_to_fit() {
        let reports = [Report { id: 6, kind: ReportKind::Output, bits: 5 * 8 }, Report { id: 7, kind: ReportKind::Feature, bits: 8 }];
        assert_eq!(fit(&reports, ReportKind::Output, &[6, 1]), Some(vec![6, 1, 0, 0, 0, 0]));
        assert_eq!(fit(&reports, ReportKind::Output, &[6, 1, 2, 3, 4, 5, 6]), None);
        assert_eq!(fit(&reports, ReportKind::Output, &[7, 1]), None);
        assert_eq!(fit(&reports, ReportKind::Feature, &[7, 1]), Some(vec![7, 1]));
    }
}
