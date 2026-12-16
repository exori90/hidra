//! List the SteelSeries collections and show the reports that arrive by
//! themselves for a few seconds. Sends nothing.
use std::time::{Duration, Instant};

use hidra_hid::{enumerate, Handle, HidApi};

fn main() {
    let api = HidApi::new().unwrap();
    let mut open = Vec::new();
    for d in enumerate(&api, 0x1038) {
        println!("{:04X} {:?} release {:04X}", d.pid, d.product, d.release);
        for c in &d.collections {
            println!("  MI_{:02} usage {:04X}:{:04X}", c.interface, c.usage_page, c.usage);
            if !c.is_vendor() {
                continue;
            }
            match Handle::open(&api, c).and_then(|h| h.collections().map(|x| (h, x))) {
                Ok((h, colls)) => {
                    for x in &colls {
                        println!("    {x:?}");
                    }
                    open.push((format!("{:04X} MI_{:02}", d.pid, c.interface), h));
                }
                Err(e) => println!("    cannot open: {e}"),
            }
        }
    }
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        for (name, h) in &open {
            if let Ok(r) = h.read_timeout(128, 20) {
                if !r.is_empty() {
                    println!("{name}: {} bytes {:02X?}", r.len(), &r[..r.len().min(12)]);
                }
            }
        }
    }
}
