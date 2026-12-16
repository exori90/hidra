//! Hidra: batteries in the notification area, and mouse buttons, lighting and
//! DPI done in software.
//!
//! Batteries are only read. A mouse is taken over only when the settings ask
//! for something; it is given back on Quit, on logoff/shutdown, on panic, and
//! at the next start after a crash.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod brands;
mod dpi;
mod macros;
mod icon;
#[cfg(windows)]
mod input;
mod state;
mod worker;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
fn main() {
    eprintln!("hidra currently runs on Windows only.");
}

#[cfg(windows)]
use hidra_config as config;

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
    // Started by ourselves after a crash.
    let after_crash = std::env::args().any(|a| a == AFTER_CRASH);
    init_logging();
    if !win::single_instance(after_crash) {
        tracing::info!("already running");
        if !background {
            open_settings();
        }
        return;
    }
    config::set_app_id();
    tracing::info!("Hidra {} starting, uiAccess: {}", env!("CARGO_PKG_VERSION"), win::has_ui_access());
    config::crash::install("hidra.exe", env!("CARGO_PKG_VERSION"), recover(after_crash));
    config::migrate();
    let mut cfg = config::load();
    if after_crash {
        win::toast("Hidra had a problem and restarted", "The settings window can show you a report.");
    }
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
    let tx = std::sync::Mutex::new(cmd_tx.clone());
    let notify: hidra_hid::Notify = std::sync::Arc::new(move |change| {
        let _ = tx.lock().unwrap().send(match change {
            hidra_hid::Change::Devices => worker::Cmd::Rediscover,
            hidra_hid::Change::Woke => worker::Cmd::Check,
        });
    });
    let worker = std::thread::spawn(move || {
        worker::run(cmd_rx, snap_tx, move || win::post_wake(ui_thread), worker_cfg, inject, notify)
    });
    win::register_hotplug(cmd_tx.clone());
    win::track_foreground(cmd_tx.clone());
    win::watch_dir(config::config_dir(), move || {
        CONFIG_CHANGED.store(true, Ordering::SeqCst);
        win::post_wake(ui_thread);
    });

    let updates_dir = config::updates::dir();
    let _ = std::fs::create_dir_all(&updates_dir);
    win::watch_dir(updates_dir.clone(), move || {
        UPDATE_LOOK.store(true, Ordering::SeqCst);
        win::post_wake(ui_thread);
    });
    UPDATES_WANTED.store(cfg.check_updates, Ordering::SeqCst);
    std::thread::spawn(|| {
        // Not in the rush of a login.
        std::thread::sleep(std::time::Duration::from_secs(120));
        loop {
            if UPDATES_WANTED.load(Ordering::SeqCst) {
                run_settings(Some("--check-update"));
            }
            std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
        }
    });

    let menu = Menu::new();
    let update = MenuItem::new("Install update", true, None);
    let mut update_shown = None;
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
        let px = if p.is_some() { icon::battery_rgba(p, s, t) } else { hidra_core::icon::app_icon(icon::SIZE) };
        Icon::from_rgba(px, icon::SIZE, icon::SIZE).ok()
    };
    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu.clone()))
        .with_menu_on_left_click(false)
        .with_tooltip("Hidra: starting")
        .with_icon(make_icon(None, None, cfg.low_battery_percent).expect("icon"))
        .build()
    {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("cannot create tray icon: {e}");
            return;
        }
    };

    // The installer starts us in the background too, so a new user would see nothing.
    if !background || !cfg.welcomed {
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
            let lines = snap.lines();
            status.set_text(lines.first().cloned().unwrap_or_default());
            for (i, l) in lines.iter().enumerate().skip(1) {
                let it = MenuItem::new(l, false, None);
                let _ = menu.insert(&it, i + usize::from(update_shown.is_some()));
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
                    UPDATES_WANTED.store(cfg.check_updates, Ordering::SeqCst);
                    let _ = cmd_tx.send(worker::Cmd::Config(Box::new(cfg.clone())));
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("settings file not applied: {e}"),
            }
        }
        // A download came in, or was there already when we started.
        if UPDATE_LOOK.swap(false, Ordering::SeqCst) {
            let ready = config::updates::pending(&updates_dir).map(|(v, _)| v);
            if ready != update_shown {
                if update_shown.is_some() {
                    let _ = menu.remove(&update);
                }
                if let Some(v) = ready.map(config::updates::version_text) {
                    tracing::info!("version {v} is ready to install");
                    update.set_text(format!("Install update {v}"));
                    let _ = menu.prepend(&update);
                    win::toast(&format!("Hidra {v} is ready"), "Right-click the icon next to the clock and choose Install update.");
                }
                update_shown = ready;
            }
        }
        // Menu clicks.
        let events: Vec<MenuEvent> = std::mem::take(&mut *MENU_EVENTS.lock().unwrap());
        for e in events {
            if e.id == quit.id() {
                return false;
            } else if e.id == refresh.id() {
                cfg = config::load();
                let _ = cmd_tx.send(worker::Cmd::Config(Box::new(cfg.clone())));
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
            } else if e.id == update.id() {
                run_settings(Some("--install-update"));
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
    drop(tray);
    let _ = cmd_tx.send(worker::Cmd::Quit);
    let _ = worker.join();
    if !config::window::close() {
        tracing::warn!("the settings window did not close");
    }
}

#[cfg(windows)]
const AFTER_CRASH: &str = "--after-crash";

/// What to do when the app crashes: give the devices back and start again, but
/// not forever.
#[cfg(windows)]
fn recover(after_crash: bool) -> impl Fn() + Send + Sync {
    use std::time::{Duration, Instant};
    let started = Instant::now();
    move || {
        // On a thread, because the one that crashed may hold something this needs.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            brands::restore_all();
            let _ = tx.send(());
        });
        if rx.recv_timeout(Duration::from_secs(5)).is_err() {
            tracing::error!("could not give all devices back");
        }
        if after_crash && started.elapsed() < Duration::from_secs(600) {
            tracing::error!("crashed again; not restarting");
            return;
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string());
        if let Err(e) = exe.and_then(|exe| config::window::open(&exe.to_string_lossy(), &format!("--background {AFTER_CRASH}"))) {
            tracing::error!("not restarted: {e}");
        }
    }
}

#[cfg(windows)]
static CONFIG_CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True at the start, to find an update downloaded earlier.
#[cfg(windows)]
static UPDATE_LOOK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
#[cfg(windows)]
static UPDATES_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

#[cfg(windows)]
static MENU_EVENTS: std::sync::Mutex<Vec<tray_icon::menu::MenuEvent>> = std::sync::Mutex::new(Vec::new());

/// The settings window is its own program next to this one; if it is already
/// open it comes to the front.
#[cfg(windows)]
fn open_settings() {
    run_settings(None);
}

/// The settings program also does the jobs that don't need our rights.
#[cfg(windows)]
fn run_settings(arg: Option<&str>) {
    let exe = std::env::current_exe().map(|p| p.with_file_name("hidra-settings.exe"));
    if let Err(err) = exe.and_then(|p| win::start_program(&p, arg.map(std::path::Path::new))) {
        tracing::warn!("cannot start the settings program: {err}");
    }
}

#[cfg(windows)]
fn open_with(program: &str, file: &std::path::Path) {
    if let Err(err) = win::start_program(&win::windows_dir().join(program), Some(file)) {
        tracing::warn!("cannot start {program}: {err}");
    }
}

/// Log to `%LOCALAPPDATA%\Hidra\hidra.log`, keeping one old
/// file once it passes 1 MB.
fn init_logging() {
    let dir = config::log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("hidra.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&path, dir.join("hidra.old.log"));
    }
    let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) else { return };
    let _ = tracing_subscriber::fmt()
        .with_writer(std::sync::Mutex::new(file))
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .try_init();
}
