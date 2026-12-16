# Logitech HID++

Status: built in `crates/hidra-logitech` (0.5.0) and tested against a made-up
device only. Nothing here has been tried on a real one.

Sources, for facts only: Logitech's published HID++ documents (the `cpg-docs`
repository and the public folder linked from libratbag), libratbag (MIT),
opengear (MIT/Apache-2.0), and the GPL projects Solaar, cvuchener/hidpp,
OpenRGB and HeadsetControl. No code is copied.

## Never use

Firmware update (0x00C0-0x00D0), device reset (0x1802), forced pairing
(0x1500), hidden features (0x1E00, other 0x18xx), pairing, writes to onboard
memory (0x8100 functions 6-8), persistent diverting (0x1B04 bit 2).

## Transport

- Vendor ID 0x046D. Vendor collections on page 0xFF00 or 0xFF43. Take one whose
  report descriptor has output report 0x11 with 19 bytes.
- Reports: 0x10 short (7 bytes in all), 0x11 long (20), 0x12 very long (64). On
  Windows each is a collection of its own, so replies and errors must be read
  from all of them. Send long reports: some devices don't take short ones.
- `[report, device index, feature index, function << 4 | software ID, params]`.
  The index is 0xFF for a device itself, 1-6 behind a receiver. The reply repeats
  the first bytes. Events have software ID 0, so ours must not be 0.
- Errors: HID++ 2.0 `[.., 0xFF, feature, function, code]`, code 8 is busy: try
  again after 30, 60, 90 ms. HID++ 1.0 `[.., 0x8F, feature, function, code]`:
  code 1 is a HID++ 1.0 device, others mean it is not connected.
- Receivers: Unifying C52B C532, Bolt C548, Nano C52F C534 C535, Lightspeed C539
  C53A C53D C53F C541 C545 C547. Ping indices 1-6. Short event 0x41: a device came
  or went (byte 4 bit 0x40: link is down).

## Features

Root 0x0000: function 0 gives the index of a feature (0: not there), function 1
pings. The other features are found by that index.

| Feature | What | Functions |
|---|---|---|
| 0x0003 | Device info | 0: count, unit ID (4), transports (2), model IDs (3 x 2) |
| 0x0005 | Name | 0: length, 1: text at offset, 2: kind (0 keyboard, 3 mouse, 5 trackball, 8 headset) |
| 0x1000 | Battery | 0: level, next level, status |
| 0x1001 | Battery voltage | 0: mV, flags (bit 7 charging) |
| 0x1004 | Unified battery | 1: percent, level bits (8 full, 4 good, 2 low, 1 critical), status (0 discharging, 1, 2 and 4 charging, 3 full) |
| 0x1F20 | Headset battery | 0: mV, flags (bit 0 valid, bit 1 charging); error: headset is off. 2: minutes until switch-off |
| 0x1B04 | Buttons, office devices | 0: count, 1: info (control ID, task, flags: bit 5 divertable, bit 7 virtual), 3: `[ID, flags, remap]`, flags bit 0 divert, bit 1 divert is valid; event 0: up to 4 pressed IDs |
| 0x1D4B | Wireless status | event 0: the device woke and forgot its settings |
| 0x2201 | DPI | 1: list for sensor, 2: get, 3: `[sensor, DPI]` |
| 0x2202 | DPI, newer | 1: abilities (bit 0 Y axis, bit 1 lift-off), 2: `[sensor, axis, page]` list from byte 3, 5: get, 6: `[sensor, X, Y, lift-off]` |
| 0x4522 | Switch keys off | 1: list of HID usages, 3: all on again |
| 0x8010 | G-keys | 0: count, 2: software control; event 0: bits, little endian |
| 0x8040 | Brightness | 0: highest, 1: get, 2: set |
| 0x8060, 0x8061 | Report rate | 0x8060: 1 get, 2 set; 0x8061: 2 get, 3 set |
| 0x8070 | Lights by zone | 0: count, 1: zone info, 2: effect info, 3: `[zone, effect, params]` with byte 12 = 0 for not stored; the effect is its place in the list of the zone, not its ID; 8: software control `[1, 1]` |
| 0x8071 | Lights by zone, newer | 0: info, 1: `[zone, effect, params]` with byte 12 = 1 for not stored, 5: software control `[1, 3, 5]`, release `[1, 0, 0]` |
| 0x8080 | Light per key | 3: `[group, count, (key, r, g, b)..]`, 5: show; group 1 is keys by HID usage |
| 0x8081 | Light per key, newer | 0: bitmap of keys, 1: up to 4 `(key, r, g, b)`, 6: `[r, g, b, up to 13 keys]`, 7: show. Key = HID usage - 3, modifiers from 104, G1 180, logo 210. Needs 0x8071 control; repeat the first frame |
| 0x8100 | Onboard profiles | 1: set mode (1 onboard, 2 host), 2: get mode, 5: read memory `[sector, offset]` |
| 0x8101 | Profiles, newer | 6: 5 host, 3 back; use before 0x8100 |
| 0x8110 | Buttons, gaming mice | 0: count, 1: start, 2: stop, 3 and 4: get and set one byte per button (0 off, else button number, only in host mode); event 0: bits, big endian |
| 0x8300 | Sidetone | 0: get, 1: set, 0-100 |

DPI lists are 16-bit values up to a 0; a value from 0xE000 on is a step (low 13
bits) from the value before it to the one after. Effects: 0 off, 1 fixed, 3 cycle,
10 breathing. Light zones: 1 primary, 2 logo, 3 left, 4 right, 5 combined, 6-11
primary 1-6.

What the buttons of a gaming mouse do from the factory is in its ROM profile:
sector 0x0101, offset 32, 4 bytes each. `80 01` and a bit mask is a mouse button;
`90` and a code is special: 1 and 2 tilt, 3 and 4 DPI up and down, 5 DPI cycle, 7
DPI shift. That is enough to name the buttons and find the DPI button.

Cell voltage to percent: 4186 100, 4067 90, 3989 80, 3922 70, 3859 60, 3811 50,
3778 40, 3751 30, 3717 20, 3671 10, 3646 5, 3579 2, 3500 0.

G522, G735, PRO X 2 and Astro headsets speak another protocol (Centurion).

## How the module works

- `hidpp.rs`: a `Hub` is one USB or Bluetooth device, a `Link` one device on it.
  One request at a time; each collection has a thread that reads it.
- The model is built at run time from the features. The tray app writes it to
  `devices.toml`, which the settings window reads. `models.rs` is only for the
  list of supported devices.
- Taking over: go to host mode, keep the report rate, then button spy with 0 for
  bound buttons, or 0x1B04 temporary diverting where there is no 0x8110. Only
  lighting that isn't stored. Everything is undone on exit, also from
  `restore_all`.
- A sleeping device is no error: nothing is sent to it, and it gets everything
  again after 0x1D4B or 0x41, or once it answers. Heartbeats don't wake it.
- A watcher per receiver and headset dongle reads those events, and every 10 s
  pings only the devices that were away. The receiver isn't told to send 0x41,
  since that is a setting of its own; some never do.
- Wireless devices play the cycle instead of the rainbow, which would take twenty
  messages a second.
- The app pauses Logitech while G HUB, Gaming Software, Options, Options+ or
  SetPoint runs. Not for `lghub_updater.exe`, which always runs.

To see what the app reads from connected devices, without changing anything:

```powershell
cargo test -p hidra-logitech on_this_computer -- --ignored --nocapture
```

## To check on a real device

Anything. First: names of the buttons, binding one, DPI and its button, each
lighting effect, quitting the app gives all of it back, and a wireless mouse
that fell asleep.

Later: switching keys off (0x4522), typing keys as binds, the Powerplay mat behind
its receiver, Centurion headsets.
