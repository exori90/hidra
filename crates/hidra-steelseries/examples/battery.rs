//! Read every SteelSeries battery a number of times, like the app does.
use hidra_hid::{Brand, HidApi};

fn main() {
    let api = HidApi::new().unwrap();
    let hidra_hid::Found { mut devices, skipped, .. } = hidra_steelseries::SteelSeries.discover(&api, &(std::sync::Arc::new(|_| {}) as hidra_hid::Notify));
    println!("skipped: {skipped:?}");
    for _ in 0..12 {
        for d in &mut devices {
            let t = std::time::Instant::now();
            println!("{}: {:?} in {} ms", d.name, d.driver.battery(), t.elapsed().as_millis());
        }
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
}
