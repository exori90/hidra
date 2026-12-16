//! Drives the window off-screen; nothing opens on the desktop.

use std::path::PathBuf;

use corsair_settings::SettingsApp;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

fn temp_config(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("corsair-settings-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("config.toml")
}

fn window(path: PathBuf) -> Harness<'static, SettingsApp> {
    Harness::builder()
        .with_size([780.0, 640.0])
        .build_ui_state(|ui, app: &mut SettingsApp| app.show(ui), SettingsApp::open(path))
}

#[test]
fn record_a_key_and_save() {
    let path = temp_config("record");
    let mut w = window(path.clone());
    w.run();
    assert!(!path.exists(), "opening must not write the file");
    let side1 = corsair_devices::MODELS[0].buttons.iter().position(|b| *b == "Side 1").unwrap() - 1; // Left is hidden
    w.get_all_by_label("Record key").nth(side1).unwrap().click();
    w.run();
    w.key_press_modifiers(eframe::egui::Modifiers::CTRL, eframe::egui::Key::Z);
    w.run();
    assert_eq!(w.state().config().profiles[0].binds.get("Side 1").map(String::as_str), Some("ctrl+z"));
    w.get_by_label("Save").click();
    w.run();
    let on_disk = corsair_config::load_from(&path).unwrap();
    assert_eq!(&on_disk, w.state().config());
    w.get_by_label("Saved");
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn a_bad_action_cannot_be_saved() {
    let path = temp_config("bad");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = "[[profiles]]\nname = \"P\"\n[profiles.binds]\n\"side 1\" = \"nonsense\"\n";
    std::fs::write(&path, text).unwrap();
    let mut w = window(path.clone());
    w.run();
    w.get_by_label("Add profile").click();
    w.run();
    w.get_by_label("Save").click();
    w.run();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// Writes a picture for a human to look at:
/// `cargo test -p corsair-settings -- --ignored picture`
#[test]
#[ignore = "needs a GPU adapter; writes target/settings.png"]
fn picture() {
    let path = temp_config("picture");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "[[profiles]]\nname = \"Default\"\n[profiles.binds]\n\"Side 1\" = \"F13\"\n\"Side 2\" = \"media:play_pause\"\n\"Side 3\" = \"ctrl+z\"\n[[profiles]]\nname = \"Game\"\napps = [\"game.exe\"]\n",
    )
    .unwrap();
    let mut w = Harness::builder()
        .with_size([780.0, 640.0])
        .wgpu()
        .build_ui_state(|ui, app: &mut SettingsApp| app.show(ui), SettingsApp::open(path.clone()));
    w.run();
    w.render().unwrap().save(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/settings.png")).unwrap();
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
