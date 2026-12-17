//! The brands this app knows. A new one is added here and nowhere else in the
//! app.

use hidra_hid::Brand;

pub fn all() -> Vec<Box<dyn Brand>> {
    vec![
        Box::new(hidra_corsair::Corsair),
        Box::new(hidra_steelseries::SteelSeries),
        Box::new(hidra_logitech::Logitech),
        Box::new(hidra_razer::Razer),
        Box::new(hidra_hyperx::HyperX),
        Box::new(hidra_wooting::Wooting),
        Box::new(hidra_asus::Asus),
        Box::new(hidra_glorious::Glorious),
    ]
}

/// Give every device back, also from a panic or at shutdown.
pub fn restore_all() {
    for b in all() {
        b.restore_all();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    const INTRO: &str = "# Supported devices

<!-- Written by a test. After changing a device, run
     HIDRA_WRITE_DOCS=1 cargo test -p hidra supported_devices -->

- **Tested:** used with the real device. What isn't confirmed yet is noted below.
- **Should work:** the device speaks a protocol the app has, but nobody has tried
  it with this app. Please expect surprises.
- **Planned:** not supported yet. The app leaves these devices alone.

Wireless devices count both with a cable and through their receiver. Corsair's
wireless keyboards are different: lighting and G-keys need the cable. Logitech
devices say themselves what they can do, so ones that are not listed may work
too. Newer Razer mice are asked whether their buttons can be bound, so that may
work on more than the ones listed with it. SteelSeries mice and mousepads can't say
what they are set to: what you set stays until they lose power. While SteelSeries
GG runs too, the last change wins. The same goes for the programs of ASUS, HyperX
and Wooting. ASUS keyboards, mousepads and stands keep the last colours until they
lose power, too. Firmware updates and pairing are not planned. Cooling, power supplies,
memory and displays are out of scope.
";

    const NOTES: &str = "
Not confirmed on the tested devices yet:

- **Scimitar RGB Elite:** binds on right, middle and profile switch, the sniper
  button, and which light is which. There is an older version of this mouse with
  another protocol (`1B1C:1B8B`); that one has not been tried.
- **Its sensor settings** (polling rate, lift-off distance, angle snapping): reading them
  works, changing them has not been tried. Other Corsair mice with a cable are asked
  which of these they have.
- **Arctis Pro Wireless:** the headset does what its sidetone, switch-off time and
  microphone light are set to.
";

    fn document() -> String {
        // (brand, kind, name) -> (features, tested)
        let mut all: BTreeMap<(&str, String, String), (Vec<&str>, bool)> = BTreeMap::new();
        for b in super::all() {
            for d in b.supported() {
                // The same name can be several product IDs. Show the best one.
                let e = all.entry((b.name(), d.kind, d.name)).or_default();
                if (d.tested, d.features.len()) > (e.1, e.0.len()) {
                    *e = (d.features, d.tested);
                }
            }
        }
        let mut doc = INTRO.to_string();
        for (title, tested) in [("Tested", true), ("Should work", false)] {
            doc += &format!("\n## {title}\n\n| Brand | Kind | Device | What works |\n|---|---|---|---|\n");
            for ((brand, kind, name), (features, t)) in &all {
                if *t == tested && !features.is_empty() {
                    doc += &format!("| {brand} | {kind} | {name} | {} |\n", features.join(", "));
                }
            }
            if tested {
                doc += NOTES;
            }
        }
        doc += "\n## Planned\n\n";
        let mut planned: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
        for ((brand, kind, name), (features, _)) in &all {
            if features.is_empty() {
                planned.entry((brand, kind)).or_default().insert(name);
            }
        }
        for ((brand, kind), names) in planned {
            doc += &format!("- **{brand}, {kind}:** {}\n", names.into_iter().collect::<Vec<_>>().join(", "));
        }
        doc
    }

    #[test]
    fn supported_devices_are_documented() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/supported-devices.md");
        let doc = document();
        if std::env::var_os("HIDRA_WRITE_DOCS").is_some() {
            std::fs::write(path, &doc).unwrap();
        }
        let file = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        assert!(file == doc, "docs/supported-devices.md is out of date; see the top of that file");
    }
}
