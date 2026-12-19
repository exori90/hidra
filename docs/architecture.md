# Architecture

A small user-mode app for peripherals of several brands: mouse button binds,
lighting, DPI steps and batteries. It began as a replacement for Corsair iCUE;
each brand is now a module of its own. Rust, Windows first, portable design.

## Hard constraints

- **User mode only.** No kernel driver, no Windows service, no CPU/temperature
  monitoring, no performance-counter or WMI sensor queries. (iCUE's
  CorsairCpuIdService crashed the machine twice inside `pcw.sys`.)
- **One small tray app**, started from `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- **No GPL code.** Protocol facts only, with sources in [sources.md](sources.md).
- **Device safety.** Read-only GETs until a feature needs a write. Never send
  firmware, reset, bootloader, pairing or encryption-key commands. Every switch
  to software mode is undone on exit and, as far as possible, on crash. No
  writes to Corsair devices while iCUE is running.
- **No model checks in code.** Model-specific facts live in data
  (`data/devices.csv`, later `data/models/*.toml`) and protocol modules, not in
  `if pid == …` branches.

## Workspace layout

```
crates/
  hidra/             the tray app. `brands.rs` lists the brands; nothing else in
                     the app knows one.
  hidra-settings/    the settings window, a program of its own.
  hidra-config/      the settings file, start with Windows, downloaded updates.
  hidra-update/      finds, downloads and checks new versions.
  hidra-core/        what brands share: device model and traits, binds, lighting
                     effects, HID descriptor parser and framing. No I/O.
  hidra-hid/         transport over hidapi, and the `Brand` trait.
  hidra-corsair/     the Corsair module: drivers, discovery, software-mode guard,
                     iCUE detection.
  hidra-steelseries/ the SteelSeries module ([protocol](protocol/steelseries.md)).
  hidra-logitech/    the Logitech module ([protocol](protocol/logitech.md)). Devices
                     describe themselves, so it has no table of models.
  hidra-razer/       the Razer module ([protocol](protocol/razer.md)). Devices can't say
                     what they have, so that is in data/razer.csv.
  hidra-hyperx/      the HyperX module ([protocol](protocol/hyperx.md)).
  hidra-wooting/     the Wooting module ([protocol](protocol/wooting.md)).
  hidra-asus/        the ASUS module ([protocol](protocol/asus.md)).
  hidra-glorious/    the Glorious module ([protocol](protocol/glorious.md)).
  corsair-proto/     pure: packet build/parse per Corsair family. Unit tests use
                     captured bytes.
  corsair-devices/   the Corsair device table, generated from data/devices.csv at
                     build time, and the per-model files.
  corsair-probe/     read-only CLI. corsair-lab/ holds experiments.
tools/gen_device_table.py, gen_razer_table.py
data/devices.csv, razer.csv, razer-keys.tsv     generated; data/models/*.toml hand-written overlays
captures/            pcapng files + notes that back "observed" facts
```

### Crashes

Both programs write a report to `%LOCALAPPDATA%\Hidra\crashes` (`hidra-config/src/crash.rs`)
for panics and for crashes outside of Rust. The tray app then gives the devices back and starts
again, once; if that one crashes within ten minutes it stays off. Nothing is sent. The report has
addresses like `hidra.exe+0x1234`; `tools/Publish.ps1` keeps the `.pdb` files of each version in
`target\dist\symbols-<version>` to look them up in.

### Adding a brand

A brand implements `hidra_hid::Brand`: its name, which programs it can't share
its devices with, discovery, and giving everything back. Discovery returns
`Device`s. Each has a driver that reads the battery and, for a mouse the app can
take over, a `Mouse`. The app asks what a device can do and never which brand or
model it is. A brand that is paused because of its own software doesn't stop the
others.

### What changed from the suggested design, and why

1. **A separate `hidra-core` crate for the family drivers.** The suggestion
   put the trait somewhere between `corsair-proto` and the app. Drivers are
   stateful (software-mode guards, open handles, receivers with children), so
   they don't belong in the pure crate, and putting them in `hidra-hid` would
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
   on Windows, so `hidra-hid` uses `CM_Register_Notification` for the HID
   interface class on Windows (udev monitor on Linux, IOKit on macOS behind the
   same trait), then re-enumerates.

## Layers

```
 tray UI (tray-icon + egui window)        hidra
   │ commands / state snapshots
 app core: profiles, binds, battery policy, foreground-window tracker
   │
 Device model + drivers (trait per family)  hidra-core
   │ Transport trait
 HID transport: discovery, hot-plug, framing, reader threads   hidra-hid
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

### `hidra-hid`

- Enumerate one vendor ID per brand.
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

### `hidra-corsair`

- One driver per family: `BragiDriver` (covers unnumbered and `report-02/01`
  framing, direct and via receiver), `NxpDriver`, `HeadsetLegacyDriver`. Families
  out of scope get no driver.
- `BragiMouse` implements `Mouse` with the software-mode guard below.
- Macros live in `[macros]` in the config and binds name them (`macro:Name`). Each
  plays on its own thread (`macros.rs`). They stop, with all keys up, when the
  profile or a bind changes and when the device is given back. A macro with a step
  that can't be read does nothing at all, and neither does its button.
- Keyboards are a `Mouse` too: the same traits, with a `[keyboard]` table in the model
  file. Their G-keys are the buttons. Keys the app has to perform itself (brightness,
  Windows lock, media on the Fn row, wheel) come after those as fixed actions. Only
  G-keys and locked Windows keys are ever switched off in the key map.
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

### `hidra` (milestone 2+)

- Tray icon via `tray-icon` on a plain Win32 message loop (M2). A worker
  thread owns all HID handles and posts snapshots back with
  `PostThreadMessageW`. The settings window is a separate program
  (`hidra-settings`, below), so the idle app stays small and eframe's event
  loop never meets this one.
- Battery: poll each battery device every 60 s (30 s when below 20 %) plus
  react to notifications. Tooltip shows all devices; the icon shows the lowest.
  Low-battery toast once per discharge cycle at a configurable threshold.
- Binds: per-app profiles chosen by the foreground process, tracked with
  `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` (an event, not polling). Actions
  are injected with `SendInput`. Software-injected input carries the
  `LLMHF_INJECTED`/`LLKHF_INJECTED` flag that some games ignore; hardware binds
  would avoid that (see open questions).
- **Profiles** can also have their own DPI steps, lighting and equalizer.
  `Config::with_profile` puts those over the settings for all programs, and the worker
  gives the result to the devices. What someone switches to by hand holds until a program
  with another profile comes to the front (`Choice` in `worker.rs`). The equalizer of a
  profile is sent but never stored in the headset, and goes back afterwards unless it was
  changed on the headset meanwhile.
- **Hotkeys** come from the crate `global-hotkey` (`RegisterHotKey`, X11, Carbon). The worker
  does the switching, since it can change several devices.
- **Battery history** (`hidra-config/src/battery.rs`): the tray writes each level and how
  long it lasted to `%LOCALAPPDATA%\Hidra\battery-history.toml`, for 31 days. The time left
  comes from how long earlier levels lasted, and only counts time the device was on. A
  headset with four levels needs to go down two of them first. From then on
  `History::estimate` also says where it is between two of them, which shows with a `~`.
  It stays within the step the device reports. Each step goes by its own time, the average
  of the last four times it was seen from start to end, as the upper ones can be much shorter;
  one not timed yet goes by the average of all. A level that goes up for a few minutes after
  a rest and comes back is the same battery. Only for steps of 10 % or more.
- **Shared profiles** (`hidra-settings/src/share.rs`): one profile and its macros as TOML, in
  a `.hidra` file. The window shows all that a file does before adding it, leaves out what
  opens programs unless asked, and drops what it doesn't know. `hidra_profile` is the
  version of the format; a higher one is refused.
- **Home page** (`hidra-settings/src/home.rs`): a card for each device the tray sees, with
  what it does in the profile in use. The tray writes that profile's name to the status
  file when it changes. Icons come from the Phosphor font (`egui-phosphor`, MIT or
  Apache 2.0), which is a fallback of the normal font so any text can hold one.
- **Quick panel** (`hidra-settings/src/panel.rs`): a left click on the tray icon starts
  the settings program with `--panel x y`, a small window without a frame next to the
  icon that closes when it loses focus. It reads the same files as the window, and asks
  the tray app to switch by writing `request.toml` next to the settings, which the tray
  app watches already, reads and removes.
- **Widget** (`hidra-config/src/widget.rs`, `hidra-settings/src/widget.rs`): a window on top
  of the others, of the settings program started with `--widget`. The worker writes the
  batteries, profile, equalizer, DPI and the times of the last changes to the status file.
  The tray app and the widget both ask `WidgetConfig::shows` with that file: the tray app
  starts it when the answer turns to yes, and it closes by itself within a second of a no,
  so nothing runs while it doesn't show. Its place is in `widget-place.toml` next to the
  log, as the corner nearest to a corner of the screen, so it grows away from the edge.
  It never takes the keyboard (`WS_EX_NOACTIVATE`, and on X11 the window type, user time
  and input hint), and follows the pointer by itself, as Windows moves such a window only
  once it is let go and some window managers not at all. On Wayland it runs through
  XWayland, because Wayland lets no window choose its place or stay on top. The panel and
  the widget coming to the front change no profile. `widget::contents` draws it, for the
  window and for the example on the Widget page, with a halo around the text that grows as
  the background fades.
- **Battery notices** (`state.rs`): a warning at the first level and one at the second,
  each once per discharge, and "full" once per charge. A device with coarse levels gets
  the second warning only if it can tell the two levels apart. With an estimate it warns at
  its own last step and at both chosen levels, since the estimate may be too high.
- **Music and screen lighting** (`ambient.rs`): while a device shows one of these effects,
  a thread listens to what Windows plays (WASAPI loopback through `cpal`) or shrinks the
  main screen to 32 by 8 pixels ten times a second (GDI). Every lighting thread reads the
  same values, so the devices go together. Loudness is measured against the loudest of
  the last seconds, so quiet music lights up too. Not on Linux and macOS yet.
- **Macro recorder** (`macros.rs`): keys, and clicks in a place on the page, with the
  pauses between them.
- **Popup** (`popup.rs`): a layered window that takes neither focus nor clicks. Programs in
  exclusive full screen cover it. On Linux and macOS it is a notice of the system.
- Config: TOML in `%APPDATA%\<app>\config.toml`; logs with `tracing` to
  `%LOCALAPPDATA%\<app>\logs`, rotated.
- Single instance via a named mutex. *Start with Windows* is the user's Run value.
- **Keys for programs that run as administrator.** Windows (UIPI) silently drops
  injected input while such a program is in front, unless the sender has
  `uiAccess`. Our manifest asks for it in release builds (`HIDRA_UIACCESS`,
  `crates/hidra/build.rs`); Windows grants it to a signed exe in Program
  Files. What follows from that:
  - Windows refuses to start such an exe unsigned, from elsewhere, or with plain
    `CreateProcess`; it has to go through the shell (`ShellExecute`).
  - What the app starts (bound programs, the settings window, Notepad) becomes a
    child of Explorer and gets its normal rights (`win::start_program`).
  - Such programs can't be opened to read their name, so the name then comes
    from the process list.
  - Version 0.1 ran as administrator through a scheduled task instead. That
    worked, but gave the app far more rights than it needs.
- **Installer:** `installer/hidra.iss` (Inno Setup), built and signed by
  `tools/Publish.ps1`. It asks the running app to quit and waits, so the mouse is
  never left in software mode.

- **Updates:** the tray starts `hidra-settings --check-update` two minutes after
  it starts and every 6 hours. That program has normal rights, asks GitHub for the
  latest release and downloads a newer installer to
  `%LOCALAPPDATA%\Hidra\updates`. The tray sees the file and offers it.
  `--install-update` checks it again and starts it. A download counts only if
  Windows trusts the signature, we are the signer, and the signed file is this
  app's installer in a newer version (`hidra-update/src/signature.rs`).
- **Which mouse or keyboard:** the tray writes the models it sees to
  `%LOCALAPPDATA%\Hidra\devices.toml`, and the settings window shows those. Pages a
  mouse has nothing for are hidden.
- **Settings a device keeps by itself** (sidetone, polling rate): its driver gives a
  list of them (`hidra-core/src/settings.rs`). The tray reads how they are set, if the
  device tells, and sends each one the user set once, and only if it differs, so what is
  changed on the device stays. It keeps what it knows in
  `%LOCALAPPDATA%\Hidra\device-settings.toml`, and the settings window builds its Sensor
  and Headset pages from that. The microphone volume is Windows' own (`hidra/src/mic.rs`).

- Lighting and DPI steps (M3): live values sent through the same
  `SoftwareModeGuard`, which puts the old DPI back and closes the lighting
  handle on restore. Effects are pure functions of time in
  `hidra-core::lighting`; animated ones run at 20 frames per second on their
  own thread. The DPI step in use is kept in `dpi-stage.txt` next to the log.
- `hidra --quit` asks the running instance to quit the normal way. Use it
  before replacing the exe; killing the process leaves the mouse in software
  mode.

### `hidra-config` and `hidra-settings` (milestone 3)

- `hidra-config` is the settings file: types, load, a save that goes through
  a temporary file, and a separate backup to `config.toml.bak`.
- There is one settings window: a mutex says the program is there even while its
  window is still opening, so a second start shows the first window, and Quit in
  the tray can close it (`hidra-config::window`). `tools/Test-Window.ps1` tests
  this with the real program on an invisible desktop.
- `hidra-settings` is the window (`eframe` with the `glow` renderer). It only
  edits the file and never opens a device. The tray app gets a Windows
  folder-change notification (no polling) and applies the new settings.
- The window saves by itself 0.3 s after the last change and backs the file up
  once, before its first save. A file that can't be read is never overwritten
  unless the user asks for new settings. When the window gets the focus it
  loads the file again if it was edited elsewhere.
- `Binder::update` in the tray applies settings without leaving software mode,
  so the lights don't blink while someone edits. A device is only let go and
  taken over again when that can't work, such as for the effect `own`.
- The layout of the button tiles comes from `button_groups` in `data/models/`.
- The program list shows programs with an open window (`EnumWindows`), read once
  when the dialog opens. Programs are stored by file name.
- A save from the window drops comments the user wrote in the file.

## Linux

The same programs, with the parts that ask the system swapped: `win.rs`/`linux.rs`,
`tray_native.rs`/`tray_linux.rs` and `input.rs`/`input_linux.rs` in `crates/hidra`,
`platform.rs` in the settings window, and `linux/` in `hidra-config`. For users:
[linux.md](linux.md).

- **HID:** hidraw gives one node per interface, not per collection. `hidra-hid` passes on
  only the reports of the collection that was asked for and pads writes, so the brand
  modules see what they see on Windows. Devices that the kernel lists behind a Logitech
  receiver are left out, as we reach them through the receiver.
- **Hot-plug** is inotify on `/dev`.
- **Keys** come from a virtual keyboard and mouse (uinput). Codes there are places on a
  keyboard, so texts and shortcuts are looked up in the layout of X11 or XWayland.
- **Program in front:** `_NET_ACTIVE_WINDOW` of X11 or XWayland.
- **Tray icon** is a StatusNotifierItem, notices go to `org.freedesktop.Notifications`.
- **One instance:** a locked file in `$XDG_RUNTIME_DIR` with our process in it. SIGTERM
  asks to quit; SIGUSR1 brings the settings window to the front.
- **Access:** udev rules with `uaccess`, never root. The settings window says which devices
  are out of reach.
- **Updates:** the app only says that there is one. The package manager installs it.
- **Tests:** `tools/simulate_mouse.py` makes a mouse with uhid and tries the whole way from
  its button to a key, and back to how it was. It runs on GitHub (`check.yml`), as no real
  Linux computer has been used yet.

## macOS

As on Linux, with `macos.rs` and `input_macos.rs` in `crates/hidra` and `macos/` in
`hidra-config`; what both share is in `unix.rs` and `unix/`. The tray is the one of Windows
(`tray_native.rs`). For users: [macos.md](macos.md).

- **HID:** IOKit through hidapi, opened shared, so the normal keys stay with the system. All
  collections of an interface are one device, so reports are sorted as on Linux.
- **Hot-plug:** IOKit's matching notifications for `IOHIDDevice`.
- **Main loop:** that of `NSApplication`, which the worker wakes with an event of our own.
- **Keys** are `CGEvent`s, looked up in the current layout; texts bring their own characters.
  Needs the permission for Accessibility.
- **Program in front:** `NSWorkspace`. Notices: `UNUserNotificationCenter`, only in the app.
- **App Nap** is off, as it would slow down macros and lights.
- **The app:** `tools/package-macos.sh` builds it for Apple and Intel Macs, with an ad-hoc
  signature. It isn't notarized, so users have to allow it once, and macOS may forget the
  permissions after an update.
- **Tests:** GitHub runs the unit tests on a Mac, installs the app, starts and quits it
  (`tools/try_macos.sh`). A simulated device needs an entitlement from Apple, so none has
  been tried.

## What we deliberately don't do

- No firmware updates, pairing, or receiver re-pairing.
- No cooling, PSU, memory, display or SCUF support.
- No background service, no driver, no sensor polling.
