//! The brands this app knows. A new one is added here and nowhere else in the
//! app.

use hidra_hid::Brand;

pub fn all() -> Vec<Box<dyn Brand>> {
    vec![Box::new(hidra_corsair::Corsair), Box::new(hidra_steelseries::SteelSeries)]
}

/// Give every device back, also from a panic or at shutdown.
pub fn restore_all() {
    for b in all() {
        b.restore_all();
    }
}
