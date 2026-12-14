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

`olh` switches NXP devices to software mode with `[0x07, 0x04, 0x02]` and back
with `[0x07, 0x04, 0x01]` (field `0x04`, not `0x05`). Both fields exist; which
one gates button events vs lighting is to be confirmed before we write.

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
