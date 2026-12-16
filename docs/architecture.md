# Architecture

A small user-mode replacement for the parts of Corsair iCUE we use: mouse
button binds, battery for wireless mice and headsets, and keyboard functions
as needed, for Corsair's whole peripheral range. Rust, Windows first, portable
design.

## Hard constraints

- **User mode only.** No kernel driver, no Windows service, no CPU/temperature
  monitoring, no performance-counter or WMI sensor queries. (iCUE's
  CorsairCpuIdService crashed the machine twice inside `pcw.sys`.)
- **One small tray app**, started from `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- **No GPL code.** Protocol facts only, with sources in [sources.md](sources.md).
- **Device safety.** Read-only GETs until a feature needs a write. Never send
  firmware, reset, bootloader, pairing or encryption-key commands. Every switch
  to software mode is undone on exit and, as far as possible, on crash. No
  writes while iCUE is running.
- **No model checks in code.** Model-specific facts live in data
  (`data/devices.csv`, later `data/models/*.toml`) and protocol modules, not in
  `if pid == …` branches.

## Workspace layout

```
crates/
  corsair-proto/     pure: packet build/parse per family, HID report-descriptor
                     parser, framing. No I/O. Unit tests use captured bytes.
  corsair-devices/   the device table (generated from data/devices.csv at build
                     time into a static slice) + per-model overlays.
  corsair-hid/       transport: hidapi discovery, hot-plug, open vendor
                     collections, framing, one reader thread per handle,
                     request/reply matching, event stream.
  corsair-core/      family drivers behind one trait, device model (receivers
                     expose paired devices), safety guards, iCUE detection.
                     Depends on a Transport trait, not on hidapi.
  corsair-probe/     read-only CLI (milestone 1).
  corsair-tray/      the tray app (milestone 2 onward).
tools/gen_device_table.py
data/devices.csv     generated; data/models/*.toml hand-written overlays
captures/            pcapng files + notes that back "observed" facts
```

### What changed from the suggested design, and why

1. **A separate `corsair-core` crate for the family drivers.** The suggestion
   put the trait somewhere between `corsair-proto` and the app. Drivers are
   stateful (software-mode guards, open handles, receivers with children), so
   they don't belong in the pure crate, and putting them in `corsair-hid` would
   tie them to hidapi. With a `Transport` trait in between, every driver can be
   tested against a scripted fake transport that replays captured exchanges,
   without hardware, on any OS.
2. **Per-model overlays in `data/models/`.** The generated table covers
   identification (PID → family, packet size, framing). Things like the
   Scimitar's 17 buttons and their names, DPI range, or which property a given
   keyboard uses for software mode (2 vs 6) need a hand-maintained place too.
   One TOML file per model (or model group), keyed by PID, merged at build time.
   This keeps "model details in data" true beyond identification.
3. **No async runtime.** A handful of devices, one blocking reader thread per
   open handle and channels to one app thread is simpler and smaller than
   tokio. Revisit only if it gets in the way.
4. **Hot-plug through OS notifications**, not polling: hidapi has no hot-plug
   on Windows, so `corsair-hid` uses `CM_Register_Notification` for the HID
   interface class on Windows (udev monitor on Linux, IOKit on macOS behind the
   same trait), then re-enumerates.

## Layers

```
 tray UI (tray-icon + egui window)        corsair-tray
   │ commands / state snapshots
 app core: profiles, binds, battery policy, foreground-window tracker
   │
 Device model + drivers (trait per family)  corsair-core
   │ Transport trait
 HID transport: discovery, hot-plug, framing, reader threads   corsair-hid
   │
 hidapi (windows-native backend) / hidraw / IOKit
```

### `corsair-proto`

- `bragi`, `nxp`, `headset_legacy`: request builders and reply parsers as plain
  functions over byte slices. Property and command numbers are enums with the
  source noted in doc comments.
- `report_descriptor`: parses a HID report descriptor into collections with
  usage page/usage, report IDs, and input/output/feature report sizes. This is
  what decides **framing** and **packet size**. On Windows hidapi rebuilds the
  descriptor from preparsed data (`hid_get_report_descriptor`), which keeps
  usage pages, report IDs and sizes, which is all we need.
- No allocation-heavy types, no I/O, `#![forbid(unsafe_code)]`.

### `corsair-devices`

- `lookup(vid, pid) -> Option<&'static DeviceInfo>` over the generated table.
- `DeviceInfo { pid, name, category, protocol, packet_size, framing, wireless,
  interface, usage_page, in_scope }`, plus the overlay (`buttons`, `dpi_range`,
  `software_mode_value`, …).
- Unknown Corsair PID → `None`, and discovery falls back to probing.

### `corsair-hid`

- Enumerate VID `0x1B1C` (and later SCUF's VID only to recognise and skip).
  Skip devices whose bus type isn't USB or Bluetooth: iCUE's virtual input
  driver enumerates as a Corsair PID (`0x1BF0`) with bus type "unknown".
- Group the per-collection device paths by physical device (container ID /
  serial + interface number).
- Open only vendor collections (usage page ≥ `0xFF00` with an output report).
  Keyboard and mouse collections are owned by Windows.
- Per open handle: a reader thread that splits incoming reports into replies
  (matched by command echo to the single in-flight request) and unsolicited
  events (button bitfields, notifications, headset volume reports `0x0E`).
  Before each request, drain stale input. Timeouts and retries live here.
- Output: `Transport` objects for drivers and an event channel.

### `corsair-core`

```rust
trait Driver {
    fn identity(&self) -> &DeviceIdentity;          // pid, name, firmware
    fn battery(&mut self) -> Result<Option<Battery>>; // level %, charging state
    fn children(&mut self) -> Result<Vec<ChildRef>>;  // receivers: paired devices
    fn set_key_map(&mut self, map: &KeyMap) -> Result<()>;   // mice
    fn set_dpi(&mut self, stages: &DpiStages) -> Result<()>;
    fn events(&self) -> Receiver<DeviceEvent>;
}
```

- Methods a family can't do return `Unsupported`; capabilities are also
  learned at runtime (GET reply status `0x05` turns a capability off).
- One implementation per family: `BragiDriver` (covers unnumbered and
  `report-02/01` framing, direct and via receiver), `NxpDriver`,
  `HeadsetLegacyDriver`. Families out of scope get no driver.
- A receiver's paired devices are devices of their own (same handle, target
  `0x09 + n`), so the UI and battery code don't care how a device is
  connected.
- `SoftwareModeGuard`: the only way to enter software mode. It records the
  device in a process-wide registry and restores hardware mode on `Drop`.
  The registry is also flushed from the panic hook, the console control
  handler, and `WM_QUERYENDSESSION`/`WM_ENDSESSION`. A hard kill can't run any
  of these; if the device's heartbeat timeout (see
  [open questions](plan.md#open-questions)) returns it to hardware mode by
  itself, that covers the rest. On start-up the app also reads the mode
  (GET `0x03`) and restores hardware mode if a previous run left it in software
  mode.
- `icue::running()`: process snapshot (`CreateToolhelp32Snapshot`, not WMI)
  looking for iCUE's UI and service executables. Any write path refuses to run
  while it returns true.

### `corsair-tray` (milestone 2+)

- Tray icon via `tray-icon` on a plain Win32 message loop (M2). A worker
  thread owns all HID handles and posts snapshots back with
  `PostThreadMessageW`. The settings window is a separate program
  (`corsair-settings`, below), so the idle app stays small and eframe's event
  loop never meets this one.
- Battery: poll each battery device every 60 s (30 s when below 20 %) plus
  react to notifications. Tooltip shows all devices; the icon shows the lowest.
  Low-battery toast once per discharge cycle at a configurable threshold.
- Binds: per-app profiles chosen by the foreground process, tracked with
  `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` (an event, not polling). Actions
  are injected with `SendInput`. Software-injected input carries the
  `LLMHF_INJECTED`/`LLKHF_INJECTED` flag that some games ignore; hardware binds
  would avoid that (see open questions).
- Config: TOML in `%APPDATA%\<app>\config.toml`; logs with `tracing` to
  `%LOCALAPPDATA%\<app>\logs`, rotated.
- Single instance via a named mutex. *Start with Windows* is a setting the app
  checks when the login task starts it (`--login`).
- **Runs as administrator.** Windows (UIPI) silently drops injected input while
  a program that runs as administrator is in front, unless the sender does too.
  A scheduled task with highest privileges starts the app at login without a
  question. What follows from that:
  - It is installed in Program Files. An exe that other programs could replace
    must not be started as administrator.
  - Everything it starts (bound programs, the settings window, Notepad) gets
    Explorer's token, so it runs with the user's normal rights
    (`win::start_program`). There is no fallback to administrator rights.
  - The config file is writable by the user's programs, so nothing in it may
    lead to an action with administrator rights other than sending input.
  - Considered instead: `uiAccess` in the manifest, which needs no
    administrator rights. Windows only honours it for a signed exe, so every PC
    would have to trust a certificate we make ourselves. Worth another look if
    the app ever gets a real code-signing certificate.

- Lighting and DPI steps (M3): live values sent through the same
  `SoftwareModeGuard`, which puts the old DPI back and closes the lighting
  handle on restore. Effects are pure functions of time in
  `corsair-core::lighting`; animated ones run at 20 frames per second on their
  own thread. The DPI step in use is kept in `dpi-stage.txt` next to the log.
- `corsair-tray --quit` asks the running instance to quit the normal way. Use it
  before replacing the exe; killing the process leaves the mouse in software
  mode.

### `corsair-config` and `corsair-settings` (milestone 3)

- `corsair-config` is the settings file: types, load, a save that goes through
  a temporary file, and a separate backup to `config.toml.bak`.
- `corsair-settings` is the window (`eframe` with the `glow` renderer). It only
  edits the file and never opens a device. The tray app gets a Windows
  folder-change notification (no polling) and applies the new settings.
- The window saves by itself 0.3 s after the last change and backs the file up
  once, before its first save. A file that can't be read is never overwritten
  unless the user asks for new settings. When the window gets the focus it
  loads the file again if it was edited elsewhere.
- `Binder::update` in the tray applies settings without leaving software mode,
  so the lights don't blink while someone edits. A device is only let go and
  taken over again when that can't work, such as for the effect `mouse`.
- The layout of the button tiles comes from `button_groups` in `data/models/`.
- The program list shows programs with an open window (`EnumWindows`), read once
  when the dialog opens. Programs are stored by file name.
- A save from the window drops comments the user wrote in the file.

## Portability

Everything below `corsair-tray` is OS-neutral except three small traits:
hot-plug notification, foreground-app tracking and input injection. Linux
needs a udev rule for hidraw access to Corsair's vendor interfaces; we'll
write that doc when a Linux user exists.

## What we deliberately don't do

- No firmware updates, pairing, or receiver re-pairing.
- No cooling, PSU, memory, display or SCUF support.
- No background service, no driver, no sensor polling.
