//! HID report-descriptor parser.
//!
//! Only what we need to choose framing and packet size: the top-level
//! (application) collections with their usage page / usage, and for each report
//! ID the size of its input, output and feature reports. Written from the USB
//! HID 1.11 specification, section 6.2.2.

use std::collections::BTreeMap;

/// Kind of a main item that carries data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReportKind {
    Input,
    Output,
    Feature,
}

/// One report of a top-level collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Report ID, 0 when the descriptor declares none.
    pub id: u8,
    pub kind: ReportKind,
    /// Size of the report body in bits, without the report ID byte.
    pub bits: u32,
}

impl Report {
    /// Size of the report body in bytes, without the report ID byte.
    pub fn bytes(&self) -> usize {
        self.bits.div_ceil(8) as usize
    }
}

/// A top-level (application) collection.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Collection {
    pub usage_page: u16,
    pub usage: u16,
    pub reports: Vec<Report>,
}

impl Collection {
    /// Usage pages 0xFF00..=0xFFFF are vendor-defined.
    pub fn is_vendor(&self) -> bool {
        self.usage_page >= 0xFF00
    }

    pub fn reports_of(&self, kind: ReportKind) -> impl Iterator<Item = &Report> {
        self.reports.iter().filter(move |r| r.kind == kind)
    }

    pub fn uses_report_ids(&self) -> bool {
        self.reports.iter().any(|r| r.id != 0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Truncated { offset: usize },
    UnbalancedEndCollection { offset: usize },
    PopWithoutPush { offset: usize },
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated { offset } => write!(f, "descriptor truncated at byte {offset}"),
            Self::UnbalancedEndCollection { offset } => {
                write!(f, "End Collection without Collection at byte {offset}")
            }
            Self::PopWithoutPush { offset } => write!(f, "Pop without Push at byte {offset}"),
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Clone, Default)]
struct Globals {
    usage_page: u16,
    report_size: u32,
    report_count: u32,
    report_id: u8,
}

/// Parse a report descriptor into its top-level collections.
pub fn parse(desc: &[u8]) -> Result<Vec<Collection>, ParseError> {
    let mut out: Vec<Collection> = Vec::new();
    let mut g = Globals::default();
    let mut stack: Vec<Globals> = Vec::new();
    // Local state: usages seen since the last main item.
    let mut usages: Vec<(u16, u16)> = Vec::new();
    let mut depth = 0usize;
    // Accumulated bits per (report id, kind) of the current top-level collection.
    let mut sizes: BTreeMap<(u8, ReportKind), u32> = BTreeMap::new();

    let mut i = 0;
    while i < desc.len() {
        let prefix = desc[i];
        if prefix == 0xFE {
            // Long item: size byte, tag byte, data. Skip it.
            let size = *desc.get(i + 1).ok_or(ParseError::Truncated { offset: i })? as usize;
            i += 3 + size;
            continue;
        }
        let size = match prefix & 0x03 {
            3 => 4,
            n => n as usize,
        };
        let data = desc
            .get(i + 1..i + 1 + size)
            .ok_or(ParseError::Truncated { offset: i })?;
        let value = data.iter().rev().fold(0u32, |acc, b| (acc << 8) | u32::from(*b));
        let kind = (prefix >> 2) & 0x03;
        let tag = prefix >> 4;
        let offset = i;
        i += 1 + size;

        match (kind, tag) {
            // Main items.
            (0, 0x8) | (0, 0x9) | (0, 0xB) => {
                if depth > 0 {
                    let rk = match tag {
                        0x8 => ReportKind::Input,
                        0x9 => ReportKind::Output,
                        _ => ReportKind::Feature,
                    };
                    *sizes.entry((g.report_id, rk)).or_default() += g.report_size * g.report_count;
                }
                usages.clear();
            }
            (0, 0xA) => {
                if depth == 0 {
                    let (page, usage) = usages.first().copied().unwrap_or((g.usage_page, 0));
                    out.push(Collection {
                        usage_page: page,
                        usage,
                        reports: Vec::new(),
                    });
                    sizes.clear();
                }
                depth += 1;
                usages.clear();
            }
            (0, 0xC) => {
                if depth == 0 {
                    return Err(ParseError::UnbalancedEndCollection { offset });
                }
                depth -= 1;
                if depth == 0 {
                    if let Some(c) = out.last_mut() {
                        c.reports = sizes
                            .iter()
                            .map(|(&(id, kind), &bits)| Report { id, kind, bits })
                            .collect();
                    }
                }
                usages.clear();
            }
            // Global items.
            (1, 0x0) => g.usage_page = value as u16,
            (1, 0x7) => g.report_size = value,
            (1, 0x8) => g.report_id = value as u8,
            (1, 0x9) => g.report_count = value,
            (1, 0xA) => stack.push(g.clone()),
            (1, 0xB) => g = stack.pop().ok_or(ParseError::PopWithoutPush { offset })?,
            // Local: Usage. A 4-byte usage carries its own page in the high word.
            (2, 0x0) => {
                if size == 4 {
                    usages.push(((value >> 16) as u16, value as u16));
                } else {
                    usages.push((g.usage_page, value as u16));
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vendor collection without report IDs: 64-byte input and output.
    const VENDOR_UNNUMBERED: &[u8] = &[
        0x06, 0x42, 0xFF, // Usage Page (0xFF42)
        0x09, 0x01, // Usage (1)
        0xA1, 0x01, // Collection (Application)
        0x15, 0x00, 0x26, 0xFF, 0x00, // Logical min 0, max 255
        0x75, 0x08, // Report Size 8
        0x95, 0x40, // Report Count 64
        0x09, 0x01, 0x81, 0x02, // Usage, Input
        0x09, 0x01, 0x91, 0x02, // Usage, Output
        0xC0, // End Collection
    ];

    /// Two collections, the second with report IDs 0x02 out / 0x01 in.
    const TWO_COLLECTIONS: &[u8] = &[
        0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, // Generic Desktop / Mouse
        0x09, 0x01, 0xA1, 0x00, // Pointer, Physical
        0x75, 0x01, 0x95, 0x10, 0x81, 0x02, // 16 bits input
        0xC0, 0xC0, //
        0x06, 0x42, 0xFF, 0x09, 0x01, 0xA1, 0x01, // vendor
        0x85, 0x01, 0x75, 0x08, 0x95, 0x3F, 0x09, 0x01, 0x81, 0x02, // id1 63 bytes in
        0x85, 0x02, 0x09, 0x01, 0x91, 0x02, // id2 63 bytes out
        0xC0,
    ];

    #[test]
    fn unnumbered_vendor_collection() {
        let c = parse(VENDOR_UNNUMBERED).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].usage_page, c[0].usage), (0xFF42, 1));
        assert!(c[0].is_vendor());
        assert!(!c[0].uses_report_ids());
        let out: Vec<_> = c[0].reports_of(ReportKind::Output).collect();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].bytes(), 64);
    }

    #[test]
    fn numbered_reports_and_nested_collections() {
        let c = parse(TWO_COLLECTIONS).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].usage_page, c[0].usage), (0x01, 0x02));
        assert_eq!(c[0].reports, vec![Report { id: 0, kind: ReportKind::Input, bits: 16 }]);
        let v = &c[1];
        assert!(v.uses_report_ids());
        assert_eq!(
            v.reports,
            vec![
                Report { id: 1, kind: ReportKind::Input, bits: 63 * 8 },
                Report { id: 2, kind: ReportKind::Output, bits: 63 * 8 },
            ]
        );
    }

    #[test]
    fn truncated_is_an_error() {
        assert!(matches!(parse(&[0x06, 0x42]), Err(ParseError::Truncated { .. })));
    }
}
