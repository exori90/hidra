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
