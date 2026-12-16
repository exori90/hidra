//! corsair-tray: battery for Corsair wireless devices in the notification
//! area (milestone 2) and software mouse binds (milestone 3).
//!
//! Battery is read-only. Binds switch the mouse to software mode only when a
//! profile binds something; the mode and key map are restored on Quit, on
//! logoff/shutdown, on panic, and at the next start after a crash.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod dpi;
mod icon;
#[cfg(windows)]
mod input;
mod state;
mod worker;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
fn main() {
    eprintln!("corsair-tray currently runs on Windows only.");
}

#[cfg(windows)]
use corsair_config as config;

#[cfg(windows)]
fn main() {
    use std::sync::atomic::Ordering;
    use std::sync::mpsc;
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    if std::env::args().any(|a| a == "--quit") {
        std::process::exit(i32::from(!win::quit_running_instance()));
    }
    // Windows starts us this way at login. Started by hand, from the Start menu,
    // the app also opens the settings, so that something is seen to happen.
    let background = std::env::args().any(|a| a == "--background");
    init_logging();
    if !win::single_instance() {
        tracing::info!("already running");
        if !background {
            open_settings();
        }
        return;
    }
    tracing::info!("corsair-tray {} starting, uiAccess: {}", env!("CARGO_PKG_VERSION"), win::has_ui_access());
    let mut cfg = config::load();
    std::panic::set_hook(Box::new(|info| {
        tracing::error!("panic: {info}; restoring devices");
        corsair_core::safety::restore_all();
    }));
    win::watch_session_end();

    let ui_thread = win::current_thread_id();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        MENU_EVENTS.lock().unwrap().push(e);
        win::post_wake(ui_thread);
    })));

    // A left click opens the settings; the right click is for the menu.
    TrayIconEvent::set_event_handler(Some(|e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            open_settings();
        }
    }));

    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (snap_tx, snap_rx) = mpsc::channel();
    let worker_cfg = cfg.clone();
    let inject: worker::Injector = std::sync::Arc::new(input::perform);
    let worker = std::thread::spawn(move || {
        worker::run(cmd_rx, snap_tx, move || win::post_wake(ui_thread), worker_cfg, inject)
    });
    win::register_hotplug(cmd_tx.clone());
    win::track_foreground(cmd_tx.clone());
    win::watch_dir(config::config_dir(), move || {
        CONFIG_CHANGED.store(true, Ordering::SeqCst);
        win::post_wake(ui_thread);
    });

    let menu = Menu::new();
    let refresh = MenuItem::new("Look for devices again", true, None);
    let autostart = CheckMenuItem::new("Start with Windows", true, config::autostart::enabled(), None);
    let settings = MenuItem::new("Settings", true, None);
    let open_cfg = MenuItem::new("Open settings file", true, None);
    let open_log = MenuItem::new("Open log folder", true, None);
    let quit = MenuItem::new("Quit", true, None);
    let status = MenuItem::new("Starting...", false, None);
    let _ = menu.append(&status);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let more = Submenu::new("More", true);
    for item in [&refresh, &open_cfg, &open_log] {
        let _ = more.append(item);
    }
    for item in [&settings as &dyn tray_icon::menu::IsMenuItem, &autostart, &more, &PredefinedMenuItem::separator(), &quit] {
        let _ = menu.append(item);
    }

    // A battery when there is one to show, else the app's own icon.
    let make_icon = |p: Option<u8>, s, t| {
        let px = if p.is_some() { icon::battery_rgba(p, s, t) } else { corsair_core::icon::app_icon(icon::SIZE) };
        Icon::from_rgba(px, icon::SIZE, icon::SIZE).ok()
    };
    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu.clone()))
        .with_menu_on_left_click(false)
        .with_tooltip("Corsair: starting")
        .with_icon(make_icon(None, None, cfg.low_battery_percent).expect("icon"))
        .build()
    {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("cannot create tray icon: {e}");
            return;
        }
    };

    if !background {
        open_settings();
    }

    let mut device_items: Vec<MenuItem> = Vec::new();
    let mut notifier = state::LowBatteryNotifier::default();

    win::message_loop(|| {
        // Snapshots from the worker.
        while let Ok(snap) = snap_rx.try_recv() {
            autostart.set_checked(config::autostart::enabled());
            let _ = tray.set_tooltip(Some(snap.tooltip()));
            let (p, s) = snap.lowest().map_or((None, None), |(p, s)| (Some(p), Some(s)));
            let _ = tray.set_icon(make_icon(p, s, cfg.low_battery_percent));
            for it in device_items.drain(..) {
                let _ = menu.remove(&it);
            }
            let lines: Vec<String> = if !snap.icue.is_empty() {
                vec![format!("Paused: iCUE is running ({})", snap.icue.join(", "))]
            } else if snap.devices.is_empty() {
                vec!["No Corsair devices".into()]
            } else {
                snap.devices.iter().map(state::DeviceState::line).collect()
            };
            status.set_text(lines.first().cloned().unwrap_or_default());
            for (i, l) in lines.iter().enumerate().skip(1) {
                let it = MenuItem::new(l, false, None);
                let _ = menu.insert(&it, i);
                device_items.push(it);
            }
            for msg in notifier.check(&snap, cfg.low_battery_percent) {
                tracing::info!("low battery: {msg}");
                win::toast("Low battery", &msg);
            }
        }
        // The settings window (or an editor) saved the file. A file that can't
        // be read keeps the current settings.
        if CONFIG_CHANGED.swap(false, Ordering::SeqCst) {
            match config::load_from(&config::config_path()) {
                Ok(new) if new != cfg => {
                    tracing::info!("settings changed");
                    cfg = new;
                    let _ = cmd_tx.send(worker::Cmd::Config(cfg.clone()));
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("settings file not applied: {e}"),
            }
        }
        // Menu clicks.
        let events: Vec<MenuEvent> = std::mem::take(&mut *MENU_EVENTS.lock().unwrap());
        for e in events {
            if e.id == quit.id() {
                return false;
            } else if e.id == refresh.id() {
                cfg = config::load();
                let _ = cmd_tx.send(worker::Cmd::Config(cfg.clone()));
                let _ = cmd_tx.send(worker::Cmd::Rediscover);
            } else if e.id == autostart.id() {
                // The settings window can change this too, so go by the real
                // state rather than the tick.
                let want = !config::autostart::enabled();
                let done = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| config::autostart::set(&exe, want));
                if let Err(err) = done {
                    tracing::warn!("autostart: {err}");
                }
                autostart.set_checked(config::autostart::enabled());
            } else if e.id == settings.id() {
                open_settings();
            } else if e.id == open_cfg.id() {
                open_with("System32\\notepad.exe", &config::config_path());
            } else if e.id == open_log.id() {
                open_with("explorer.exe", &config::log_dir());
            }
        }
        true
    });

    tracing::info!("quitting");
    let _ = cmd_tx.send(worker::Cmd::Quit);
    let _ = worker.join();
    drop(tray);
}

#[cfg(windows)]
static CONFIG_CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
static MENU_EVENTS: std::sync::Mutex<Vec<tray_icon::menu::MenuEvent>> = std::sync::Mutex::new(Vec::new());

/// The settings window is its own program next to this one; if it is already
/// open it comes to the front.
#[cfg(windows)]
fn open_settings() {
    let exe = std::env::current_exe().map(|p| p.with_file_name("corsair-settings.exe"));
    if let Err(err) = exe.and_then(|p| win::start_program(&p, None)) {
        tracing::warn!("cannot open the settings window: {err}");
    }
}

#[cfg(windows)]
fn open_with(program: &str, file: &std::path::Path) {
    if let Err(err) = win::start_program(&win::windows_dir().join(program), Some(file)) {
        tracing::warn!("cannot start {program}: {err}");
    }
}

/// Log to `%LOCALAPPDATA%\corsair-tray\corsair-tray.log`, keeping one old
/// file once it passes 1 MB.
fn init_logging() {
    let dir = config::log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("corsair-tray.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&path, dir.join("corsair-tray.old.log"));
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    let _ = tracing_subscriber::fmt()
        .with_writer(std::sync::Mutex::new(file))
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .try_init();
}
