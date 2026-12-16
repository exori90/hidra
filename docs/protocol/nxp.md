# NXP protocol (previous generation)

Older K-series keyboards (K63, K68, K70 RGB/MK.2/LUX, K95 RGB/Platinum,
STRAFE) and the M65 / Scimitar / Sabre / Glaive / Harpoon / Ironclaw era of
mice. `protocol = nxp` in [`data/devices.csv`](../../data/devices.csv). Source
tags: [sources.md](../sources.md).

Note that the same product name can exist in both families: the Scimitar RGB
Elite is `0x1B8B` (NXP) and `0x1BE3` (Bragi). Always go by PID and probing,
never by name.

## Transport

- Fixed **64-byte** packets, unnumbered reports, on the vendor collection
  (`ckb`, `olh` `bufferSize = 64`).
- Request `[command][field][args…]`; the reply echoes `[command][field]` and
  carries data from byte 2 on (field-dependent).

## Commands

| Byte | Name | Notes (`ckb` nxp_proto.h) |
|---|---|---|
| `0x07` | SET field | write one field |
| `0x0E` | GET field | read one field |
| `0x7F` | bulk write | up to 5 packets |
| `0xFF` | bulk read | up to 5 packets |

## Fields

| Field | Meaning | Access |
|---|---|---|
| `0x01` | ident (firmware info) | GET, safe |
| `0x02` | **reset** | never send |
| `0x04` | special function mode (G-keys, sniper button): 1 hw / 2 sw | SET |
| `0x05` | lighting mode: 1 hw / 2 sw | SET |
| `0x0A` | poll rate | SET |
| `0x0C` / `0x0D` | **firmware update start / data** | never send |
| `0x13` | mouse subcommands: `0x02` DPI, `0x03` lift, `0x04` snap, `0x05` DPI mask, `0x10`–`0x15` hw colour, `0xD0` DPI profile | GET/SET |
| `0x14` | keyboard hardware colour | GET/SET |
| `0x15` / `0x16` | mouse profile ID / name (UTF-16LE) | GET/SET |
| `0x17` | K95 Platinum hardware animation | |
| `0x22`, `0x25`, `0x27`, `0x28` | software colour (mouse/pad, zoned, 9-bit, 24-bit) | SET |
| `0x40` | key input mode: HID event vs Corsair event per key | SET |
| `0x50` | battery | GET, safe |

`olh` and `ckb` switch NXP mice to software mode with `[0x07, 0x04, 0x02]` and
back with `[0x07, 0x04, 0x01]` (field `0x04`, not `0x05`), and so do we.

## Battery (`0x0E 0x50`)

- `reply[4]` = level index into `[0, 15, 30, 50, 100]` percent.
- `reply[5]` = status with 1 and 2 swapped compared with Bragi:
  1 = discharging, 2 = charging, 3 = full. (`ckb` device.c)

## Detection probe

If Bragi GET `0x11` gets no plausible reply, send `[0x0E, 0x01]` (GET ident)
and accept NXP if the reply echoes `0x0E 0x01`. Read-only.

## Hardware profiles

`ckb` stores NXP mouse/keyboard hardware profiles (`USES_FILE_HWSAVE` list and
fields `0x15`/`0x16`), so NXP devices do support onboard storage. Not in scope
until after the Bragi mouse milestone.

## Taking over a mouse

From `olh`, `ckb` and the corsair-protocol notes. Not tried on a real mouse.

- The mouse doesn't answer writes, and there is no known way to ask for its mode.
  It needs no heartbeat. After the PC has slept the app takes the mouse over again.
- **Buttons:** `07 40 count 00` and then `number, mode` per button. Mode `80` works
  normally, `40` only reports an event. Events are input report `03` with 32 bits;
  bit = button number - 1. The app looks for the vendor collection with that
  report. If Windows keeps it for itself, the mouse is left alone.
- **Lights:** `07 22 count 01` and then `number, r, g, b` per light.
- **DPI:** six stages, 0 is the sniper stage. `0E 13 02 00` asks which one is in
  use and `0E 13 Dn 00` what it holds: `00, separate axes, x LE, y LE, r, g, b`.
  We change the stage in use and write the old bytes back at the end. A fourth
  byte of `01` would mean the stored profile; we never write that.
- Button and light numbers per model are in `data/models`. On the Harpoon RGB PRO
  `olh` is unclear about right and middle, so those are left alone.
- The Dark Core and Dark Core SE have a lighting protocol of their own and the
  M65 RGB, Sabre and Katar are only in `ckb`; those are not taken over.

## Taking over a keyboard

From `olh` and `ckb`. Not tried on a real keyboard.

- Software and hardware mode as on mice. `ckb` waits 30 ms after each and sends
  hardware mode twice, and so do we.
- **Keys:** `07 40 count 00` and then `key, mode`, at most 30 per packet, and
  `07 05 02 00 03` to make it count. Modes as on mice, and `01` and `08` let the
  keyboard do brightness and Windows lock itself. The app sets every key below 144:
  all to normal, except brightness, lock, bound G-keys and locked Windows keys.
- **Events:** input report `03` with a bit per key. Here the bit is the key number
  itself, not one less.
- **Lights, 24 bits:** per colour three bulk packets `7F n length 00 data` with 60, 60
  and 48 lights, then `07 28 colour 03 01`; the last byte is `02` for blue.
- **Lights, 9 bits,** for the K65 RGB, K70 RGB and K95 RGB: 3 bits per colour, 7 is
  dark, two lights per byte, all in four bulk packets, then `07 27 00 00 D8`. (`ckb`;
  `olh` uses 24 bits here too, which `ckb` says flickers.)
- **K55 RGB:** three zones, `07 25 00 00` and then r, g, b for each.

## Mousepads and the headset stand

MM800 (15 lights, from the top right along the edge to the top left) and ST100 (9; the
fifth is the logo). Software mode, then `07 22 14 00` and r, g, b per light; `ckb`
sends the number 15 in place of 20 (`14`). `olh` also sends `07 05 02 00 04` first,
`ckb` doesn't, and neither do we. Not tried on real ones.
