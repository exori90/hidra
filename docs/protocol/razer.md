# Razer

Status: built in `crates/hidra-razer` and tested against a made-up device only.
Nothing here has been tried on a real one.

Sources, for facts only ([list](../sources.md)): `orz`, `orgb`, `rqd`, `rbr`,
`uch`. No code is copied. What each product has is in `data/razer.csv`, and where
the keys are in `data/razer-keys.tsv`, both written by `tools/gen_razer_table.py`.

## Never use

- Device mode 1 (`0x00/0x04`): that is the bootloader.
- Profiles 1 to 5 in any command that sets something: those are stored in the
  device. We only use profile 0, which takes effect at once and is forgotten at
  power-off (`rqd`). Some devices may not take it; then the app says so and leaves
  them alone.
- Creating, deleting or resetting profiles (class `0x05`, `0x06/0x0A`), macros,
  pairing, firmware.

Driver mode (mode 3) isn't used either. It would make a keyboard's macro keys
report to us, but also switch off what its Fn key does.

## Transport

- Vendor ID 0x1532. One feature report of 90 bytes, report ID 0, there and back:
  `[status, transaction ID, 0, 0, 0, size, class, command, 80 arguments, checksum, 0]`.
  The checksum is the XOR of bytes 2 to 87. A command that asks has bit 0x80.
- Status: 0 not handled yet, 1 busy, 2 done, 3 failed, 4 no answer (the device
  behind a receiver is off or asleep), 5 unknown command.
- The transaction ID depends on the product (0xFF, 0x3F, 0x1F, 0x9F), sometimes
  another one for lights. Some products need a pause before the answer is asked
  for: mostly 31 or 60 ms, with two old receivers 400 ms (`orz`).
- Which collection takes it differs by product: mostly the mouse collection of
  interface 0, or the second mouse or media key collection of interface 2 or 3 on
  keyboards (`orgb`). The app tries the listed one first and then the others
  with a question for the firmware version, as `rbr` does.

## Commands

Sizes are part of the command; a device may refuse another one.

| Class, command | What | Arguments |
|---|---|---|
| 0x00/0x81 | Firmware version, our "are you there" | |
| 0x07/0x80 | Battery | answer: `[_, 0-255]` |
| 0x07/0x84 | Charging | answer: `[_, 0 or 1]`; not on devices with a battery you change |
| 0x04/0x85, 0x05 | DPI | `[profile, X hi, X lo, Y hi, Y lo, 0, 0]` |
| 0x02/0x8C, 0x0C | A button | `[profile, button, 0, kind, length, 5 bytes]` |
| 0x0F/0x03 | Lights, extended: one row | `[0, 0, row, first, last, r, g, b, ..]` |
| 0x0F/0x82, 0x02 | Effect, extended | `[profile, zone, effect, flags, speed, colours, r, g, b, ..]`; 0 off, 1 steady, 2 breathing, 3 colour cycle, 4 wave, 8 show the rows sent |
| 0x0F/0x84, 0x04 | Brightness, extended | `[profile, zone, 0-255]` |
| 0x03/0x0B | Lights, standard: one row | `[0xFF, row, first, last, r, g, b, ..]` |
| 0x03/0x0C | Lights, linear | `[first, last, r, g, b, ..]`, size 50 |
| 0x03/0x0A | Effect, standard and linear | `[5, 0]` show the rows sent, `[4]` colour cycle |
| 0x03/0x83, 0x03 | Brightness, standard | `[0, zone, 0-255]` |

Zones: 1 wheel, 4 logo, 5 keys, 0x0A light strip, 0x10 and 0x11 right and left
side; 0 is all.

Not used: the oldest mice take DPI in one byte (`0x04/0x01`), and the first Chroma
devices take one colour per zone. Most Kraken headsets and the BlackShark V2 Pro
speak other protocols.

## Buttons

Documented for the Basilisk V3 (`rqd`) and said to be the same on the V3 Pro.
Other mice with transaction ID 0x1F are asked what their left button does. If the
answer isn't exactly "left click", the app doesn't offer buttons.

- Numbers: 1 left, 2 right, 3 middle, 4 back, 5 forward, 0x0E profile, 0x0F sniper,
  0x34 and 0x35 wheel left and right, 0x60 DPI, 0x6A wheel mode.
- Kinds: 0 nothing, 1 mouse button, 2 key, 6 DPI, 7 profile, 0x0A media key with a
  usage of two bytes, high one first.

The app needs presses that nothing else reacts to. So a bound button gets a media
key that the Consumer Page reserves (usages 0x07 to 0x11), on profile 0. Windows
has nothing to do for those, and the app reads them from input report 2
(`[2, usage lo, usage hi, 0..]`) of the mouse's media key collection.
**This is our own idea and untested.** The report seems to have room for one
usage, so of two bound buttons held together only one may count.

## Giving a device back

- Buttons and DPI: what profile 0 said before. After a crash, buttons get what
  profile 1 has stored.
- Lights, extended: the effect each zone had; if that can't be read, the colour
  cycle. Others can't be asked, so they get the colour cycle too. What is stored
  comes back when the device is plugged in again.
- A wireless device forgets profile 0 when it is switched off. The app asks every
  10 seconds whether a bound button still is ours, and takes the device over again
  if not.
