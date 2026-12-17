//! Read-only probe for Corsair peripherals (milestone 1, docs/plan.md).
//!
//! Lists every Corsair device, its HID collections (usage page, report IDs and
//! sizes), the device-table match, and reads identity, mode and battery with
//! GET requests. It cannot send anything else: corsair-proto has no builders
//! for SET, write, firmware, reset or bootloader commands.

use std::process::ExitCode;
use std::time::Duration;

use corsair_devices::{lookup, DeviceInfo, Protocol};
use hidra_hid::{enumerate, Channel, CollectionInfo, Exchange, Handle, HidApi, PhysicalDevice};
use corsair_proto::bragi::{self, Property};
use hidra_core::descriptor::{Collection, ReportKind};
use hidra_core::framing::{self, Framing};
use corsair_proto::{headset_legacy, nxp};

use hidra_corsair::icue;

struct Opts {
    raw: bool,
    list_only: bool,
    allow_icue: bool,
}

const USAGE: &str = "\
corsair-probe: read-only listing of Corsair devices

USAGE: corsair-probe [--raw] [--list-only] [--allow-icue]

  --raw         print every request and reply in hex
  --list-only   list devices and HID collections, send nothing
  --allow-icue  run even if iCUE is running (reads only; replies may be
                confused by iCUE's own traffic)
";

fn main() -> ExitCode {
    let mut opts = Opts { raw: false, list_only: false, allow_icue: false };
    for a in std::env::args().skip(1) {
        match a.as_str() {
            "--raw" => opts.raw = true,
            "--list-only" => opts.list_only = true,
            "--allow-icue" => opts.allow_icue = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument {other}\n\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }

    // Safety first: no hardware access at all while iCUE is running.
    let found = icue::running();
    if !found.is_empty() {
        println!("iCUE is running: {}", found.join(", "));
        if !opts.allow_icue {
            println!("Quit iCUE (tray icon -> Quit) and end the processes above, then run again.");
            println!("Use --allow-icue to read anyway.");
            return ExitCode::from(3);
        }
        println!("--allow-icue given: continuing with reads only.\n");
    } else {
        println!("iCUE: not running\n");
    }

    let api = match HidApi::new() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("cannot initialise HID: {e}");
            return ExitCode::FAILURE;
        }
    };
    let devices = enumerate(&api, corsair_proto::CORSAIR_VID);
    if devices.is_empty() {
        println!("No Corsair HID devices found.");
    }
    for dev in &devices {
        probe_device(&api, dev, &opts);
    }
    ExitCode::SUCCESS
}

fn probe_device(api: &HidApi, dev: &PhysicalDevice, opts: &Opts) {
    let info = lookup(dev.pid);
    println!("== {:04X}:{:04X} {} (release {:04X}, serial {})",
        dev.vid, dev.pid, dev.product, dev.release, if dev.serial.is_empty() { "-" } else { &dev.serial });
    match info {
        Some(i) => println!(
            "   table: {} | {} | {:?} | packet {} | framing {} | MI {} | {}{}",
            i.name,
            i.category,
            i.protocol,
            i.packet_size.map_or("?".into(), |p| p.to_string()),
            if i.framing.is_empty() { "?" } else { i.framing },
            i.interface.map_or("?".into(), |x| x.to_string()),
            if i.wireless { "wireless" } else { "wired" },
            if i.notes.is_empty() { String::new() } else { format!(" | notes: {}", i.notes) },
        ),
        None => println!("   table: unknown product ID, will probe"),
    }
    if !dev.is_physical() {
        println!("   bus {:?}: not a real USB/Bluetooth device (iCUE's virtual input driver reports", dev.bus);
        println!("   Corsair IDs like this); skipped\n");
        return;
    }

    // List collections; open vendor ones to read their descriptors.
    let mut candidates: Vec<(&CollectionInfo, Handle, Framing)> = Vec::new();
    for c in &dev.collections {
        println!("   MI_{:02} usage page {:04X} usage {:04X}{}", c.interface.max(0), c.usage_page, c.usage,
            if c.is_vendor() { " (vendor)" } else { "" });
        if !c.is_vendor() {
            continue; // keyboard/mouse/consumer collections belong to the OS
        }
        let handle = match Handle::open(api, c) {
            Ok(h) => h,
            Err(e) => {
                println!("      cannot open: {e}");
                continue;
            }
        };
        match handle.collections() {
            Ok(colls) => {
                for col in &colls {
                    print_reports(col);
                }
                let f = colls.iter().find(|col| col.is_vendor()).and_then(framing::derive);
                match f {
                    Some(f) => {
                        println!("      framing: {} | packet {} bytes{}", f.table_name(), f.packet_size(),
                            table_check(info, c, &f));
                        candidates.push((c, handle, f));
                    }
                    None => println!("      no output report: event-only collection"),
                }
            }
            Err(e) => println!("      descriptor: {e}"),
        }
    }

    if opts.list_only {
        println!();
        return;
    }

    let protocol = info.map(|i| i.protocol);
    match protocol {
        Some(Protocol::Legacy) | Some(Protocol::None) | Some(Protocol::SabreUltralight) => {
            println!("   not probed: {:?} devices are recognised but left alone\n", protocol.unwrap());
            return;
        }
        _ => {}
    }

    // Choose the command collection: the table's interface if it has one.
    let pick = candidates
        .iter()
        .position(|(c, _, _)| info.and_then(|i| i.interface).is_some_and(|i| c.interface == i32::from(i)))
        .or(if candidates.is_empty() { None } else { Some(0) });
    let Some(idx) = pick else {
        println!("   no vendor collection with an output report: nothing to probe\n");
        return;
    };
    let (col, handle, f) = candidates.swap_remove(idx);
    println!("   probing MI_{:02} usage page {:04X}", col.interface.max(0), col.usage_page);
    let mut ch = Channel { handle, framing: f, timeout: Duration::from_millis(500) };

    match protocol {
        Some(Protocol::Nxp) => probe_nxp(&ch, opts),
        Some(Protocol::HeadsetLegacy) => probe_headset_legacy(&mut ch, opts),
        Some(Protocol::Bragi) => {
            probe_bragi(&ch, info, opts);
        }
        _ => {
            // Unknown PID: Bragi first, NXP if Bragi gets no plausible answer.
            if !probe_bragi(&ch, info, opts) {
                println!("   no Bragi reply; trying NXP ident");
                probe_nxp(&ch, opts);
            }
        }
    }
    println!();
}

fn print_reports(col: &Collection) {
    let mut parts = Vec::new();
    for kind in [ReportKind::Input, ReportKind::Output, ReportKind::Feature] {
        for r in col.reports_of(kind) {
            let k = match kind {
                ReportKind::Input => "in",
                ReportKind::Output => "out",
                ReportKind::Feature => "feature",
            };
            parts.push(format!("{k} id {:02X} {} B", r.id, r.bytes()));
        }
    }
    println!("      reports: {}", if parts.is_empty() { "none".into() } else { parts.join(", ") });
}

fn table_check(info: Option<&DeviceInfo>, c: &CollectionInfo, f: &Framing) -> String {
    let Some(i) = info else { return String::new() };
    if i.interface.is_some_and(|x| i32::from(x) != c.interface) {
        return String::new(); // not the collection the table describes
    }
    let mut issues = Vec::new();
    if let Some(p) = i.packet_size {
        if usize::from(p) != f.packet_size() {
            issues.push(format!("table says packet {p}"));
        }
    }
    if !i.framing.is_empty() && i.framing != f.table_name() && i.framing != "report-id-cmd" {
        issues.push(format!("table says framing {}", i.framing));
    }
    if issues.is_empty() { " | matches table".into() } else { format!(" | MISMATCH: {}", issues.join(", ")) }
}

fn hex(bytes: &[u8]) -> String {
    // Trim trailing zero padding but keep at least 8 bytes for context.
    let end = bytes.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1).max(8.min(bytes.len()));
    let mut s: String = bytes[..end].iter().map(|b| format!("{b:02x} ")).collect();
    if end < bytes.len() {
        s.push_str(&format!("(+{} zero bytes)", bytes.len() - end));
    }
    s.trim_end().to_string()
}

fn print_raw(ex: &Exchange) {
    for d in &ex.drained {
        println!("        drained  {}", hex(d));
    }
    println!("        sent     {}", hex(&ex.sent));
    for r in &ex.received {
        println!("        received {}", hex(r));
    }
    if ex.received.is_empty() {
        println!("        (no reply within timeout)");
    }
}

/// GET one Bragi property. Returns the reply payload if the device answered.
fn bragi_get(ch: &Channel, target: u8, prop: Property, opts: &Opts) -> Option<Vec<u8>> {
    let req = bragi::get_request(target, prop);
    let ex = match ch.transact(&req, |p| p.get(1) == Some(&bragi::CMD_GET)) {
        Ok(ex) => ex,
        Err(e) => {
            println!("      GET {:#04x} {}: {e}", prop.0, prop.name());
            return None;
        }
    };
    if opts.raw {
        println!("      GET {:#04x} {} (target {target:#04x})", prop.0, prop.name());
        print_raw(&ex);
    }
    ex.reply
}

fn describe(prop: Property, r: &bragi::Reply) -> String {
    let v16 = r.u16().unwrap_or(0);
    match prop {
        Property::VID | Property::PID => format!("{v16:04X}"),
        Property::APP_FIRMWARE | Property::BOOTLOADER_FIRMWARE
        | Property::RADIO_APP_FIRMWARE | Property::RADIO_BOOTLOADER_FIRMWARE => bragi::firmware_string(r.value),
        Property::MODE => format!("{v16} ({})", bragi::mode_name(v16)),
        Property::BATTERY_LEVEL => match bragi::battery_percent(v16) {
            Some(p) => format!("{p}% (raw {v16})"),
            None => format!("out of range (raw {v16})"),
        },
        Property::BATTERY_STATUS => format!("{v16} ({})", bragi::charge_state(v16)),
        Property::POLL_RATE => format!("{v16} ({})", match v16 { 1 => "8 ms", 2 => "4 ms", 3 => "2 ms", 4 => "1 ms", _ => "?" }),
        Property::SUBDEVICE_BITFIELD => format!("{v16:#010b}"),
        _ => format!("{v16} (raw {})", hex(&r.value[..r.value.len().min(8)])),
    }
}

/// Probe a Bragi device. Returns false if the VID GET got no Corsair reply.
fn probe_bragi(ch: &Channel, info: Option<&DeviceInfo>, opts: &Opts) -> bool {
    let target = bragi::TARGET_SELF;
    let Some(vid) = bragi_get(ch, target, Property::VID, opts) else {
        println!("      Bragi GET VID: no reply");
        return false;
    };
    let r = bragi::parse_reply(&vid);
    if r.and_then(|r| r.u16()) != Some(corsair_proto::CORSAIR_VID) {
        println!("      Bragi GET VID: unexpected reply {}", hex(&vid));
        return false;
    }
    println!("      Bragi: reply byte0 = {:#04x}, status ok", r.unwrap().first);
    println!("      {:<26} {}", Property::VID.name(), describe(Property::VID, &r.unwrap()));

    let mut props = vec![
        Property::PID, Property::APP_FIRMWARE, Property::BOOTLOADER_FIRMWARE,
        Property::MODE, Property::POLL_RATE, Property::MAX_POLL_RATE, Property::LIFT_OFF, Property::ANGLE_SNAP, Property::BATTERY_LEVEL, Property::BATTERY_STATUS,
    ];
    let wireless = info.is_some_and(|i| i.wireless);
    let receiver = info.is_some_and(|i| i.category.contains("receiver"));
    if wireless {
        props.extend([Property::RADIO_APP_FIRMWARE, Property::RADIO_BOOTLOADER_FIRMWARE]);
    }
    if receiver {
        props.push(Property::SUBDEVICE_BITFIELD);
    }
    let mut subdevices = 0u16;
    for prop in props {
        let line = match bragi_get(ch, target, prop, opts).as_deref().and_then(bragi::parse_reply) {
            None => "no reply".to_string(),
            Some(r) => match r.status {
                bragi::Status::Ok => {
                    if prop == Property::SUBDEVICE_BITFIELD {
                        subdevices = r.u16().unwrap_or(0);
                    }
                    describe(prop, &r)
                }
                s => format!("{s:?}"),
            },
        };
        println!("      {:<26} {line}", prop.name());
    }

    // Paired devices behind a receiver: one target per set bit (bit n ->
    // target 0x08 + n). This mapping is unverified; --raw shows the bytes.
    for bit in 1..8u8 {
        if subdevices & (1 << bit) == 0 {
            continue;
        }
        let t = bragi::TARGET_SELF + bit;
        println!("      paired device at target {t:#04x}:");
        for prop in [Property::PID, Property::APP_FIRMWARE, Property::BATTERY_LEVEL, Property::BATTERY_STATUS] {
            let line = match bragi_get(ch, t, prop, opts).as_deref().and_then(bragi::parse_reply) {
                Some(r) if r.status == bragi::Status::Ok => describe(prop, &r),
                Some(r) => format!("{:?}", r.status),
                None => "no reply".into(),
            };
            println!("        {:<24} {line}", prop.name());
        }
    }
    true
}

fn probe_nxp(ch: &Channel, opts: &Opts) {
    for (field, name) in [(nxp::FIELD_IDENT, "ident"), (nxp::FIELD_BATTERY, "battery")] {
        let ex = match ch.transact(&nxp::get_request(field), |p| nxp::is_reply_to(p, field)) {
            Ok(ex) => ex,
            Err(e) => {
                println!("      NXP GET {name}: {e}");
                continue;
            }
        };
        if opts.raw {
            println!("      NXP GET {field:#04x} {name}");
            print_raw(&ex);
        }
        match (&ex.reply, field) {
            (None, _) => println!("      NXP {name}: no reply"),
            (Some(r), nxp::FIELD_BATTERY) => match nxp::parse_battery(r) {
                Some((pct, st)) => println!("      NXP battery: {pct}% {st}"),
                None => println!("      NXP battery: unexpected {}", hex(r)),
            },
            (Some(r), _) => println!("      NXP {name}: {}", hex(r)),
        }
    }
}

fn probe_headset_legacy(ch: &mut Channel, opts: &Opts) {
    // The request's first byte is its report ID, so it bypasses the framing:
    // build a channel framed on report 0xC9 of the same handle.
    let f = Framing::Numbered {
        out_id: headset_legacy::BATTERY_REQUEST[0],
        out_len: ch.framing.packet_size(),
        in_id: 0x64,
        in_len: ch.framing.packet_size(),
    };
    let saved = std::mem::replace(&mut ch.framing, f);
    let result = ch.transact(&headset_legacy::BATTERY_REQUEST[1..], |_| true);
    ch.framing = saved;
    match result {
        Ok(ex) => {
            if opts.raw {
                print_raw(&ex);
            }
            // The reply's first byte (0x64) is consumed as the report ID.
            let reply = ex.received.last().cloned().unwrap_or_default();
            match headset_legacy::parse_battery(&reply) {
                Some(b) => println!("      battery: {:?} {} mic {}", b.percent, b.state, if b.mic_up { "up" } else { "down" }),
                None => println!("      battery: no or unexpected reply {}", hex(&reply)),
            }
        }
        Err(e) => println!("      battery: {e}"),
    }
}
