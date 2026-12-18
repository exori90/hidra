//! Hidra: batteries in the notification area, and mouse buttons, lighting and
//! DPI done in software.
//!
//! Batteries are only read. A mouse is taken over only when the settings ask
//! for something; it is given back on Quit, on logoff/shutdown, on panic, and
//! at the next start after a crash.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ambient;
mod brands;
mod dpi;
mod history;
mod hotkeys;
mod icon;
#[cfg_attr(target_os = "linux", path = "input_linux.rs")]
#[cfg_attr(target_os = "macos", path = "input_macos.rs")]
mod input;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod macros;
#[cfg(windows)]
mod mic;
#[cfg(windows)]
mod popup;
mod state;
mod tray;
#[cfg(unix)]
mod unix;
mod widget;
#[cfg(windows)]
mod win;
mod worker;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use hidra_config as config;
use config::request::Request;
use hidra_core::binds::{Action, Pick, Switch};
#[cfg(target_os = "linux")]
use linux as sys;
#[cfg(target_os = "macos")]
use macos as sys;
use tray::{Click, Tray, View};
#[cfg(windows)]
use win as sys;

/// The file name of this program, for crash reports.
const PROGRAM: &str = if cfg!(windows) { "hidra.exe" } else { "hidra" };
const SETTINGS: &str = if cfg!(windows) { "hidra-settings.exe" } else { "hidra-settings" };
const AFTER_CRASH: &str = "--after-crash";

static CONFIG_CHANGED: AtomicBool = AtomicBool::new(false);
/// True at the start, to find an update downloaded earlier.
static UPDATE_LOOK: AtomicBool = AtomicBool::new(true);
static UPDATES_WANTED: AtomicBool = AtomicBool::new(true);
static CLICKS: Mutex<Vec<Click>> = Mutex::new(Vec::new());

fn main() {
    if std::env::args().any(|a| a == "--quit") {
        std::process::exit(i32::from(!sys::quit_running_instance()));
    }
    let (waker, main_loop) = sys::main_loop();
    // The system starts us this way at login. Started by hand, from a menu, the app
    // also opens the settings, so that something is seen to happen.
    let background = std::env::args().any(|a| a == "--background");
    // Started by ourselves after a crash.
    let after_crash = std::env::args().any(|a| a == AFTER_CRASH);
    init_logging();
    if !sys::single_instance(after_crash) {
        tracing::info!("already running");
        if !background {
            open_settings();
        }
        return;
    }
    #[cfg(windows)]
    config::set_app_id();
    tracing::info!("Hidra {} starting, {}", env!("CARGO_PKG_VERSION"), sys::about());
    config::crash::install(PROGRAM, env!("CARGO_PKG_VERSION"), recover(after_crash));
    config::migrate();
    let mut cfg = config::load();
    if after_crash {
        sys::toast("Hidra had a problem and restarted", "The settings window can show you a report.");
    }
    #[cfg(windows)]
    win::watch_session_end();
    #[cfg(unix)]
    input::init();

    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (snap_tx, snap_rx) = mpsc::channel();
    let _ = dpi::LISTENER.set(cmd_tx.clone());
    let worker_cfg = cfg.clone();
    let switches = Mutex::new(cmd_tx.clone());
    let inject: worker::Injector = Arc::new(move |action, down| match action {
        // Changes other devices too, so the worker does it.
        Action::Switch(s) if down => drop(switches.lock().unwrap().send(worker::Cmd::Switch(s.clone()))),
        _ => input::perform(action, down),
    });
    let tx = Mutex::new(cmd_tx.clone());
    let notify: hidra_hid::Notify = Arc::new(move |change| {
        let _ = tx.lock().unwrap().send(match change {
            hidra_hid::Change::Devices => worker::Cmd::Rediscover,
            hidra_hid::Change::Woke => worker::Cmd::Check,
        });
    });
    let w = waker.clone();
    let worker = std::thread::spawn(move || worker::run(cmd_rx, snap_tx, move || w.wake(), worker_cfg, inject, notify));
    sys::register_hotplug(cmd_tx.clone());
    sys::track_foreground(cmd_tx.clone());
    let w = waker.clone();
    sys::watch_dir(config::config_dir(), move || {
        CONFIG_CHANGED.store(true, Ordering::SeqCst);
        w.wake();
    });

    let updates_dir = config::updates::dir();
    let _ = std::fs::create_dir_all(&updates_dir);
    let w = waker.clone();
    sys::watch_dir(updates_dir.clone(), move || {
        UPDATE_LOOK.store(true, Ordering::SeqCst);
        w.wake();
    });
    UPDATES_WANTED.store(cfg.check_updates, Ordering::SeqCst);
    std::thread::spawn(|| {
        // Not in the rush of a login.
        std::thread::sleep(Duration::from_secs(120));
        loop {
            if UPDATES_WANTED.load(Ordering::SeqCst) {
                run_settings(&["--check-update"]);
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });

    let mut view = View {
        icon: tray::picture(None, cfg.low_battery_percent),
        tooltip: "Hidra: starting".into(),
        update: None,
        lines: vec!["Starting...".into()],
        autostart: config::autostart::enabled(),
    };
    let clicked = Mutex::new(waker.clone());
    let icon = Tray::new(view.clone(), move |c| {
        CLICKS.lock().unwrap().push(c);
        clicked.lock().unwrap().wake();
    });
    let mut icon = match icon {
        Ok(i) => i,
        Err(e) => {
            tracing::error!("cannot create tray icon: {e}");
            return;
        }
    };

    let switches = Mutex::new(cmd_tx.clone());
    let mut hotkeys = hotkeys::Hotkeys::new(move |s| drop(switches.lock().unwrap().send(worker::Cmd::Switch(s))));
    set_hotkeys(&mut hotkeys, &cfg);

    // The installer starts us in the background too, so a new user would see nothing.
    if !background || !cfg.welcomed {
        open_settings();
    }

    let mut ready = None;
    let mut widget = widget::Widget::default();
    // The status file is from the last time until the first news.
    let mut heard = false;
    let mut notifier = state::BatteryNotifier::default();
    // For what came in before the loop starts.
    waker.wake();

    main_loop.run(|| {
        let mut look_again = false;
        while let Ok(news) = snap_rx.try_recv() {
            heard = true;
            look_again |= matches!(news, worker::News::Status);
            let snap = match news {
                worker::News::Snapshot(s) => s,
                worker::News::Status => continue,
                worker::News::Changed(what, to) => {
                    sys::popup(what, &to);
                    continue;
                }
            };
            view.tooltip = snap.tooltip();
            view.icon = tray::picture(snap.lowest(), cfg.low_battery_percent);
            view.lines = snap.menu();
            for (title, msg) in notifier.check(&snap, state::Alerts::of(&cfg)) {
                tracing::info!("{title}: {msg}");
                sys::toast(title, &msg);
            }
        }
        // The settings window (or an editor) saved the file. A file that can't
        // be read keeps the current settings.
        if CONFIG_CHANGED.swap(false, Ordering::SeqCst) {
            // Or the quick panel asked for something.
            if let Some(r) = config::request::take(&config::request::path()) {
                tracing::info!("from the panel: {r:?}");
                let _ = cmd_tx.send(match r {
                    Request::Profile { index } => worker::Cmd::Switch(Switch::Profile(Pick::At(index))),
                    Request::Equalizer { name } => worker::Cmd::Switch(Switch::Equalizer(Pick::Name(name))),
                    Request::Dpi { step } => worker::Cmd::Dpi(step),
                    Request::Place => worker::Cmd::Place,
                });
            }
            match config::load_from(&config::config_path()) {
                Ok(new) if new != cfg => {
                    tracing::info!("settings changed");
                    cfg = new;
                    look_again = true;
                    UPDATES_WANTED.store(cfg.check_updates, Ordering::SeqCst);
                    set_hotkeys(&mut hotkeys, &cfg);
                    let _ = cmd_tx.send(worker::Cmd::Config(Box::new(cfg.clone())));
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("settings file not applied: {e}"),
            }
        }
        if heard && widget.wanted(&cfg.widget) {
            run_settings(&["--widget"]);
        }
        if look_again && cfg.widget.on {
            // The last one may have been about to close just now.
            let w = waker.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                w.wake();
            });
        }
        // A download came in, or was there already when we started.
        if UPDATE_LOOK.swap(false, Ordering::SeqCst) {
            let found = config::updates::pending(&updates_dir).map(|(v, _)| v);
            if found != ready {
                let version = found.map(config::updates::version_text);
                // On Linux it is the page of the new version that opens.
                let what = if cfg!(windows) { "Install update" } else { "Get update" };
                view.update = version.as_ref().map(|v| format!("{what} {v}"));
                if let Some(v) = version {
                    tracing::info!("version {v} is ready to install");
                    let place = if cfg!(windows) { "icon next to the clock" } else { "Hidra icon" };
                    sys::toast(&format!("Hidra {v} is ready"), &format!("Right-click the {place} and choose {what}."));
                }
                ready = found;
            }
        }
        for c in std::mem::take(&mut *CLICKS.lock().unwrap()) {
            match c {
                Click::Quit => return false,
                Click::Refresh => {
                    cfg = config::load();
                    set_hotkeys(&mut hotkeys, &cfg);
                    let _ = cmd_tx.send(worker::Cmd::Config(Box::new(cfg.clone())));
                    let _ = cmd_tx.send(worker::Cmd::Rediscover);
                }
                Click::Autostart => {
                    // The settings window can change this too, so go by the real
                    // state rather than the tick.
                    let want = !config::autostart::enabled();
                    let done = config::own_exe().map_err(|e| e.to_string()).and_then(|exe| config::autostart::set(&exe, want));
                    if let Err(err) = done {
                        tracing::warn!("autostart: {err}");
                    }
                }
                Click::Update => run_settings(&["--install-update"]),
                Click::Settings => open_settings(),
                Click::Panel(x, y) => {
                    sys::pass_the_front();
                    run_settings(&["--panel", &x.to_string(), &y.to_string()]);
                }
                Click::OpenConfig => log_failure("the settings file", sys::open_config(&config::config_path())),
                Click::OpenLog => log_failure("the log folder", sys::open_folder(&config::log_dir())),
            }
        }
        view.autostart = config::autostart::enabled();
        icon.show(view.clone());
        true
    });

    tracing::info!("quitting");
    drop(icon);
    let _ = cmd_tx.send(worker::Cmd::Quit);
    let _ = worker.join();
    if !config::window::close_widget() {
        tracing::warn!("the widget did not close");
    }
    if !config::window::close() {
        tracing::warn!("the settings window did not close");
    }
}

fn set_hotkeys(hotkeys: &mut hotkeys::Hotkeys, cfg: &config::Config) {
    let failed = hotkeys.set(&cfg.hotkeys);
    if !failed.is_empty() {
        sys::toast("A hotkey doesn't work", &format!("{}: perhaps another program uses it. Choose another one in the settings.", failed.join(", ")));
    }
}

/// What to do when the app crashes: give the devices back and start again, but
/// not forever.
fn recover(after_crash: bool) -> impl Fn() + Send + Sync {
    let started = Instant::now();
    move || {
        // On a thread, because the one that crashed may hold something this needs.
        let (tx, rx) = mpsc::channel();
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
        let exe = config::own_exe().map_err(|e| e.to_string());
        if let Err(e) = exe.and_then(|exe| config::window::open(&exe.to_string_lossy(), &format!("--background {AFTER_CRASH}"))) {
            tracing::error!("not restarted: {e}");
        }
    }
}

/// The settings window is its own program next to this one; if it is already
/// open it comes to the front.
fn open_settings() {
    run_settings(&[]);
}

/// The settings program also does the jobs that don't need our rights.
fn run_settings(args: &[&str]) {
    let exe = config::own_exe().map(|p| p.with_file_name(SETTINGS));
    log_failure("the settings program", exe.and_then(|p: std::path::PathBuf| sys::start_program(Path::new(&p), args)));
}

fn log_failure(what: &str, done: std::io::Result<()>) {
    if let Err(e) = done {
        tracing::warn!("cannot open {what}: {e}");
    }
}

/// Log to `%LOCALAPPDATA%\Hidra\hidra.log`, or `~/.local/state/hidra/hidra.log` on
/// Linux, keeping one old file once it passes 1 MB.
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
