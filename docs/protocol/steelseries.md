# SteelSeries devices

Evidence: `hsc` = HeadsetControl (GPL-3.0, facts only, see
[sources](../sources.md)); `rvl` = rivalcfg; `orgb` = OpenRGB (GPL-2.0, facts only);
**observed** = seen on Gustav's headset.

## Arctis Pro Wireless

The base station shows up as two USB devices (observed):

| PID | What | Vendor collections |
|---|---|---|
| `0x1290` | control | MI_00 `FF00:0001`: 32 bytes in and out, no report IDs. MI_01 `FFC0:0001`: input only |
| `0x1294` | audio | MI_05 `FF00:0001`: reports `0x90`, `0xC4`, `0xE2`, `0xFF`; not used |

Commands go to `0x1290` MI_00 and are padded with zeros.

| Command | Meaning | Answer | Evidence |
|---|---|---|---|
| `40 AA` | battery | `[level]`, 0 to 4 | hsc, observed |
| `41 AA` | status | `04 02` = headset on; `02` = off | hsc; on observed, off not |
| `39 AA nn` | sidetone, 0 to 9 | ? | hsc, observed |
| `3C AA nn` | switch off after nn × 10 minutes, 0 = never | ? | hsc, observed |
| `2E AA nn` | equalizer: 0 Balanced, 1 Immersion, 2 Performance, 3 Entertainment, 4 Music, 5 Voice, 6 the user's own | ? | claw (names *unverified*), observed |
| `3E AA nn` | light of the muted microphone, 0 to 10 | ? | asm, observed |
| `85 AA nn` | screen brightness, 0 to 10 | ? | asm, observed |
| `89 AA nn` | idle screen: 0 dim, 1 off, 2 screen saver | ? | asm, observed |
| `60 AA nn` | idle time, nn × 10 seconds, 3 to 60 in steps of 3 | ? | asm, observed |
| `12 AA` | how all of this is set | see below | observed |
| `90 AA` | keep the settings | ? | hsc, not tried |

"Observed" for a setting means that the answer to `12 AA` changed with it (2026-12-17),
not that somebody heard or saw it. Commands need about 35 ms between them.

The answer to `12 AA`, by place: 0 sidetone, 1 always 1 (perhaps the volume limiter),
2 switch-off time, 3 equalizer, 4 microphone light, 6 screen brightness, 11 idle time,
12 idle screen, 15 to 19 the five equalizer bands (100, 300, 900, 2500 and 8000 Hz,
6 = flat), which follow the preset. It comes from the base station, so also while the
headset is off.

The headset has no microphone volume; on Windows Hidra sets the recording level of its sound
device (`1038:1294`). Setting single equalizer bands (`83 AA`) is not decoded (cham).

**Answers don't name their question.** SteelSeries GG asks three things every
5 s, and every program that has the device open gets all answers (observed:
`02`, `04 02`, `04 00`, about 40 ms apart; the third question is unknown). So the
app takes an answer only if no other report comes within 80 ms, and asks again
otherwise. With GG running, its own polling went on as before.

The headset's battery is swapped and charged in the base station, so there is no
charging state.

## The other Arctis headsets

All from `hsc`, none tried by us. Commands start with the report ID where there
is one, and replies start with the report ID and the question, so a reply to
SteelSeries GG's identical question is as good as ours. Reply offsets count from
the first byte of the report.

| Family | MI, page, report | Ask | Level (full) | Off | Charging |
|---|---|---|---|---|---|
| Arctis 1, 7X, 7P | 3, `FF43`, `06` | `12` | [3] (100) | [2] = 1 | - |
| Arctis 7, Pro 2019, Pro GameDAC | 5, `FF43`, `06` | `18` | [2] (100) | level 0 (our guess) | - |
| Arctis 7+ | 3, `FFC0`, none | `B0` | [2] (4) | [1] = 1 | [3] = 1 |
| Nova 3P, 3X, 5, 5X | 3, `FFC0`, none | `B0` | [3] (100) | [1] = 2 | [4] = 1 |
| Nova 7, 7X, 7P | 3, `FFC0`, none | `B0` | [2] (4 or 100, by product ID) | [3] = 0 | [3] = 1 or 2 |
| Nova Pro Wireless | 4, any, `06` | `B0` | [6] (8) | [15] = 1 | [15] = 2 |
| Nova Pro Omni | 3, `FFC0`, `01` | `B0` | [6] (100) | [15] = 1 | [15] = 2 |
| GameBuds | 3, `FFC0`, none | `B0` | [5], [6] (100) | [3], [4] not 3 | - |

That the replies of the Arctis 1 and 7 repeat the question is our reading of the
offsets; `hsc` doesn't say so.

| Family | Sidetone | Switch-off | Keep |
|---|---|---|---|
| Arctis 1 / Arctis 7 | `35 01 00 nn` to 18, `35` = off | `53` / `51` minutes | `09` |
| Arctis 7+ | `39 nn` to 3 | `A3` minutes | `09` |
| Nova 3P, 3X | `39 nn` to 10 | `A3` minutes: 1, 5, 10, 15, 30, 45, 60, 75, 90 | `09` |
| Nova 5, 5X | `39 nn` to 10 | `A3` minutes | `09`, `35 01` |
| Nova 7, 7X | `39 nn` to 3 | `A3` minutes | `09` on `227E` only |
| Nova 7P | has none | `A3` minutes | - |
| Nova Pro Wireless | `39 nn` to 3 | `C1 n`: never, 1, 5, 10, 15, 30, 60 | `09` |
| Nova Pro Omni | `38 on nn` to 10 | ? | - |

Where no "keep" command is known, the headset may forget the setting when it is
switched off; the app sends a setting only once.

## Mice

From `rvl`, the lighting of the Rival 100, 300, 3 and the Aerox mice also from `orgb`. None
tried by us. Commands are output reports without an ID, padded with zeros.

**Nothing is stored.** Every mouse has a command of its own for that (`09`, `11` or
`59`), which the app never sends. So what we set lasts until the mouse loses power.
The Rival 5 is left out: `rvl` has such a command for it, but `orgb` says it stores the
current state by itself.

**Nothing can be read** but the battery and the firmware version. The app can't put back
what was set before, nor know which DPI step is in use.

Interface 3, `FFC0:0001`, or interface 0 on older ones. Through the receivers of the Aerox
and Prime mice, `40` is added to the first byte and every command is answered.

### DPI

The mouse goes through the steps itself, so it gets all of them. `n` = number of steps,
`at` = the one in use, from 0 or 1.

| Mice | Command | at from | A step is |
|---|---|---|---|
| Rival 3 | `0B 00 n at ..` | 1 | Core |
| Aerox 3 | `2D n at ..` | 1 | Core |
| Rival 3 Gen 2 | `34 n at ..`, x and y per step | 0 | Core |
| Aerox 5; Aerox and Prime wireless | `2D n at ..` | 0 | Air |
| Rival 3 Wireless | `20 n at ..` | 1 | Air, two bytes |
| Rival 3 Wireless Gen 2 | `2C n at ..`, five x, then five y | 1 | Air |
| Prime, Prime+ | `61 n at ..` | 0 | DPI / 50, two bytes |
| Prime Mini | `2D n at ..` | 0 | DPI / 50, two bytes |
| Sensei TEN | `55 00 bits at ..`, a bit per step | 1 | DPI / 50, two bytes |
| Rival 100, 105, 95; Kana v2; Kinzu v2 | `03 step value` | | one of 8 (Kinzu: 4) |
| Rival 106, 110, 300S | `03 step value` | | Core |
| Rival, Rival 300 | `03 step value` | | DPI / 50 |
| Sensei RAW | `03 step value` | | DPI / 90 |
| Rival 310, Sensei 310 | `53 00 step value 00 42` | | DPI / 100 - 1 |
| Rival 500, 600, 700, 710 | `03 00 step value 00 42` | | DPI / 100 - 1 |
| Rival 650 | `15 step value` | | DPI / 100 - 1 |

Five steps, or two where the command has a `step` (1 or 2). Core and Air are the sensors'
own tables, in `mouse_models.rs`. Two bytes are little endian.

### Lighting

| Mice | Colour | Before that |
|---|---|---|
| Rival 100, 105, 106, 110, 300S | `05 00 r g b` | `07 00 01` steady |
| Rival, Rival 300 | `08 light r g b`: 1 logo, 2 wheel | `07 light 01` steady |
| Rival 3 | `05 00 light r g b 64`: 1 to 3 strip, 4 logo | `06 00 04` steady |
| Aerox 3, Aerox 5, Rival 3 Gen 2 | `21 bit ..`, each light has its own place for the colour | `23 64` brightness |
| Aerox wireless | `21 01 light r g b`, from 0 | |
| Prime Mini / wireless | `21 00 r g b` / `21 01 00 r g b` | |
| Prime, Prime+ | `62 01 r g b`, 15 zeros, `FF` | `5F 00 01` brightness |

### Battery

| Mice | Ask | Answer |
|---|---|---|
| Aerox and Prime wireless | `92` | `[1]`: bit 7 charging, rest (percent / 5) + 1 |
| Rival 3 Wireless, Gen 2, Rival 650 | `AA 01` | `[0]` percent, `[2]` = 1 charging |

That the answer to `92` starts with `92` is our guess, from how `orgb` reads the firmware
version. A mouse that doesn't answer counts as off.

## Keyboards

All from `orgb`, none tried by us. Only the lights; nothing the app sends is known to be
stored. Reports have no ID. Feature reports must have exactly the length the keyboard
says, or it ignores them, so the app takes the length from the report descriptor.

### A colour per key

Apex 5, 7, 9 and Pro. Interface 1, or interface 3 `FFC0:0001` on the wireless ones, by
cable and through the receiver.

| Command | Report | Meaning |
|---|---|---|
| `3A n`, then `key r g b` for each | feature | colours, older ones |
| `40 n ..` | feature | colours, newer ones |
| `61 n ..` | feature | colours, wireless ones |
| `4B` | feature | before the first colours, on newer ones |
| `3B` / `41` | output | back to its own lighting, older / newer |
| `90` | output | firmware version, as text after `90` |

`key` is the USB number of the key; `F0` is Fn and `FB` the media key. A keyboard ignores
keys it doesn't have, so all get the same list. The app sends `3B` or `41` when it
lets go of the keyboard.

| Keyboards | Colours | Newer way to start and stop |
|---|---|---|
| Apex 5, 7, 7 TKL, Pro | `3A` | no |
| Apex Pro TKL | `3A`, `40` from firmware 1.19.7 | from 1.19.7 |
| Apex 9 TKL, 9 Mini | `40` | from 1.19.7 |
| Apex Pro TKL (2023) | `40` | no |
| Apex Pro TKL Gen 3 | `40` | yes |
| Apex Pro TKL Wireless (2023), Gen 3 | `61` | yes |

The app never sends `89`, which chooses a profile. The keyboard's own brightness doesn't
dim these colours.

### Zones

| Keyboard | Where | Colours | Brightness |
|---|---|---|---|
| Apex 3 | interface 3 | `0B 00`, ten times `r g b` | `0A 00 nn`, to `64` |
| Apex 3 TKL | interface 1, `FFC0:0001` | `21 FF`, eight times `r g b` | `23 nn`, to `10` |

The Apex 3 stores its colours with `06 00 08` and `09`, which the app never sends. The TKL
has no memory, says `orgb`. Neither has a known way back to its own lighting but to unplug it.

### Left out

The first Apex (`1202`) and the 350 (`1206`): nobody says whether they store their
colours. The M750 (`0616`): it needs a start sequence nobody explains. The Apex Pro Gen 3
(`1640`): `orgb` treats it like the oldest, unlike its TKL version, so one may be wrong.

## Mousepads

QcK Prism Cloth, interface 0, from `orgb`. Two lights, bottom and top. One feature report
with both, then the output report `0D` to show it:

`0E 00 02 00`, `r g b FF 32 C8 00 00 00 01 00 00`, `r g b FF 32 C8 00 00 01`, `01 00 01`

What the other bytes mean isn't known. Nobody found a way to store or to read it.
