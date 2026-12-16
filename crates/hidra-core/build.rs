//! data/keys.toml -> `pub static KEY_PLACES: &[KeyPlace]`.

use std::{env, fs, path::PathBuf};

fn main() {
    let table = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../data/keys.toml");
    println!("cargo:rerun-if-changed={}", table.display());
    let keys: toml::Table = fs::read_to_string(&table).expect("read data/keys.toml").parse().unwrap();
    let mut out = String::from("pub static KEY_PLACES: &[KeyPlace] = &[\n");
    for (name, p) in keys["keys"].as_table().unwrap() {
        let n: Vec<i64> = p.as_array().unwrap().iter().map(|n| n.as_integer().unwrap()).collect();
        let along = n.get(3).copied().unwrap_or((2 * n[1] + n[2]) * 255 / 180);
        out.push_str(&format!("    KeyPlace {{ name: {name:?}, row: {}, left: {}, width: {}, along: {along} }},\n", n[0], n[1], n[2]));
    }
    out.push_str("];\n");
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("keys.rs"), out).unwrap();
}
