# Plan

Status: **M2 done**, **M3 in progress** (software binds, lighting and DPI work on the Scimitar; a few buttons still to check).

Order of work, from the brief: probe → tray app with battery → mouse binds →
headsets → keyboards. Each milestone ends with docs updated and facts we
observed marked *observed* in `docs/protocol/`.

## M0 — Docs (done)

- [architecture.md](architecture.md), [protocol notes](protocol/),
  [device table](devices.md) + generator, [capture how-to](capture-howto.md),
  [sources](sources.md), this plan.

## M1 — Read-only probe CLI (done)

Goal: see the real devices before building on assumptions.

- Cargo workspace with `corsair-proto`, `corsair-devices`, `hidra-hid`,
  `corsair-probe` (no `hidra-core` yet beyond what the probe needs).
- `corsair-proto`: HID report-descriptor parser; Bragi GET builder and reply
  parser; NXP GET ident/battery; VOID battery parser. Unit tests from bytes in
  the docs, then from real captures.
- `corsair-devices`: `build.rs` turns `data/devices.csv` into a static table.
- `hidra-hid`: enumerate VID `0x1B1C`, group collections per physical device,
  read report descriptors, open vendor collections, one request at a time with
  drain + timeout.
- `corsair-probe` prints, per device: PID, product string, table match (or
  "unknown → probing"), every HID collection (usage page/usage, interface,
  report IDs, input/output/feature sizes, derived framing and packet size, and
  whether that agrees with the table), then over Bragi: VID `0x11`, PID `0x12`,
  firmware `0x13`/`0x14`, mode `0x03`, battery `0x0F`/`0x10` (and radio
  firmware for wireless). `--raw` dumps every request/reply in hex;
  `--list-only` sends nothing. (JSON output was dropped; redirect the text.)
- **Safety:** only GET (Bragi `0x02`, NXP `0x0E`) and the VOID battery request
  are ever sent; the code has no SET path at all in this milestone. Out-of-scope
  and legacy devices are listed but never opened for writing. Before touching
  hardware the probe checks for running iCUE processes and stops with a message
  unless `--allow-icue` is given (reads only, results may be confused by
  iCUE's own traffic).
- **Exit:** run on Gustav's PC with iCUE quit; confirm the Scimitar's packet
  size (expected 128), framing (expected unnumbered on MI_01), reply layout
  (byte 0 meaning) and that MI_02 is the event interface. Record the output in
  `docs/protocol/bragi.md` as *observed*.
- **Result:** all expectations confirmed: MI_01 is unnumbered 128/128,
  MI_02 is an input-only 64-byte event collection, reply byte 0 is `0x00`,
  battery GETs answer "not supported" on the wired mouse. See
  [bragi.md](protocol/bragi.md#observed-scimitar-rgb-elite-0x1be3-wired).
- **Surprise:** hidapi also lists a Corsair `1B1C:1BF0` with no serial and
  bus type "unknown". It is iCUE's *Corsair composite virtual input device*
  (`CORSAIRBUS\VIRTUALDEVICE`, a virtual bus **kernel driver** iCUE uses to
  inject input), not a real M75. The probe now skips non-USB/Bluetooth
  devices. Uninstalling iCUE should remove that driver; check afterwards.

## M2 — Tray app with battery (done)

- `hidra-core` with `BragiDriver` (unnumbered + `report-02/01`, direct and
  through receivers), `NxpDriver` and `HeadsetLegacyDriver`, battery only.
- `hidra`: tray icon + tooltip with every battery device, low-battery
  toast, autostart toggle (Run key), single instance, TOML config, log file.
- Battery: GETs only, every 60 s (30 s when low) plus notifications.
- **Testing gap:** the Scimitar is wired, so nothing on this PC has a battery.
  Drivers get tested against the fake transport with byte sequences from the
  docs; a real wireless device (mouse or headset) is needed to call it done.
  See open question 8.
- **Built:** `hidra-core` (Transport trait, battery drivers for Bragi direct
  and behind receivers, NXP, VOID; unit tests with a fake transport),
  `hidra-hid::discover`, and `hidra`: tray icon drawn from the lowest
  battery, tooltip and menu listing every device, low-battery toast once per
  discharge, *Start with Windows* (Run key), single instance, settings file,
  log file, hot-plug via `CM_Register_Notification`. Release exe is about
  0.9 MB and idles at about 12 MB working set.
- **iCUE rule:** while any iCUE process runs, the app closes its handles and
  shows "Paused: iCUE is running"; it checks again every poll.
- **Not yet:** the egui settings window (moves to M3, where binds need it);
  toasts use PowerShell's AppUserModelID until the app has a Start Menu
  shortcut of its own.

## M3 — Mouse binds (Scimitar first)

- Depends on open questions 1–3. Two possible paths:
  - **Hardware binds** (preferred, if iCUE can do it on Bragi): write the
    bind into the mouse's onboard profile, no app needed at runtime.
  - **Software binds** (known to work, `olh`): disable chosen buttons in the
    key enable map (resource `0x02`), listen on MI_02, perform the action with
    `SendInput`. Needs `SoftwareModeGuard` and heartbeats if software mode is
    required.
- Per-app profiles from the foreground window; actions: key/combo, media keys,
  launch program, DPI stage.
- **Macros** (2026-12-16, untested on a real device): keys, texts, clicks, media,
  programs and pauses in a row; once, while held, or until pressed again.
- Settings window (egui) to edit binds; button names from `data/models/`.
- First write to any device happens here, with iCUE quit, behind an explicit
  "I've quit iCUE" check.
- **Built so far:** typed write builders (mode, heartbeat, key enable map
  only), `SoftwareModeGuard` with a restore registry, `corsair-lab` for
  supervised experiments, `data/models/scimitar-rgb-elite-bragi.toml`
  (button order from `olh`, left click protected), bind parsing and profile
  selection in `hidra-core::binds`, and the bind engine in the tray:
  software mode only when a profile binds something, key map per foreground
  program, heartbeat every 10 s, SendInput actions, restore on quit / session
  end / panic / iCUE start / next start-up.
- **Tested on the Scimitar (2026-12-16):** software binds work. With side
  buttons 1-12 bound to a-l, pressing them in order typed `abcdefghijkl`, so
  the side button order is right too.
- **Lighting and DPI built (2026-12-16):** steady colour per light, breathing,
  colour cycle, rainbow, off; DPI steps on the DPI button and a hold-for-sniper
  action. Gustav confirmed the rainbow effect and
  the DPI button on the real mouse.
- **Program switching checked (2026-12-16):** the foreground hook reports real
  program changes and the right profile is picked (`foreground` test).
- **Programs run as administrator (2026-12-16):** Windows drops injected keys
  while such a program is in front, without an error. The first fix ran the
  app as administrator through a scheduled task. Version 0.2 uses `uiAccess`
  instead, which the code-signing certificate makes possible
  ([details](architecture.md#hidra-milestone-2)). Also fixed: keys carry
  scan codes, and a bind with a modifier no longer releases one the user holds.
  Gustav confirmed a side button, alone and with Ctrl held, in a game that runs
  as administrator.
- **Installer (2026-12-16):** signed setup with Start menu entry, start with
  Windows and uninstall. Installed on
  Gustav's PC: the tray has `uiAccess` without administrator rights, the settings
  window runs with normal rights, and the Run value and Start menu entry are there.
  Still to check: the start after a reboot.
- **Still to do:** confirm the LED order, confirm the order of the other buttons (DPI, profile switch,
  middle, right), check
  whether the key map survives hardware mode (`corsair-lab persist`, which
  could let us keep hardware lighting), check what software mode does to the
  LEDs, and test the settings window with the tray app running.
- **Settings window redesigned (2026-12-16):** button tiles with an editor,
  a program list, effect and colour choices, saving by itself, a shorter tray
  menu. Tested off-screen (`egui_kittest`).
- **Onboard binds are parked.** We can read the profile files, but the layout
  of a keystroke action is unknown and finding it needs binds saved by iCUE.
  Standing rule from Gustav (2026-12-16): never ask for iCUE to be opened or
  used again. Our app has to cover what they need, so software binds are the
  way forward.

## M4 — Headsets

Bragi headsets (`report-02/01`, Virtuoso, HS80, VOID v2) and VOID legacy:
battery, charging, mic-up state, sidetone. Needs hardware or a volunteer with
`--raw` probe output.

## M5 — Keyboards

Gustav's choice (2026-12-16): lighting and G-keys first, and leave the typing keys
alone, because a mistake there could stop someone from typing.

- **Done, untested:** effects, a colour per key, G-keys, and what
  the app has to do itself while it holds a keyboard: brightness, Windows lock, the
  media keys on the Fn row and the volume wheel. 31 models, by cable.
- **Left out:** lighting of wireless keyboards through their receiver, which seems to be
  stored in the keyboard ([notes](protocol/bragi.md)).
- **Later:** the K65 RGB Mini, K65 PRO Mini, K65 Plus, K70 PRO Mini and
  MAKR 75, whose key map has values nobody has explained; the Vanguard, Clipper and
  Galleon, whose events look different; remapping typing keys.

## M6 — Replace iCUE

Release build, autostart on, uninstall iCUE, keep a checklist of anything
iCUE did that we noticed missing.

## Open questions

1. **Onboard binds on Bragi mice.** Mostly answered from `omp` (2026-12-16):
   the Scimitar RGB Elite (`0x1BE3`) has three onboard profiles, each pointing
   to a bindings list ([layout](protocol/bragi.md#onboard-profiles)). We read
   our own mouse on 2026-12-16 (`corsair-lab profiles`): it stores action files
   and a bindings list, but only the two default ones. Next: save keystroke
   binds in iCUE, quit it, read again and compare. The USB capture is only
   needed to learn how iCUE *writes* them ([recipe](capture-howto.md#4-capture-recipe-onboard-profiles-on-the-scimitar)). **Dropped:** this
   needs iCUE, which we no longer use (see the rule under M3).
   If yes: hardware binds work without the app, at the login screen, and games
   see real key presses instead of injected ones.
2. **Does the key enable map need software mode, and does it survive a switch
   back to hardware mode** (and a replug)? Decides whether software binds can
   run without holding the mouse in software mode.
3. ~~**Heartbeat timeout.**~~ Answered 2026-12-14: the Scimitar stays in
   software mode without heartbeats (90 s observed). No free crash safety;
   we rely on `SoftwareModeGuard`, the panic/console/session-end handlers and a
   mode check at start-up. A hard kill or power loss while in software mode
   leaves the mouse there until our app starts again or it's replugged
   (replug behaviour still to check).
4. ~~**Bragi reply byte 0** on unnumbered devices~~: answered, it's `0x00`,
   and the Scimitar is 128-byte unnumbered (observed 2026-12-14). Still open
   for `report-02/01` devices behind receivers.
5. **Software-mode value 2 vs 6** on newer keyboards: which models? Goes into
   the per-model overlay.
6. **Headset receiver framing on Windows.** `hsc` writes VOID v2 / HS80 MAX /
   Virtuoso MAX receivers as report ID 0 followed by `0x02`; on the wire that's
   the same as report ID `0x02`. Confirm from those receivers' report
   descriptors (needs a probe run on one).
7. **Battery notifications:** which notification ID carries battery
   level/status changes on Bragi, so polling can stay slow.
8. **Test hardware for battery.** Nothing wireless is connected now. Options:
   borrow/buy one wireless Bragi device (any Slipstream mouse or headset), or
   ship M2 tested only against fixtures.
9. **NXP software mode:** field `0x04` (special functions, what `olh` uses) vs
   `0x05` (lighting): which one gates button events? Only matters for NXP mice.
10. **`0x1B1C` as a product ID** in `hsc`'s VOID list: real or a typo? Harmless
    for now; flagged in the table.
11. **Product name.** "Corsair" is a trademark; for a personal tool it doesn't
    matter, but if this is ever published the app should get its own name.

## More brands (from 2026-12-16)

The app is called Hidra from version 0.3 and has one module per brand. Same AppId
as before, so its installer updates version 0.2 and takes over the settings.

- **Done:** brand split; Arctis Pro Wireless battery, read from the real headset
  with SteelSeries GG running; sidetone and switch-off time (not tried yet);
  updates from GitHub releases.
- **Checked on the PC (0.3.0):** the update from 0.2, settings taken over, mouse and
  headset found.
- **To check on the PC:** sidetone, switch-off time, an update through the app, and the start after a reboot.
- **Public beta:** out since 0.8.0 (Gustav, 2026-12-16). Updates through the app work, and
  notices come from Hidra since 0.8.2, both seen on the PC. Still to check there: side
  buttons, lighting and a macro. What is and isn't supported: [supported devices](supported-devices.md).
- **Done, untested:** seven wired Bragi mice (Katar PRO and XT, M55, M55 RGB PRO,
  M75, Sabre RGB PRO and CS), from `olh`.
- **Done, untested:** the Arctis headsets except the 9 and the Nova 3, from `hsc`.
- **Done, untested:** Corsair's wireless Bragi mice, by cable and receiver, and the
  M65 RGB Ultra, from `olh`. Their tilt gestures are left out.
- **Done, untested:** ten older (NXP) mice, from the Scimitar RGB to the Nightsword.
- **Next,** by how many devices it adds for the work:
  1. ~~Corsair keyboards~~ done, untested; see M5.
  - ~~Mousepads, ST100 stand, seven older mice, battery of the SABRE V2 PRO~~ done,
    untested. The SABRE V3 PRO needs a login first and is left out.
- **Done, untested (0.5.0):** Logitech devices that speak HID++ 2.0: batteries,
  buttons, DPI, lighting, G-keys, sidetone ([notes](protocol/logitech.md)). Nobody has
  tried it on a real device.
- **Done, untested (0.6.0):** Razer mice, keyboards, mousepads and stands: batteries,
  DPI, lighting with a colour per key, and buttons of newer mice
  ([notes](protocol/razer.md)). Left out: macro keys on keyboards, which would cost
  the Fn keys; the oldest models; most headsets, which speak other protocols.
- **Done, untested:** SteelSeries mice: DPI, lighting and batteries
  ([notes](protocol/steelseries.md)). Left out: the Rival 5, which seems to store every
  change; lighting of the Rival 310, 500, 600, 650, 700, 710, the Senseis and the Rival 3
  Wireless, where the sources differ or are silent; buttons, which only the mouse itself
  can change.
- **Done, untested (0.8.0):** lighting of SteelSeries Apex keyboards, with a colour per
  key or per zone, and of QcK Prism mousepads, from `orgb`
  ([notes](protocol/steelseries.md)). Left out: the first Apex, the 350, the M750 and the
  Apex Pro Gen 3, where it isn't clear what is stored or which commands they take; key
  presses, actuation and the small screens.
- **Done, untested:** HyperX headsets (battery, sidetone, switch-off), and the lights of
  their keyboards, mice and mousepads, from `hsc` and `orgb`
  ([notes](protocol/hyperx.md)).
- **Done, untested:** the lights of Wooting keyboards, from `wsdk`
  ([notes](protocol/wooting.md)). Left out: how far a key is pressed.
- **Done, untested:** ASUS ROG and TUF: lights of keyboards, mice, mousepads and headset
  stands, and the battery of wireless mice, from `orgb` and `ghlp`
  ([notes](protocol/asus.md)).
- **Done, untested:** the battery of Glorious wireless mice
  ([notes](protocol/glorious.md)). Their lights are left out, as every change is stored in
  the mouse.
- **Release readiness (0.6.0):** a welcome page for new users, crash reports that stay on
  the computer with a restart after a crash, and a README with pictures.
- **Linux (2026-12-16), untested on a real computer:** everything the Windows version does,
  as a .deb and a .tar.gz ([for users](linux.md), [how](architecture.md#linux)).
- **macOS (2026-12-17), experimental, no device tried:** the same as an app in a .dmg
  ([for users](macos.md), [how](architecture.md#macos)). Not signed by Apple: their
  membership costs money each year, so that waits until people use it.
- **Device settings (0.12.0):** what a device keeps by itself is one list that its driver
  gives (`hidra_core::settings`), and the window shows it. New: equalizer presets,
  microphone light, base station screen and microphone volume for the Arctis Pro Wireless;
  polling rate, lift-off distance and angle snapping for Corsair mice with a cable. Reading
  them is checked on both real devices, changing them through the app is not yet.
- **Profiles for everything and quick switching (0.13.0):** a program can have its own DPI,
  lighting and equalizer; buttons and hotkeys switch the profile or the equalizer, with a
  popup. Not yet seen on a real device.
- **Battery history and sharing profiles (0.14.0):** a Battery page with a graph and the time
  left, and profiles as `.hidra` files. The estimate hasn't been compared with a real
  battery yet.
- **A richer look (0.15.0):** a Home page with a card for each device, icons, and settings
  grouped in cards.
- **Quick panel and battery notices (0.16.0):** a panel from the tray icon to switch
  profile, equalizer and DPI step, a second low-battery warning and a notice when full.
  The panel hasn't been seen on a real screen yet.
- **Music and screen lighting, macro clicks (0.17.0):** two lighting effects that follow
  the sound and the screen, on Windows, and clicks in recorded macros. The music effect
  hasn't been heard with real music yet.
- **Widget (0.18.0):** a small window on top of the others with batteries, profile, equalizer
  and DPI, always or by rules. Tried on an invisible Windows desktop and on a Linux one
  without a screen, not over a real game yet. The quick panel never opened on Windows before
  this, because its arguments arrived as one.
- **Clearer settings and widget (0.19.0):** the widget drawn anew with device icons and text
  that can be read over anything, a menu in groups, larger tick boxes, cards that fit.
- **Time left in the widget (0.20.0):** icons and the estimated time in place of the names.
- **Estimated level (0.21.0):** for devices that only know big steps, from the battery history.
- **A time for each step (0.22.0):** compared with two days of a real Arctis Pro Wireless, whose
  steps lasted from 1.3 to 4 hours. One average for all was up to 16 points off.
- **No false jumps after a rest (0.22.1):** a step up that lasts less than 10 minutes isn't shown.
- **Next:** open.
- **Licence (2026-12-16):** Gustav chose MIT or Apache 2.0. The texts, also those of the
  libraries, are in the repo and the installer.
