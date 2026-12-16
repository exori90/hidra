//! data/razer.csv and data/razer-keys.tsv -> `MODELS` and `LAYOUTS`.

use std::collections::BTreeMap;
use std::{env, fs, path::PathBuf};

fn main() {
    let data = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../data");
    let read = |name: &str| {
        let path = data.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let table = read("razer.csv");
    let mut lines = table.lines().filter(|l| !l.starts_with('#'));
    let header: Vec<&str> = lines.next().expect("header").split(',').collect();
    let mut out = String::from("pub static MODELS: &[Model] = &[\n");
    for line in lines {
        let cells: Vec<&str> = line.split(',').collect();
        assert_eq!(cells.len(), header.len(), "{line}");
        let get = |name: &str| cells[header.iter().position(|h| *h == name).unwrap_or_else(|| panic!("column {name}"))];
        let opt = |name: &str| if get(name).is_empty() { "None".into() } else { format!("Some({})", get(name)) };
        let or_0 = |name: &str| if get(name).is_empty() { "0" } else { get(name) };
        let kind = match get("kind") {
            "mouse" => "Mouse",
            "keyboard" => "Keyboard",
            "mousepad" => "Mousepad",
            "headset" => "Headset",
            "stand" => "Stand",
            k => panic!("kind {k}"),
        };
        let lights = match get("lights") {
            "" => "None".into(),
            format => {
                let format = match format {
                    "extended" => "Extended",
                    "standard" => "Standard",
                    "linear" => "Linear",
                    f => panic!("lights {f}"),
                };
                let zones: Vec<String> = get("zones").split(';').map(|z| z.split_once(':').map(|(n, c)| format!("({n:?}, {c})")).expect("zone")).collect();
                format!(
                    "Some(LightInfo {{ format: Format::{format}, id: {}, led: {}, rows: {}, cols: {}, zones: &[{}], layout: {:?} }})",
                    get("light_id"), get("led"), get("rows"), get("cols"), zones.join(", "), get("layout")
                )
            }
        };
        out += &format!(
            "    Model {{ pid: {}, name: {:?}, kind: Kind::{kind}, wireless: {}, id: {}, wait_ms: {}, battery: {}, charging: {}, dpi_max: {}, lights: {lights}, place: ({}, {}, {}) }},\n",
            get("pid"), get("name"), get("wireless") == "yes", or_0("id"), get("wait_ms"), get("battery") == "yes", get("charging") == "yes",
            opt("dpi_max"), opt("interface"), get("usage_page"), get("usage"),
        );
    }
    out += "];\n\n/// Name, and the keys of each row of lights.\npub static LAYOUTS: &[(&str, &[&[&str]])] = &[\n";
    let keys = read("razer-keys.tsv");
    let mut layouts: BTreeMap<&str, Vec<Vec<&str>>> = BTreeMap::new();
    for line in keys.lines().filter(|l| !l.starts_with('#')) {
        let mut cells = line.split('\t');
        let rows = layouts.entry(cells.next().unwrap()).or_default();
        assert_eq!(cells.next().unwrap(), rows.len().to_string(), "{line}");
        rows.push(cells.collect());
    }
    for (name, rows) in layouts {
        let rows: Vec<String> = rows.iter().map(|r| format!("&{r:?}")).collect();
        out += &format!("    ({name:?}, &[{}]),\n", rows.join(", "));
    }
    out += "];\n";
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("table.rs"), out).unwrap();
}
