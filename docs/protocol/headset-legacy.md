# Headset legacy protocol (VOID family, HS80 RGB USB)

Older Corsair headsets and their receivers: VOID / VOID PRO / VOID RGB ELITE
wireless, HS70, and the wired HS80 RGB USB. `protocol = headset-legacy` in
[`data/devices.csv`](../../data/devices.csv). Source tags:
[sources.md](../sources.md).

## Transport

- Vendor collection, usage page `0xFFC5`, interface 3 (`hsc`); `olh` uses
  interface 3 as well with 32-byte (VOID ELITE receiver) or 16-byte (HS80 RGB
  USB) buffers.
- The short "commands" `0xC8`–`0xCB` are **HID report IDs**: the first byte of
  the write is the report ID, so on Windows the report ID passed to `WriteFile`
  / `hid_write` is the command itself. Framing in the table: `report-id-cmd`.

## Battery

Write `[0xC9, 0x64]`, read 5 bytes (`hsc` corsair_device.hpp):

| Byte | Meaning |
|---|---|
| 0 | `0x64` |
| 1 | `0x00` |
| 2 | level 0–100, bit 7 (`0x80`) = mic boom up |
| 3 | `0xB1` |
| 4 | status: 0 disconnected, 1 normal, 2 low, 4 or 5 charging |

Mask bit 7 off before using the level. Status 0 means the headset is off or out
of range: show "disconnected", not 0 %.

## Not yet covered

Sidetone (`hsc` uses a feature report on usage page `0xFF00`, interface 0),
notification sounds and lights. HS80 RGB USB uses a 16-byte buffer and a
`cmdDeviceState [0x00, 0x01]` request in `olh`; its exact battery-less
behaviour is to be read before we support it.
