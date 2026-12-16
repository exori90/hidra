# SteelSeries headsets

Evidence: `hsc` = HeadsetControl (GPL-3.0, facts only, see
[sources](../sources.md)); **observed** = seen on Gustav's headset.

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
| `39 AA nn` | sidetone, 0 to 9 | ? | hsc, not tried |
| `3C AA nn` | switch off after nn × 10 minutes, 0 = never | ? | hsc, not tried |
| `90 AA` | keep the settings | ? | hsc, not tried |

No command is known that reads the sidetone or the switch-off time back.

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
