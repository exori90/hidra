# HyperX devices

Evidence: `hsc` = HeadsetControl (GPL-3.0, facts only), `orgb` = OpenRGB (GPL-2.0,
facts only), see [sources](../sources.md). We have none of these devices, so nothing here
is observed.

HyperX belonged to Kingston (`0951`) and now to HP (`03F0`). The same device often exists
with both. HP sells much else, so devices are found by product ID only. All numbers are
hexadecimal unless they have a unit. Reports are written with their ID first; `0` means
that the device doesn't number them, and then the ID isn't on the wire.

## Headsets (`hsc`)

| Headset | Product | MI | Report |
|---|---|---|---|
| Cloud II Wireless | `03F0:0696`, `018B` | 0 | `06` |
| Cloud III, cable | `03F0:089D`, `03CC` | ? | feature `20` |
| Cloud III S Wireless | `03F0:02CC` | 3 | `0C` |
| Cloud Alpha Wireless | `03F0:098D` | ? | `21` |
| Cloud Alpha 2 Wireless | `03F0:08BE` | 2 | one per command |
| Cloud Flight | `0951:16C4`, `1723` | ? | `21` |

| Headset | Question | Answer |
|---|---|---|
| Cloud II Wireless | `06 FF BB 02` | the same, level at [7] |
| | `06 FF BB 03` | the same, [4] = 1: charging |
| Cloud III S | `0C 02 03 01 00 op` | [3] = 1, [5] = op, value at [6]. op `02`: 2 = connected; `06`: level, over 100 = off; `48`: 1 = charging |
| Cloud Alpha Wireless | `21 BB 03` | [3] = 1: off |
| | `21 BB 0C` | [3] = 1: charging, and then the level isn't known |
| | `21 BB 0B` | level at [3] |
| Cloud Alpha 2 | `52 01` | `53 01`, [2] = 0: off |
| | `50 02` | `51 02`, level at [2], [3] = 1: charging |
| Cloud Flight | `21 FF 05` | millivolts at [3] and [4], high byte first; over `100B`: charging |

That the Alpha Wireless and the Flight repeat the question is our reading of the offsets;
`hsc` doesn't say so. The level of the Flight is our own estimate from the voltage.

| Headset | Sidetone | Switch-off |
|---|---|---|
| Cloud II Wireless | - | `06 FF BB 22 minutes` |
| Cloud III | feature `20 86 on` | - |
| Cloud III S | `0C 02 03 00 00 0D on` | `0C 02 03 00 00 4A` seconds, high byte first; never = `7AC0` |
| Cloud Alpha Wireless | `21 BB 10 on`, then `21 BB 11 level` | `21 BB 12 minutes` |
| Cloud Alpha 2 | see below, 1 to 20 | - |

The Alpha 2 only takes all sound settings at once. `60 02` asks for them; the answer
`61 02` has 12 bytes from [4] on. In these, [4] is sidetone on or off, [5] its level and
[11] the equalizer preset, 1 to 3. `60 01` and the 12 bytes sets them. The app changes only
the sidetone, and sends nothing if what it read is out of range.

Left out: the Kingston Cloud II Wireless (`0951:1718`) and the Cloud Alpha S (`0951:16ED`).
Both want to be asked for an input report first, which our HID library can't do on Windows.

## Lights (`orgb`)

None of these commands stores anything. Except for the Dart, the devices go back to their
own lighting by themselves when no colours come for a while. Nobody says how long that is:
`orgb` repeats every 50 ms, on the Elite 2 every second. We repeat every 250 ms, and stop
that to give the device back.

| Device | Product | MI, page | Speaks |
|---|---|---|---|
| Alloy Origins | `0951:16E5`, `03F0:0591` | 3 | 9 blocks |
| Alloy Elite 2 | `0951:1711`, `03F0:058F` | 3 | 9 blocks |
| Alloy Origins 60, 65 | `0951:1734`, `03F0:0C8E`; `03F0:038F` | 3 | 5 blocks |
| Alloy Origins Core | `0951:16E6`, `03F0:098F` | 2 | buffer |
| Origins 2 65 | `03F0:0CC2` | 3 | `44`, 4 reports |
| Eve 1800 (ten zones) | `03F0:08C2` | 2 | `44`, 1 report |
| Alloy FPS RGB | `0951:16DC` | 2, `FF01` | by colour |
| Alloy Elite RGB | `0951:16BE` | 2, `FF01` | by colour, and more |
| Fury Ultra | `0951:1705` | 0 | 2 blocks |
| Pulsefire Mat, Mat XL | `03F0:0F8D`, `0951:1741` | 1, `FF90` | 2 blocks |
| Pulsefire Haste | `0951:1727`, `03F0:0F8F` | 3, `FF90` | its own |
| Pulsefire Surge | `0951:16D3`, `03F0:0490` | 1, `FF01` | its own |
| Pulsefire FPS Pro, Core, Raid | `0951:16D7`; `0951:16DE`, `03F0:0D8F`; `0951:16E4` | 1, `FF01` | `07 0A` |
| Pulsefire Dart | receiver `0951:16E1`, `03F0:068E`; cable `0951:16E2`, `03F0:088E` | 2, `FF00`; 1, `FF13` | `D2` |

- **Blocks:** feature reports of 64 bytes without an ID. First `04 F2 00 00 00 00 00 00 n`, then
  *n* reports with 16 times `81 r g b`. Which light is which key is in `keys.rs`.
- **Haste:** `04 F2 00 00 00 00 00 02`, then `81 r g b 00 00 00 02`.
- **`44`:** output report `44`: `01 04 00`, then `02 n 00` and 20 times `r g b`.
- **Buffer:** output reports without an ID: `A2 n 00 length` and up to 60 bytes of a buffer of
  380. Light *i* has green at *i* / 12 × 48 + (*i* / 6 mod 2) × 8 + *i* mod 6, red 16 bytes
  further and blue 32.
- **By colour:** feature report `07`: `16 c A0`, where *c* is 1 for red, 2 for green, 3 for blue.
  From byte 8 on there is one byte for each light. 10 ms between them. The Elite has a
  fourth, `16 04 A0`, for its strip and media keys, with all three colours.
- **Surge:** feature report `07`: `14 00 A0`, 32 reds at `08`, greens at `28`, blues at `48`, and
  the logo at `6C`.
- **`07 0A`:** up to two times `r g b`, and `A0` at [8].
- **`D2`:** output report without an ID: `D2 light 00 08 r g b r g b brightness speed`; light `00` is
  the logo, `10` the wheel; brightness up to 100. `DE FF` would store it, so we never send that.

The Origins Core and the Eve 1800 also have a brightness command. We don't know whether it is
stored, so a keyboard that is set to dim stays dim.

Left out: microphones; key presses; DPI and buttons of mice, which nobody has written down.
