//! Icon, version and manifest for the Windows exe.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/app.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/app.ico").set("FileDescription", "Hidra settings").set("ProductName", "Hidra app");
    res.compile().expect("resource compiler");
}
