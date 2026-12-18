//! Drives the window off-screen; nothing opens on the desktop.

use std::path::{Path, PathBuf};

use hidra_config::battery::{self, History};
use hidra_config::devices::DeviceSettings;
use hidra_config::status::{self, Paused, Status};
use hidra_config::{load_from, Effect, Values};
use hidra_core::model::Kind;
use hidra_core::settings::{self, Control, Owner, Setting};
use hidra_settings::panel::Panel;
use hidra_settings::{theme, SettingsApp};
use eframe::egui::accesskit::Role;
use eframe::egui::{Event, Key, Modifiers, PointerButton, Theme};
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, HarnessBuilder};

type Window = Harness<'static, SettingsApp>;

fn temp_config(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hidra-settings-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("config.toml")
}

fn clean(path: &Path) {
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

fn start(builder: HarnessBuilder<SettingsApp>, path: &Path) -> Window {
    start_with(builder, path, &["Scimitar RGB Elite (Bragi)"])
}

fn start_with(builder: HarnessBuilder<SettingsApp>, path: &Path, mice: &[&str]) -> Window {
    run(builder, fixture(path, mice).past_home())
}

/// The window with these mice and keyboards, a headset and two batteries.
fn fixture(path: &Path, mice: &[&str]) -> SettingsApp {
    let mice = mice.iter().map(|n| corsair_devices::MODELS.iter().find(|m| m.name == *n).unwrap()).collect();
    let presets = (0..).zip(["Balanced", "Music", "Voice"].map(String::from)).collect();
    let equalizer = Setting::new(settings::EQUALIZER, "equalizer", "The presets in the base station.", 0, Control::Choice(presets)).quick();
    let headset = DeviceSettings {
        name: "Arctis Pro Wireless".into(),
        owner: Owner::Headset,
        set: Values::new(),
        now: Values::from([("sidetone".into(), 5)]),
        settings: vec![settings::sidetone(9), settings::auto_off(&[0, 10, 20, 30, 40, 50, 60, 70, 80, 90]), equalizer],
    };
    let rates = [(500, "500 times a second"), (1000, "1000 times a second")].map(|(v, n)| (v, n.to_string()));
    let mouse = DeviceSettings {
        name: "Scimitar RGB Elite (Bragi)".into(),
        owner: Owner::Mouse,
        now: Values::from([("polling_rate".into(), 1000)]),
        settings: vec![Setting::new("polling_rate", "polling rate", "How often the mouse reports.", 1000, Control::Choice(rates.into()))],
        ..headset.clone()
    };
    SettingsApp::open(path.into()).with_mice(mice).with_devices(vec![mouse, headset]).with_batteries(batteries())
}

/// Four days of a mouse that was charged once, and of a headset with four levels.
fn batteries() -> Vec<History> {
    let (mut mouse, mut headset) = (History::new("Dark Core RGB Pro", 1), History::new("Arctis Pro Wireless", 25));
    let now = battery::now();
    let start = now - 4 * battery::DAY + 11 * 3600;
    let (mut level, mut charging) = (6400, false);
    for t in (start..=now).step_by(60) {
        let hour = (t - start) / 3600 % 24;
        if hour >= 14 {
            continue;
        }
        charging = if charging { level < 10_000 } else { level < 1500 };
        level = if charging { level + 60 } else { level - 4 };
        mouse.add(t, (level / 100) as u8, charging, 150);
        if hour < 6 && t < start + 3 * battery::DAY + 2 * 3600 {
            headset.add(t, 100 - 25 * ((t - start) / battery::DAY) as u8, false, 150);
        }
    }
    vec![mouse, headset]
}

fn run(builder: HarnessBuilder<SettingsApp>, app: SettingsApp) -> Window {
    let mut themed = false;
    let mut w = builder.with_size([980.0, 720.0]).build_ui_state(
        move |ui, app: &mut SettingsApp| {
            // Fonts apply from the next frame on.
            if !std::mem::replace(&mut themed, true) {
                theme::apply(ui.ctx());
                return;
            }
            app.show(ui)
        },
        app,
    );
    w.run_steps(3);
    w
}

fn window(path: &Path) -> Window {
    start(Harness::builder(), path)
}

fn click<S>(w: &mut Harness<'static, S>, label: &str) {
    w.get_by_label(label).click();
    w.run_steps(3);
}

/// Scrolled into view first, as a person would, for a page longer than the window.
fn click_seen(w: &mut Window, label: &str) {
    w.get_by_label(label).scroll_to_me();
    // It scrolls smoothly.
    w.run_steps(30);
    click(w, label);
}

fn click_containing(w: &mut Window, label: &str) {
    w.get_by_label_contains(label).click();
    w.run_steps(3);
}

/// Long enough for the automatic save.
fn wait(w: &mut Window) {
    w.run_steps(20);
}

#[test]
fn record_a_key_and_undo() {
    let path = temp_config("record");
    let mut w = window(&path);
    wait(&mut w);
    assert!(!path.exists(), "opening must not write the file");
    click_containing(&mut w, "Side 1: ");
    click(&mut w, "Key or shortcut");
    w.key_press_modifiers(Modifiers::CTRL, Key::Z);
    wait(&mut w);
    let c = load_from(&path).unwrap();
    assert_eq!(c.profiles[0].binds["Side 1"], "ctrl+z");
    w.get_by_label_contains("Ctrl + Z   (click to change)");

    click(&mut w, "Media and volume");
    assert_eq!(w.state().config(), &c, "nothing changes until something is chosen");
    click(&mut w, "Mute");
    wait(&mut w);
    assert_eq!(load_from(&path).unwrap().profiles[0].binds["Side 1"], "media:mute");

    click(&mut w, "Undo changes");
    wait(&mut w);
    assert!(load_from(&path).unwrap().profiles[0].binds.is_empty());
    clean(&path);
}

fn new_user(builder: HarnessBuilder<SettingsApp>, path: &Path, status: Status) -> Window {
    run(builder, SettingsApp::open(path.into()).with_welcome().with_status(status))
}

#[test]
fn the_welcome_page_is_shown_once() {
    let path = temp_config("welcome");
    let status = Status { devices: vec!["Basilisk V3 Pro".into()], paused: vec![Paused { brand: "Corsair".into(), program: "its.exe".into() }], denied: vec!["G502".into()], ..Status::default() };
    let mut w = new_user(Harness::builder(), &path, status);
    w.get_by_label_contains("Basilisk V3 Pro");
    w.get_by_label_contains("Corsair devices are left alone while its.exe is running");
    w.get_by_label_contains("doesn't let Hidra use G502");
    click(&mut w, "Look for new versions by itself");
    click(&mut w, "Get started");
    wait(&mut w);
    assert!(w.query_by_label("Get started").is_none());
    let c = load_from(&path).unwrap();
    assert!(c.welcomed && !c.check_updates);
    let w = new_user(Harness::builder(), &path, Status::default());
    assert!(w.query_by_label("Get started").is_none());
    // Someone who had the app before there was a welcome page.
    std::fs::write(&path, "check_updates = true\n").unwrap();
    let w = new_user(Harness::builder(), &path, Status::default());
    assert!(w.query_by_label("Get started").is_none());
    clean(&path);
}

#[test]
fn a_crash_is_shown_until_it_is_closed() {
    let path = temp_config("crash");
    let dir = path.parent().unwrap();
    let report = dir.join("crash-2026-12-16-120000.txt");
    std::fs::write(&report, "x").unwrap();
    let mut w = run(Harness::builder(), SettingsApp::open(path.clone()).with_crash(report.clone()));
    click(&mut w, "Close");
    assert!(w.query_by_label("Close").is_none());
    assert!(!report.exists() && dir.join("seen-2026-12-16-120000.txt").exists());
    clean(&path);
}

#[test]
fn lighting_and_dpi_are_saved() {
    let path = temp_config("light");
    let mut w = window(&path);
    click(&mut w, "Lighting");
    click(&mut w, "Steady colour");
    click(&mut w, "All lights: Red");
    click(&mut w, "Use a different colour for each light");
    click(&mut w, "Logo: Green");
    click(&mut w, "DPI");
    click(&mut w, "+ Add a step");
    wait(&mut w);
    let c = load_from(&path).unwrap();
    assert_eq!(c.lighting.effect, Effect::Static);
    assert_eq!(c.lighting.colors(&["Logo", "Scroll wheel"]), [[0, 255, 0], [255, 0, 0]]);
    assert_eq!(c.dpi.stages, [800, 1500, 3000, 6000, 9000, 13500]);
    clean(&path);
}

#[test]
fn make_a_macro_and_rename_it() {
    let path = temp_config("macro");
    let mut w = window(&path);
    click_containing(&mut w, "Side 1: ");
    click(&mut w, "Macro");
    click(&mut w, "Make a macro");
    click(&mut w, "Record keys and clicks");
    w.key_press_modifiers(Modifiers::CTRL, Key::A);
    w.run_steps(1);
    w.key_press(Key::Space); // recorded, not a click on the button
    wait(&mut w);
    let pad = w.get_by_label("Place for clicks").rect().center();
    for (button, pressed) in [(PointerButton::Secondary, true), (PointerButton::Secondary, false)] {
        w.event(Event::PointerButton { pos: pad, button, pressed, modifiers: Modifiers::NONE });
        w.run_steps(1);
    }
    click(&mut w, "Stop recording");
    click(&mut w, "+ Text");
    w.get_by_label("Type").focus();
    w.run_steps(2);
    w.get_by_label("Type").type_text("Hi there ");
    click(&mut w, "While held");

    click(&mut w, "Buttons");
    click_containing(&mut w, "Side 1: ");
    click(&mut w, "Macro");
    click(&mut w, "Macro 1");
    click(&mut w, "Edit macros");
    w.get_by_label("Name:").focus();
    w.run_steps(2);
    w.key_press(Key::End);
    w.get_by_label("Name:").type_text("2");
    wait(&mut w);
    let c = load_from(&path).unwrap();
    assert_eq!(c.profiles[0].binds["Side 1"], "macro:Macro 12");
    let m = &c.macros["Macro 12"];
    assert_eq!((m.steps[0].as_str(), m.steps.last().unwrap().as_str()), ("ctrl+a", "text:Hi there "));
    assert!(m.steps.contains(&"space".to_string()), "{:?}", m.steps);
    let n = m.steps.len();
    assert_eq!(m.steps[n - 2], "mouse:right", "a click after a pause, {:?}", m.steps);
    assert!(m.steps[n - 3].starts_with("wait "), "{:?}", m.steps);
    assert!(m.resolve("x").is_some());

    click(&mut w, "Delete");
    wait(&mut w);
    let c = load_from(&path).unwrap();
    assert!(c.macros.is_empty() && c.profiles[0].binds.is_empty());
    clean(&path);
}

#[test]
fn a_keyboard_has_its_own_lighting_and_keys() {
    let path = temp_config("keyboard");
    let mut w = start_with(Harness::builder(), &path, &["K95 Platinum XT"]);
    assert!(w.query_by_label("DPI").is_none());
    click_containing(&mut w, "G1: ");
    click(&mut w, "Media and volume");
    click(&mut w, "Mute");
    click(&mut w, "Lighting");
    click(&mut w, "Steady colour");
    click_seen(&mut w, "All keys: Green");
    click_seen(&mut w, "Single keys: Blue");
    click_seen(&mut w, "W key");
    click_seen(&mut w, "Esc key");
    click_seen(&mut w, "Single keys: Green");
    click_seen(&mut w, "Esc key");
    wait(&mut w);
    let c = load_from(&path).unwrap();
    assert_eq!(c.profiles[0].binds["G1"], "media:mute");
    assert_eq!((c.keyboard_lighting.effect, c.keyboard_lighting.color.as_str()), (Effect::Static, "#00ff00"));
    assert_eq!(c.keyboard_lighting.zones, [("W".to_string(), "#0040ff".to_string())].into(), "Esc follows all keys again");
    assert_eq!(c.lighting.effect, Effect::Own, "the mouse keeps its lights");
    clean(&path);

    // A keyboard without keys to bind starts on its lighting.
    let w = start_with(Harness::builder(), &temp_config("keyboard2"), &["K70 PRO"]);
    assert!(w.query_by_label("Keys").is_none());
    w.get_by_label("Keyboard's own");
}

#[test]
fn a_mousepad_has_its_own_lighting() {
    let path = temp_config("pad");
    let mut w = start_with(Harness::builder(), &path, &["MM700 RGB"]);
    assert!(w.query_by_label("Buttons").is_none() && w.query_by_label("Macros").is_none());
    w.get_by_label("Mousepad's own");
    click(&mut w, "Rainbow");
    wait(&mut w);
    let c = load_from(&path).unwrap();
    assert_eq!((c.mousepad_lighting.effect, c.lighting.effect), (Effect::Rainbow, Effect::Own));
    clean(&path);
}

#[test]
fn headset_settings_start_out_untouched() {
    let path = temp_config("headset");
    let mut w = window(&path);
    click(&mut w, "Headset");
    wait(&mut w);
    assert!(!path.exists());
    w.get_by_label("Now: 5");
    click(&mut w, "Set the sidetone"); // starts with how it is set
    wait(&mut w);
    assert!(w.query_by_label("Now: 5").is_none());
    assert_eq!(load_from(&path).unwrap().headset, Values::from([("sidetone".into(), 5)]));
    click(&mut w, "Set the sidetone");
    click(&mut w, "Set the switch-off time");
    wait(&mut w);
    assert_eq!(load_from(&path).unwrap().headset, Values::from([("auto_off_minutes".into(), 30)]));
    clean(&path);
}

const GAME: &str = "[[profiles]]\nname = \"Default\"\n[[profiles]]\nname = \"Game\"\napps = [\"game.exe\"]\n";

#[test]
fn a_game_gets_its_own_everything() {
    let path = temp_config("game");
    std::fs::write(&path, GAME).unwrap();
    let mut w = window(&path);
    click(&mut w, "Game");
    click(&mut w, "Lighting"); // still for the game
    w.get_by_label("The same as for all programs.");
    click(&mut w, "Its own lighting");
    click(&mut w, "Rainbow");
    click(&mut w, "DPI");
    click(&mut w, "Its own DPI steps");
    click(&mut w, "+ Add a step");
    click(&mut w, "Headset");
    assert!(w.query_by_label("Set the sidetone").is_none());
    click(&mut w, "Set the equalizer");
    wait(&mut w);
    let c = load_from(&path).unwrap();
    let (game, all) = (&c.profiles[1], load_from(Path::new("no such file")).unwrap());
    assert_eq!((&c.lighting, &c.dpi, &c.headset), (&all.lighting, &all.dpi, &all.headset));
    assert_eq!(game.lighting.as_ref().unwrap().effect, Effect::Rainbow);
    assert_eq!(game.dpi.as_ref().unwrap().stages.len(), all.dpi.stages.len() + 1);
    assert_eq!(game.headset, Values::from([("equalizer".into(), 0)]));
    click(&mut w, "DPI");
    click(&mut w, "Its own DPI steps");
    wait(&mut w);
    assert_eq!(load_from(&path).unwrap().profiles[1].dpi, None);
    clean(&path);
}

#[test]
fn switching_with_a_button_and_a_hotkey() {
    let path = temp_config("switch");
    std::fs::write(&path, GAME).unwrap();
    let mut w = window(&path);
    click_containing(&mut w, "Side 1: ");
    click(&mut w, "Switch profile or sound");
    click(&mut w, "Music");
    w.get_by_label("Side 1: Equalizer: Music");
    click(&mut w, "Hotkeys");
    click(&mut w, "+ Add a hotkey");
    w.key_press(Key::P);
    w.run_steps(3);
    w.get_by_label_contains("Hold Ctrl or Alt");
    w.key_press_modifiers(Modifiers { ctrl: true, alt: true, ..Modifiers::NONE }, Key::P);
    wait(&mut w);
    let c = load_from(&path).unwrap();
    assert_eq!(c.profiles[0].binds["Side 1"], "equalizer:Music");
    assert_eq!(c.hotkeys.iter().next().unwrap(), (&"ctrl+alt+p".to_string(), &"profile:next".to_string()));
    click(&mut w, "Remove");
    wait(&mut w);
    assert!(load_from(&path).unwrap().hotkeys.is_empty());
    clean(&path);
}

#[test]
fn a_profile_from_a_file() {
    let path = temp_config("share");
    std::fs::write(&path, GAME).unwrap();
    let file = path.with_file_name("Friend.hidra");
    std::fs::write(&file, "hidra_profile = 1\n[profile]\napps = [\"game.exe\"]\n[profile.binds]\n\"Side 1\" = \"F5\"\n\"Side 2\" = \"launch:C:/a.exe\"\n").unwrap();
    let mut w = window(&path);
    w.state_mut().open_profile(&path);
    w.run_steps(3);
    w.get_by_label_contains("isn't a profile from Hidra");
    for add in [false, true] {
        w.state_mut().open_profile(&file);
        w.run_steps(3);
        w.get_by_label("Side 2: Open C:/a.exe");
        w.get_by_label_contains("You have a profile for game.exe already");
        click(&mut w, if add { "Add the profile" } else { "Cancel" });
        assert_eq!(w.state().config().profiles.len(), if add { 3 } else { 2 });
    }
    wait(&mut w);
    let p = &load_from(&path).unwrap().profiles[2];
    assert_eq!((p.name.as_str(), p.binds.len(), p.apps.len()), ("Friend", 1, 0), "no program opens without being asked for");
    w.get_by_label("Side 1: F5");
    click(&mut w, "Share");
    click(&mut w, "Save this profile as a file");
    w.get_by_label("Share \"Friend\"");
    clean(&path);
}

#[test]
fn batteries_have_a_page() {
    let path = temp_config("battery");
    let mut w = window(&path);
    click(&mut w, "Battery");
    w.get_by_label("Battery of Arctis Pro Wireless");
    for span in ["Day", "Month"] {
        click(&mut w, span);
    }
    w.get_by_label("Battery of Dark Core RGB Pro").hover();
    w.run_steps(3);
    assert!(!path.exists());
    clean(&path);
}

/// The quick panel, with the same devices as the window.
fn panel(builder: HarnessBuilder<Panel>, path: &Path, requests: &Path) -> Harness<'static, Panel> {
    let panel = Panel::new(fixture(path, &["Scimitar RGB Elite (Bragi)"]), None).sending_to(requests.into());
    let mut themed = false;
    let mut w = builder.with_size([340.0, 600.0]).build_ui_state(
        move |ui, p: &mut Panel| {
            if !std::mem::replace(&mut themed, true) {
                theme::apply(ui.ctx());
            }
            eframe::egui::Frame::new().inner_margin(16).show(ui, |ui| p.show(ui));
        },
        panel,
    );
    w.run_steps(3);
    w
}

#[test]
fn the_panel_asks_the_tray_app() {
    use hidra_config::request::{take, Request};
    let path = temp_config("panel");
    std::fs::write(&path, GAME).unwrap();
    let requests = path.with_file_name("request.toml");
    let mut w = panel(Harness::builder(), &path, &requests);
    w.get_by_label("Dark Core RGB Pro");
    for (label, asked) in [("Game", Request::Profile { index: 1 }), ("Music", Request::Equalizer { name: "Music".into() }), ("1500", Request::Dpi { step: 1 })] {
        click(&mut w, label);
        assert_eq!(take(&requests), Some(asked));
    }
    // What is in use already isn't asked for again.
    click(&mut w, "Game");
    assert_eq!(take(&requests), None);
    clean(&path);
}

/// What the tray app would say for the fixture.
fn seen() -> Status {
    let battery = |kind, name: &str, percent, step, charging| status::Battery { name: name.into(), kind: Some(kind), percent, step, charging, left: Some(30 * 3600), estimate: (step > 1).then_some(percent - 9) };
    Status {
        batteries: vec![battery(Kind::Mouse, "Dark Core RGB Pro", 62, 1, true), battery(Kind::Headset, "Arctis Pro Wireless", 25, 25, false)],
        profile: Some("Game".into()),
        equalizer: Some("Music".into()),
        dpi: Some(1500),
        ..Status::default()
    }
}

/// The example on the page has the same words.
fn tick(w: &mut Window, label: &str) {
    w.get_by_role_and_label(Role::CheckBox, label).scroll_to_me();
    w.run_steps(30);
    w.get_by_role_and_label(Role::CheckBox, label).click();
    w.run_steps(3);
}

#[test]
fn the_widget_has_a_page() {
    let path = temp_config("widget");
    std::fs::write(&path, GAME).unwrap();
    let mut w = run(Harness::builder(), fixture(&path, &["Scimitar RGB Elite (Bragi)"]).with_status(seen()));
    click(&mut w, "Widget");
    assert!(w.query_by_label("Always").is_none());
    click(&mut w, "Show the widget");
    w.get_by_label_contains("Dark Core RGB Pro 62%, Charging");
    tick(&mut w, "Arctis Pro Wireless");
    assert!(w.query_by_label_contains("~16%").is_none(), "it is gone from the example");
    click_seen(&mut w, "The DPI of the mouse");
    click_seen(&mut w, "Only while one of these is true");
    tick(&mut w, "Game");
    wait(&mut w);
    let c = load_from(&path).unwrap().widget;
    assert!(c.on && c.dpi && !c.always && c.below == 20);
    assert_eq!((c.hidden, c.profiles), (vec!["Arctis Pro Wireless".to_string()], vec!["Game".to_string()]));
    tick(&mut w, "Game");
    tick(&mut w, "A battery is at or below");
    w.get_by_label("Choose at least one, or it never shows.");
    clean(&path);
}

#[test]
fn home_has_a_card_for_each_device() {
    let path = temp_config("home");
    let mut w = start_with(Harness::builder(), &path, &["Scimitar RGB Elite (Bragi)", "K95 Platinum XT"]);
    click(&mut w, "Home");
    w.get_by_label("Your devices");
    for name in ["Scimitar RGB Elite", "Arctis Pro Wireless", "Dark Core RGB Pro"] {
        w.get_by_label(&format!("Settings of {name}"));
    }
    // A card opens the settings of its device.
    click(&mut w, "Settings of K95 Platinum XT");
    w.get_by_label_contains("G1: ");
    click(&mut w, "Home");
    click(&mut w, "Settings of Arctis Pro Wireless");
    w.get_by_label_contains("The presets in the base station");
    assert!(!path.exists());
    clean(&path);
}

#[test]
fn sensor_settings_of_the_shown_mouse() {
    let path = temp_config("sensor");
    let mut w = start_with(Harness::builder(), &path, &["Scimitar RGB Elite (Bragi)"]);
    click(&mut w, "Sensor");
    click(&mut w, "Set the polling rate");
    wait(&mut w);
    assert_eq!(load_from(&path).unwrap().mouse, Values::from([("polling_rate".into(), 1000)]));
    let w = start_with(Harness::builder(), &path, &["K95 Platinum XT"]);
    assert!(w.query_by_label("Sensor").is_none());
    clean(&path);
}

#[test]
fn an_unreadable_file_is_kept_until_the_user_agrees() {
    let path = temp_config("bad");
    std::fs::write(&path, "profiles = 3").unwrap();
    let mut w = window(&path);
    click_containing(&mut w, "Side 2: ");
    w.get_by_label("Do nothing").scroll_to_me();
    w.run_steps(5);
    click(&mut w, "Do nothing");
    wait(&mut w);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "profiles = 3");
    click(&mut w, "Start over with new settings");
    assert_eq!(load_from(&path).unwrap().profiles[0].binds["Side 2"], "disabled");
    assert_eq!(std::fs::read_to_string(path.with_extension("toml.bak")).unwrap(), "profiles = 3");
    clean(&path);
}

/// Writes pictures for a human to look at:
/// `cargo test -p hidra-settings -- --ignored pictures`
#[test]
#[ignore = "needs a GPU adapter; writes target/ui-*.png"]
fn pictures() {
    let path = temp_config("pictures");
    let mut text = String::from("[lighting]\neffect = \"rainbow\"\n[[profiles]]\nname = \"Default\"\n[profiles.binds]\n");
    for i in 1..=12 {
        text += &format!("\"Side {i}\" = \"F{i}\"\n");
    }
    text += "[[profiles]]\nname = \"Game\"\napps = [\"game.exe\"]\n[profiles.binds]\n\"Side 1\" = \"ctrl+shift+s\"\n\"Side 2\" = \"media:play_pause\"\n\"Side 3\" = \"launch:C:\\\\Program Files\\\\Some Long Program Name.exe\"\n\"Side 4\" = \"dpi:sniper\"\n[macros.\"Copy all\"]\nsteps = [\"ctrl+a\", \"wait 50\", \"ctrl+c\", \"text:Copied!\", \"mouse:left\"]\n";
    std::fs::write(&path, text).unwrap();
    for (theme, suffix) in [(Theme::Dark, ""), (Theme::Light, "-light")] {
        let mut w = start(Harness::builder().with_theme(theme).wgpu(), &path);
        let shot = |w: &mut Window, name: &str| {
            w.remove_cursor();
            w.run_steps(3);
            let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
            let picture = w.render().unwrap();
            picture.save(format!("{root}/target/ui-{name}{suffix}.png")).unwrap();
            // The ones in the README.
            let file = [("home", "home"), ("profile", "buttons"), ("key-colours", "keyboard"), ("widget", "widget")].iter().find(|(n, _)| *n == name && suffix.is_empty());
            if let Some((_, file)) = file {
                picture.save(format!("{root}/docs/images/{file}.png")).unwrap();
            }
        };
        shot(&mut w, "start");
        let mut p = panel(Harness::builder().with_theme(theme).wgpu(), &path, &path.with_file_name("request.toml"));
        p.run_steps(3);
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        p.render().unwrap().save(format!("{root}/target/ui-panel{suffix}.png")).unwrap();
        let mut g = run(Harness::builder().with_theme(theme).wgpu(), fixture(&path, &["Scimitar RGB Elite (Bragi)"]).with_status(seen()));
        click(&mut g, "Widget");
        click(&mut g, "Show the widget");
        for tick in ["The equalizer of the headset", "The DPI of the mouse"] {
            click(&mut g, tick);
        }
        shot(&mut g, "widget");
        click_seen(&mut g, "Only while one of these is true");
        click_seen(&mut g, "A device has just come or gone");
        g.get_by_label("Back to the corner").scroll_to_me();
        g.run_steps(30);
        shot(&mut g, "widget-rules");
        for (size, percent) in [("Small", 20), ("Large", 60)] {
            click_seen(&mut g, size);
            g.get_by_role_and_label(Role::SpinButton, "Background").scroll_to_me();
            g.run_steps(30);
            let slider = g.get_by_role_and_label(Role::SpinButton, "Background");
            slider.click();
            g.run_steps(3);
            g.key_press_modifiers(Modifiers::CTRL, Key::A);
            g.event(Event::Text(percent.to_string()));
            g.key_press(Key::Enter);
            g.run_steps(3);
            shot(&mut g, &format!("widget-{}", size.to_lowercase()));
        }
        for (tick, name) in [("The names of the devices", "names"), ("How long they will last", "only-names"), ("The names of the devices", "bars")] {
            click_seen(&mut g, tick);
            shot(&mut g, &format!("widget-{name}"));
        }
        // The smallest the window can be.
        g.set_size([900.0, 560.0].into());
        shot(&mut g, "widget-narrow");
        click(&mut g, "Show the widget");
        wait(&mut g);
        click_containing(&mut w, "Home");
        w.get_by_label("Your devices");
        shot(&mut w, "home");
        click_containing(&mut w, "Buttons");
        click_containing(&mut w, "Side 1: ");
        shot(&mut w, "buttons");
        click(&mut w, "Game");
        click_containing(&mut w, "Side 2: ");
        shot(&mut w, "profile");
        click(&mut w, "+ Add a program");
        shot(&mut w, "add-program");
        click(&mut w, "Cancel");
        click(&mut w, "Macros");
        shot(&mut w, "macros");
        click(&mut w, "Lighting");
        click(&mut w, "Its own lighting");
        shot(&mut w, "lighting");
        click(&mut w, "Steady colour");
        click(&mut w, "Use a different colour for each light");
        shot(&mut w, "colours");
        click(&mut w, "DPI");
        shot(&mut w, "dpi");
        click(&mut w, "Sensor");
        click(&mut w, "Set the polling rate");
        shot(&mut w, "sensor");
        click(&mut w, "Headset");
        click(&mut w, "Set the equalizer");
        shot(&mut w, "headset-game");
        click(&mut w, "All programs");
        click(&mut w, "Set the sidetone");
        click(&mut w, "Set the switch-off time");
        shot(&mut w, "headset");
        click(&mut w, "Hotkeys");
        click(&mut w, "+ Add a hotkey");
        w.key_press_modifiers(Modifiers { ctrl: true, alt: true, ..Modifiers::NONE }, Key::P);
        w.run_steps(3);
        shot(&mut w, "hotkeys");
        click(&mut w, "Battery");
        shot(&mut w, "battery");
        click(&mut w, "Buttons");
        click(&mut w, "Share");
        click(&mut w, "Save this profile as a file");
        shot(&mut w, "share");
        click(&mut w, "Cancel");
        click(&mut w, "General");
        shot(&mut w, "general");
        let found = ["Basilisk V3 Pro", "K95 Platinum XT", "Arctis Pro Wireless"].map(String::from).to_vec();
        shot(&mut new_user(Harness::builder().with_theme(theme).wgpu(), &temp_config("new"), Status { devices: found, ..Status::default() }), "welcome");
        let mut c = run(Harness::builder().with_theme(theme).wgpu(), SettingsApp::open(path.clone()).with_crash("crash-1.txt".into()));
        shot(&mut c, "crash");
        let mut k = start_with(Harness::builder().with_theme(theme).wgpu(), &path, &["K95 Platinum XT", "Scimitar RGB Elite (Bragi)"]);
        click_containing(&mut k, "G1: ");
        shot(&mut k, "keys");
        k.set_size([900.0, 560.0].into());
        shot(&mut k, "keys-narrow");
        k.set_size([980.0, 720.0].into());
        click(&mut k, "Lighting");
        click(&mut k, "Rainbow");
        shot(&mut k, "keyboard-lighting");
        click(&mut k, "Steady colour");
        for key in ["W key", "A key", "S key", "D key"] {
            click(&mut k, key);
        }
        shot(&mut k, "key-colours");
        let mut z = start_with(Harness::builder().with_theme(theme).wgpu(), &path, &["K55 RGB"]);
        click(&mut z, "Lighting");
        click(&mut z, "Rainbow");
        shot(&mut z, "zones");
        let mut p = start_with(Harness::builder().with_theme(theme).wgpu(), &path, &["MM800 RGB Polaris"]);
        click(&mut p, "Rainbow");
        shot(&mut p, "mousepad");
        click(&mut w, "Undo changes");
        wait(&mut w);
    }
    clean(&path);
}
