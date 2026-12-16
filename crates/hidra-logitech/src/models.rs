//! Known devices, for docs/supported-devices.md only: the app asks the device
//! itself what it can do. Facts from libratbag, Solaar, OpenRGB and HeadsetControl.

use hidra_hid::Supported;

const MOUSE: &[&str] = &["buttons", "DPI"];
const MOUSE_LIT: &[&str] = &["buttons", "DPI", "lighting"];
const MOUSE_WIRELESS: &[&str] = &["buttons", "DPI", "battery"];
const MOUSE_WIRELESS_LIT: &[&str] = &["buttons", "DPI", "lighting", "battery"];

type Row = (&'static str, &'static [&'static str], &'static [&'static str]);

const KNOWN: &[Row] = &[
    ("mouse", MOUSE, &["G302 Daedalus Prime", "G402 Hyperion Fury", "G502 Proteus Core", "G502 X", "MX518 Legendary", "M500s"]),
    ("mouse", MOUSE_LIT, &["G102 / G203", "G303 Daedalus Apex", "G403", "G403 Hero", "G502 Proteus Spectrum", "G502 Hero", "G Pro", "G Pro Hero"]),
    (
        "mouse",
        MOUSE_WIRELESS,
        &[
            "G303 Shroud Edition", "G305", "G502 X Lightspeed", "G602", "G603", "G604", "Pro X Superlight", "M585 / M590", "M720 Triathlon", "MX Anywhere 2", "MX Anywhere 2S",
            "MX Anywhere 3", "MX Anywhere 3S", "MX Ergo", "MX Master", "MX Master 2S", "MX Master 3", "MX Master 3S", "MX Master 4", "MX Vertical",
        ],
    ),
    (
        "mouse",
        MOUSE_WIRELESS_LIT,
        &["G403 Wireless", "G502 Lightspeed", "G502 X Plus", "G703", "G703 Hero", "G705", "G900 Chaos Spectrum", "G903", "G903 Hero", "G Pro Wireless"],
    ),
    ("keyboard", &["lighting"], &["G213 Prodigy", "G410 Atlas Spectrum", "G512", "G513", "G610 Orion", "G810 Orion Spectrum", "G Pro Keyboard"]),
    ("keyboard", &["G-keys", "lighting"], &["G815", "G910 Orion Spark"]),
    ("keyboard", &["G-keys", "lighting", "battery"], &["G915"]),
    ("keyboard", &["lighting", "battery"], &["G515 Lightspeed TKL", "G915 TKL"]),
    ("keyboard", &["battery"], &["Craft", "K375s", "K380", "K470", "K780", "K800", "MX Keys"]),
    ("headset", &["sidetone"], &["G431", "G432", "G433", "G Pro", "G Pro X"]),
    ("headset", &["sidetone", "automatic switch-off", "battery"], &["G533", "G535", "G Pro X Wireless"]),
    ("headset", &["G-keys", "lighting", "sidetone"], &["G633 Artemis Spectrum", "G635"]),
    ("headset", &["G-keys", "lighting", "sidetone", "automatic switch-off", "battery"], &["G733", "G933 Artemis Spectrum", "G935"]),
    // Older protocols than HID++ 2.0.
    ("mouse", &[], &["G300", "G500", "G500s", "G600", "G700", "G700s", "G9", "G9x", "M570", "M705"]),
    // Another protocol.
    ("headset", &[], &["Astro A20 X", "Astro A50", "G522", "G735", "Pro X 2 Lightspeed", "Pro X 3 Lightspeed"]),
];

pub fn supported() -> Vec<Supported> {
    let one = |(kind, features, names): &Row| {
        let (kind, features) = (kind.to_string(), features.to_vec());
        names.iter().map(move |n| Supported { kind: kind.clone(), name: n.to_string(), features: features.clone(), tested: false }).collect::<Vec<_>>()
    };
    KNOWN.iter().flat_map(one).collect()
}
