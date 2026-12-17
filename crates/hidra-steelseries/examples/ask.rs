//! Ask the base station of an Arctis Pro Wireless what it knows. Sends only questions;
//! SteelSeries' own program names these so, and nothing here changes a setting.
//!
//!     cargo run -p hidra-steelseries --example ask

use hidra_core::descriptor::ReportKind;
use hidra_hid::raw::{RawLink, Wire};
use hidra_hid::{enumerate, HidApi};

const QUESTIONS: [(u8, &str); 5] = [(0x10, "versions"), (0x40, "battery"), (0x41, "status"), (0x42, "battery in the base"), (0x12, "settings")];

fn main() -> Result<(), String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let dev = enumerate(&api, 0x1038).into_iter().find(|d| d.pid == 0x1290).ok_or("no base station")?;
    let mut wire = RawLink::connect(&api, &dev, Some(0), None, (ReportKind::Output, 0, 32))?;
    for (question, what) in QUESTIONS {
        for _ in 0..4 {
            while !wire.read(0).map_err(|e| e.to_string())?.is_empty() {}
            wire.write(&[0, question, 0xAA]).map_err(|e| e.to_string())?;
            // SteelSeries' program asks too, so there may be several.
            let mut answers = Vec::new();
            loop {
                let a = wire.read(if answers.is_empty() { 300 } else { 80 }).map_err(|e| e.to_string())?;
                if a.is_empty() {
                    break;
                }
                answers.push(a.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
            }
            println!("{question:02X} {what}: {answers:?}");
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    Ok(())
}
