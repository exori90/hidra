//! corsair-lab: the first writes to a Bragi mouse, run under supervision.
//!
//!   corsair-lab buttons [SECONDS]     software mode, every button except the
//!                                     protected ones reported as events; prints
//!                                     each press so we can map bits to buttons
//!   corsair-lab heartbeat [SECONDS]   software mode with NO heartbeat; reads
//!                                     the mode every 5 s to see whether the
//!                                     device falls back to hardware mode
//!   corsair-lab silent [SECONDS]      software mode, then no traffic at all,
//!                                     then one mode read
//!   corsair-lab persist [SECONDS]     disables the side buttons, then switches
//!                                     back to hardware mode and listens: do the
//!                                     buttons still report as events?
//!   corsair-lab profiles              reads the onboard profiles and prints
//!                                     them; writes no resource. If the mouse
//!                                     refuses in hardware mode, retries in
//!                                     software mode
//!   corsair-lab props                 reads the lighting and DPI properties in
//!                                     both modes
//!   corsair-lab handles               which handles and resources can be
//!                                     opened, in both modes; opens and closes
//!                                     only
//!
//! Every run that writes ends with an all-enabled key map and hardware mode,
//! also on Ctrl+C and panic. Refuses to run while iCUE or corsair-tray runs.

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hidra_corsair::safety::{self, SoftwareModeGuard};
use hidra_core::share;
use hidra_corsair::{command_channel, icue, onboard};
use corsair_devices::{lookup, model, Protocol};
use hidra_hid::{enumerate, Handle, HidApi};
use corsair_proto::bragi::{self, Event};

static STOP: AtomicBool = AtomicBool::new(false);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("usage: corsair-lab buttons|heartbeat|silent|persist [SECONDS] | profiles | props | handles");
        return ExitCode::from(2);
    };
    let secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(60).clamp(5, 600);

    let blockers: Vec<String> = icue::running()
        .into_iter()
        .chain(other_instances("corsair-tray.exe"))
        .collect();
    if !blockers.is_empty() {
        eprintln!("refusing to run while these are running: {}", blockers.join(", "));
        return ExitCode::from(3);
    }

    std::panic::set_hook(Box::new(|info| {
        eprintln!("panic: {info}; restoring devices");
        safety::restore_all();
    }));
    install_ctrl_c();

    match run(cmd, Duration::from_secs(secs)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            safety::restore_all();
            ExitCode::FAILURE
        }
    }
}

fn run(cmd: &str, duration: Duration) -> Result<(), String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;
    let dev = enumerate(&api, corsair_proto::CORSAIR_VID)
        .into_iter()
        .find(|d| d.is_physical() && lookup(d.pid).is_some_and(|i| i.protocol == Protocol::Bragi) && model(d.pid).is_some())
        .ok_or("no Bragi device with a model file (data/models) found")?;
    let info = lookup(dev.pid).unwrap();
    let m = model(dev.pid).unwrap();
    println!("device: {} ({:04X}), {} buttons", m.name, dev.pid, m.buttons.len());

    let (channel, _) = command_channel(&api, &dev, info).ok_or("no command collection")?;
    let packet = channel.framing.packet_size();
    if cmd == "handles" {
        return try_handles(&share(channel), packet);
    }
    if cmd == "props" {
        return read_props(&share(channel), packet);
    }
    if cmd == "profiles" {
        return dump_profiles(&share(channel), packet);
    }
    let events = dev
        .collections
        .iter()
        .filter(|c| c.is_vendor())
        .filter_map(|c| Handle::open(&api, c).ok())
        .find(|h| h.collections().is_ok_and(|cs| cs.iter().all(|c| c.reports_of(hidra_core::descriptor::ReportKind::Output).next().is_none())))
        .ok_or("no event collection")?;
    let t = share(channel);

    let mode = |g: &SoftwareModeGuard| g.mode().ok().flatten().map_or("?".into(), |v| format!("{v} ({})", bragi::mode_name(v)));

    match cmd {
        "buttons" => {
            let g = SoftwareModeGuard::enter(Arc::clone(&t), bragi::TARGET_SELF, packet).map_err(|e| e.to_string())?;
            println!("software mode: {}", mode(&g));
            g.set_key_map(&vec![0u8; m.buttons.len()], m.protected).map_err(|e| e.to_string())?;
            println!("all buttons except {:?} now report as events. Press each one, slowly. {}s.", 
                m.protected.iter().map(|&p| m.buttons[p as usize]).collect::<Vec<_>>(), duration.as_secs());
            listen(&events, duration, Some(&g), m.buttons);
            g.release().map_err(|e| e.to_string())?;
        }
        "heartbeat" => {
            let g = SoftwareModeGuard::enter(Arc::clone(&t), bragi::TARGET_SELF, packet).map_err(|e| e.to_string())?;
            println!("software mode, no heartbeats; reading the mode every 5 s for {}s", duration.as_secs());
            let start = Instant::now();
            while start.elapsed() < duration && !STOP.load(Ordering::SeqCst) {
                println!("  t={:>3}s mode {}", start.elapsed().as_secs(), mode(&g));
                std::thread::sleep(Duration::from_secs(5));
            }
            g.release().map_err(|e| e.to_string())?;
        }
        "silent" => {
            // Like heartbeat, but with no traffic at all in between, in case
            // any request (not just 0x12) counts as keep-alive.
            let g = SoftwareModeGuard::enter(Arc::clone(&t), bragi::TARGET_SELF, packet).map_err(|e| e.to_string())?;
            println!("  t=  0s mode {}; now silent for {}s", mode(&g), duration.as_secs());
            let start = Instant::now();
            while start.elapsed() < duration && !STOP.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(200));
            }
            println!("  t={:>3}s mode {}", start.elapsed().as_secs(), mode(&g));
            g.release().map_err(|e| e.to_string())?;
        }
        "persist" => {
            let g = SoftwareModeGuard::enter(Arc::clone(&t), bragi::TARGET_SELF, packet).map_err(|e| e.to_string())?;
            let mut map = vec![1u8; m.buttons.len()];
            for (i, name) in m.buttons.iter().enumerate() {
                if name.starts_with("Side") {
                    map[i] = 0;
                }
            }
            g.set_key_map(&map, m.protected).map_err(|e| e.to_string())?;
            g.switch_to_hardware_mode().map_err(|e| e.to_string())?;
            println!("side buttons disabled, then hardware mode: {}", mode(&g));
            println!("press side buttons: do they type their normal keys, or show up below as events? {}s", duration.as_secs());
            listen(&events, duration, None, m.buttons);
            g.release().map_err(|e| e.to_string())?;
        }
        other => return Err(format!("unknown command {other}")),
    }
    println!("restored: key map all enabled, hardware mode");
    Ok(())
}

/// GET the properties that matter for lighting and DPI, in both modes.
fn read_props(t: &hidra_core::SharedTransport, packet: usize) -> Result<(), String> {
    let dump = |what: &str| {
        println!("{what}:");
        for p in [0x02u16, 0x03, 0x06, 0x07, 0x0D, 0x0E, 0x1E, 0x1F, 0x21, 0x22, 0x44, 0x4F, 0x5F] {
            let req = bragi::get_request(bragi::TARGET_SELF, bragi::Property(p));
            let reply = t.lock().unwrap().request(&req, &|r| r.get(1) == Some(&bragi::CMD_GET));
            match reply {
                Ok(Some(r)) => println!("  {p:#04x}  {:02x?}", &r[..r.len().min(9)]),
                other => println!("  {p:#04x}  {other:?}"),
            }
        }
    };
    dump("mode as found");
    let g = SoftwareModeGuard::enter(Arc::clone(t), bragi::TARGET_SELF, packet).map_err(|e| e.to_string())?;
    dump("software mode");
    g.release().map_err(|e| e.to_string())
}

/// Open and close each resource on each handle and print the raw replies.
fn try_handles(t: &hidra_core::SharedTransport, packet: usize) -> Result<(), String> {
    let send = |p: &[u8]| -> String {
        let cmd = p[1];
        match t.lock().unwrap().request(p, &|r| r.get(1) == Some(&cmd)) {
            Ok(Some(r)) => r.iter().take(12).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
            Ok(None) => "no reply".into(),
            Err(e) => e.to_string(),
        }
    };
    let sweep = || {
        for h in 0..=2u8 {
            println!("  handle {h}: close first -> {}", send(&bragi::close_handle_request(bragi::TARGET_SELF, h)));
            let key_map = bragi::open_handle_request(bragi::TARGET_SELF, h, bragi::Resource::KeyEnableMap);
            let profiles = [0x000F, 0x0007, 0x6D60, 0x6D70]
                .into_iter()
                .filter_map(bragi::ProfileResource::new)
                .map(|r| bragi::open_profile_request(bragi::TARGET_SELF, h, r));
            for open in std::iter::once(key_map).chain(profiles) {
                println!("    open {:02x}{:02x} -> {}", open[4], open[3], send(&open));
                println!("      probe -> {}", send(&bragi::probe_handle_request(bragi::TARGET_SELF, h)));
                println!("      close -> {}", send(&bragi::close_handle_request(bragi::TARGET_SELF, h)));
            }
        }
    };
    println!("hardware mode");
    sweep();
    let g = SoftwareModeGuard::enter(Arc::clone(t), bragi::TARGET_SELF, packet).map_err(|e| e.to_string())?;
    println!("software mode");
    sweep();
    g.release().map_err(|e| e.to_string())
}

/// Writes no resource. Stays in hardware mode unless every read is refused
/// there.
fn dump_profiles(t: &hidra_core::SharedTransport, packet: usize) -> Result<(), String> {
    let mut dump = onboard::dump(t, bragi::TARGET_SELF);
    if dump.is_empty() {
        println!("hardware mode: nothing opened; retrying in software mode");
        let g = SoftwareModeGuard::enter(Arc::clone(t), bragi::TARGET_SELF, packet).map_err(|e| e.to_string())?;
        dump = onboard::dump(t, bragi::TARGET_SELF);
        g.release().map_err(|e| e.to_string())?;
    }
    for (id, data) in &dump {
        match data {
            Ok(d) => {
                println!("{id:04X} ({} bytes)", d.len());
                for row in d.chunks(16) {
                    let hex: Vec<String> = row.iter().map(|b| format!("{b:02x}")).collect();
                    let text: String = row.iter().map(|&b| if b.is_ascii_graphic() || b == b' ' { b as char } else { '.' }).collect();
                    println!("  {:<47}  {text}", hex.join(" "));
                }
            }
            Err(e) => println!("{id:04X} failed: {e}"),
        }
    }
    if dump.is_empty() {
        return Err("no profile resource could be read".into());
    }
    Ok(())
}

/// Print button events until `duration` passes. Sends a heartbeat every 10 s
/// when given a guard.
fn listen(events: &Handle, duration: Duration, guard: Option<&SoftwareModeGuard>, names: &[&str]) {
    let start = Instant::now();
    let mut last_hb = Instant::now();
    let mut prev = 0u32;
    while start.elapsed() < duration && !STOP.load(Ordering::SeqCst) {
        if let Some(g) = guard {
            if last_hb.elapsed() >= Duration::from_secs(10) {
                if let Err(e) = g.heartbeat() {
                    println!("  heartbeat failed: {e}");
                }
                last_hb = Instant::now();
            }
        }
        let data = match events.read_timeout(65, 200) {
            Ok(d) => d,
            Err(e) => {
                println!("  read error: {e}");
                break;
            }
        };
        if data.is_empty() {
            continue;
        }
        let t = start.elapsed().as_secs_f32();
        match bragi::parse_event(&data) {
            Some(Event::Buttons(bits)) => {
                let changed = bits ^ prev;
                for b in 0..32 {
                    if changed & (1 << b) != 0 {
                        let name = names.get(b).copied().unwrap_or("?");
                        let what = if bits & (1 << b) != 0 { "down" } else { "up" };
                        println!("  {t:6.1}s bit {b:2} {what:4} ({name})");
                    }
                }
                prev = bits;
            }
            other => {
                let end = data.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1).max(4);
                println!("  {t:6.1}s {other:?} raw {:02x?}", &data[..end.min(data.len())]);
            }
        }
    }
}

fn other_instances(exe: &str) -> Vec<String> {
    // Reuse the process scan: corsair-* names are excluded there, so check
    // explicitly here.
    #[cfg(windows)]
    {
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("IMAGENAME eq {exe}"), "/NH"])
            .output();
        if let Ok(o) = out {
            if String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains(&exe.to_ascii_lowercase()) {
                return vec![exe.to_string()];
            }
        }
    }
    let _ = exe;
    Vec::new()
}

#[cfg(windows)]
fn install_ctrl_c() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
    unsafe extern "system" fn handler(_ctrl: u32) -> windows_sys::core::BOOL {
        STOP.store(true, Ordering::SeqCst);
        // Give the main loop a moment to restore on its own, then do it here.
        std::thread::sleep(Duration::from_millis(500));
        safety::restore_all();
        1
    }
    // SAFETY: registering a static handler function.
    unsafe { SetConsoleCtrlHandler(Some(handler), 1) };
}

#[cfg(not(windows))]
fn install_ctrl_c() {}
