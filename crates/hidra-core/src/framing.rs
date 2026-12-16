//! How a command channel is framed, derived from the HID report
//! descriptor of its vendor collection (see docs/protocol/bragi.md#framing).

use crate::descriptor::{Collection, ReportKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    /// No report IDs: write `[0x00] + payload`, read `payload`.
    Unnumbered { out_len: usize, in_len: usize },
    /// Report IDs: write `[out_id] + payload`, read `[in_id] + payload`.
    Numbered { out_id: u8, out_len: usize, in_id: u8, in_len: usize },
}

impl Framing {
    /// Size of the payload of one output report, without the report ID.
    pub fn packet_size(&self) -> usize {
        match *self {
            Self::Unnumbered { out_len, .. } | Self::Numbered { out_len, .. } => out_len,
        }
    }

    /// Short name as used in the `framing` column of `data/devices.csv`.
    pub fn table_name(&self) -> String {
        match *self {
            Self::Unnumbered { .. } => "unnumbered".into(),
            Self::Numbered { out_id, in_id, .. } => format!("report-{out_id:02x}/{in_id:02x}"),
        }
    }

    /// Build the bytes to hand to `hid_write`: report ID followed by the
    /// payload, zero padded to the full report length.
    pub fn frame(&self, payload: &[u8]) -> Option<Vec<u8>> {
        let (id, len) = match *self {
            Self::Unnumbered { out_len, .. } => (0, out_len),
            Self::Numbered { out_id, out_len, .. } => (out_id, out_len),
        };
        if payload.len() > len {
            return None;
        }
        let mut buf = vec![0u8; len + 1];
        buf[0] = id;
        buf[1..=payload.len()].copy_from_slice(payload);
        Some(buf)
    }

    /// Strip the input report ID, if any, from bytes returned by `hid_read`.
    /// Returns `None` for an input report with a different ID (an unsolicited
    /// report such as a headset volume event).
    pub fn unframe<'a>(&self, data: &'a [u8]) -> Option<&'a [u8]> {
        match *self {
            Self::Unnumbered { .. } => Some(data),
            Self::Numbered { in_id, .. } => match data.split_first() {
                Some((&id, rest)) if id == in_id => Some(rest),
                _ => None,
            },
        }
    }
}

/// Derive the framing of a collection. `None` if it has no output report and
/// therefore can't take commands.
pub fn derive(c: &Collection) -> Option<Framing> {
    let out = c.reports_of(ReportKind::Output).max_by_key(|r| r.bits)?;
    let inputs: Vec<_> = c.reports_of(ReportKind::Input).collect();
    if out.id == 0 {
        let in_len = inputs.iter().map(|r| r.bytes()).max().unwrap_or(0);
        return Some(Framing::Unnumbered { out_len: out.bytes(), in_len });
    }
    // Prefer input report 0x01 (the Bragi headset reply report), then the
    // largest input report.
    let inp = inputs
        .iter()
        .find(|r| r.id == 0x01)
        .or_else(|| inputs.iter().max_by_key(|r| r.bits))?;
    Some(Framing::Numbered {
        out_id: out.id,
        out_len: out.bytes(),
        in_id: inp.id,
        in_len: inp.bytes(),
    })
}

/// The framing for commands in output report `id` (0 = no report IDs), answered
/// in the input report of the same number. `None` if there is no such report.
pub fn with_report(c: &Collection, id: u8) -> Option<Framing> {
    let len = |kind| c.reports_of(kind).find(|r| r.id == id).map(|r| r.bytes());
    let out_len = len(ReportKind::Output)?;
    let in_len = len(ReportKind::Input).unwrap_or(0);
    Some(if id == 0 { Framing::Unnumbered { out_len, in_len } } else { Framing::Numbered { out_id: id, out_len, in_id: id, in_len } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::descriptor::Report;

    fn coll(reports: Vec<Report>) -> Collection {
        Collection { usage_page: 0xFF42, usage: 1, reports }
    }

    #[test]
    fn unnumbered_128() {
        let c = coll(vec![
            Report { id: 0, kind: ReportKind::Input, bits: 128 * 8 },
            Report { id: 0, kind: ReportKind::Output, bits: 128 * 8 },
        ]);
        let f = derive(&c).unwrap();
        assert_eq!(f, Framing::Unnumbered { out_len: 128, in_len: 128 });
        let w = f.frame(&[0x08, 0x02, 0x0F, 0x00]).unwrap();
        assert_eq!(w.len(), 129);
        assert_eq!(&w[..5], &[0x00, 0x08, 0x02, 0x0F, 0x00]);
        assert_eq!(f.table_name(), "unnumbered");
    }

    #[test]
    fn numbered_headset() {
        let c = coll(vec![
            Report { id: 0x01, kind: ReportKind::Input, bits: 63 * 8 },
            Report { id: 0x0E, kind: ReportKind::Input, bits: 2 * 8 },
            Report { id: 0x02, kind: ReportKind::Output, bits: 63 * 8 },
        ]);
        let f = derive(&c).unwrap();
        assert_eq!(f.table_name(), "report-02/01");
        assert_eq!(f.frame(&[0x08, 0x02, 0x0F]).unwrap()[..4], [0x02, 0x08, 0x02, 0x0F]);
        assert_eq!(f.unframe(&[0x01, 0xAA]), Some(&[0xAA][..]));
        assert_eq!(f.unframe(&[0x0E, 0xAA]), None);
    }

    #[test]
    fn no_output_no_channel() {
        let c = coll(vec![Report { id: 0, kind: ReportKind::Input, bits: 64 }]);
        assert_eq!(derive(&c), None);
    }

    #[test]
    fn oversize_payload_rejected() {
        let f = Framing::Unnumbered { out_len: 4, in_len: 4 };
        assert!(f.frame(&[0; 5]).is_none());
    }
}
