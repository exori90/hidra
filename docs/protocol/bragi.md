# Bragi protocol

Corsair's current peripheral protocol: most mice, keyboards and wireless
headsets released since about 2020, plus the Slipstream receivers. Which
products speak it is recorded in [`data/devices.csv`](../../data/devices.csv)
(`protocol = bragi`).

Source tags are explained in [sources.md](../sources.md). Anything not marked
*observed* still has to be confirmed on hardware by the probe (milestone 1).

## Transport

- Commands go to a **vendor-defined HID collection** (usage page `0xFF00` or
  higher with an output report). On Windows every top-level collection is its
  own device path; the mouse and keyboard collections are opened exclusively by
  the OS and cannot be used. (`olh`, `hsc`)
- Mice: commands on interface MI_01, unsolicited events on MI_02 (`olh`
  scimitar module opens interface 2 for its listener). Keyboards and receivers
  follow the interface number in the device table; headsets use one collection
  for both replies and events.
- **Packet size** is 64, 128, 512 or 1024 bytes depending on the device (`ckb`
  `USES_BRAGI_LARGE`/`USES_BRAGI_JUMBO`, `olh` `bufferSize`). Cooling hubs go
  to 384/512 but are out of scope. We read it from the HID descriptor (output
  report length) and treat the table value only as a cross-check.
- The packet is always sent full length, zero padded.

## Framing

The *Bragi payload* below is the HID report body without the report ID. How it
is wrapped depends on the device:

| Framing | Used by | Out | In |
|---|---|---|---|
| `unnumbered` | mice, keyboards, Slipstream receivers | report ID 0 (none) + payload | payload |
| `report-02/01` | Bragi headsets and headset receivers (Virtuoso, HS80 wireless, VOID v2, HS80 MAX, Virtuoso MAX) | report ID `0x02` + payload | report ID `0x01` + reply |

`report-02/01` is documented by `hsc` (corsair_virtuoso_xt.hpp, usage page
`0xFF42`) and matches what `olh` writes for every headset module (`0x02` as the
first byte on the wire). Virtuoso XT/SE also send unsolicited volume events on
input report `0x0E`, which must be skipped when waiting for a reply (`hsc`).
In `report-02/01` replies the byte after the report ID is `0x01` when the
reply was relayed from a headset behind a receiver and `0x00` when it came from
the device itself (`hsc`).

**Rule for our code:** derive the framing from the parsed HID report
descriptor (does the vendor collection declare report IDs, and which ones are
output vs input), never from the product ID. The table's `framing` column is a
hint for tests and for the probe's "matches table?" check.

## Request / reply

```
request:  [target] [command] [args ...]                 (zero padded)
reply:    [target/echo] [command echo] [status] [value LE ...]
```

- `target` `0x08` = the device the handle belongs to. Through a receiver,
  `0x08` = the receiver itself and `0x09` (= `0x08 + n`) = paired device n.
  (`ckb` `BRAGI_MAGIC`, `hsc` `RECEIVER_ENDPOINT`/`HEADSET_ENDPOINT`)
- Status: `0x00` ok, `0x05` not supported (`ckb` `BRAGI_ERROR_NOTSUPPORTED`),
  `0x09` write refused, which happens for SETs unless the device is in software
  mode (`hsc`).
- Neither `olh` nor `ckb` tags requests; they write and read the next report.
  We match a reply by its command echo, drain stale input before a request,
  and keep one request in flight per handle (`hsc` does the same draining).
- *Observed* (Scimitar RGB Elite `0x1BE3`, 2026-12-14): on unnumbered devices
  reply byte 0 is `0x00`, not a target echo. Replies are the full input report
  length (128 bytes), with the report ID already stripped by hidapi on Windows.

## Observed: Scimitar RGB Elite `0x1BE3` (wired)

Probe output: [observations/2026-12-14-scimitar-rgb-elite-1be3.txt](../observations/2026-12-14-scimitar-rgb-elite-1be3.txt).

| Collection | Usage page / usage | Reports | Role |
|---|---|---|---|
| MI_00 | `0x0001` / `0x0002` | – (OS) | HID mouse |
| MI_01 | `0xFF42` / `0x0001` | in 128 B, out 128 B, no report IDs | **commands** |
| MI_02 | `0xFF42` / `0x0002` | in 64 B only | **events** (no output report) |
| MI_03 | `0x0001` / `0x0006`, `0x000C` / `0x0001` | – (OS) | keyboard + consumer control |

| GET | Request (after report ID 0) | Reply | Meaning |
|---|---|---|---|
| `0x11` VID | `08 02 11 00` | `00 02 00 1c 1b` | `0x1B1C` |
| `0x12` PID | `08 02 12 00` | `00 02 00 e3 1b` | `0x1BE3` |
| `0x13` app fw | `08 02 13 00` | `00 02 00 01 02 15 00` | 1.2.21 |
| `0x14` bootloader fw | `08 02 14 00` | `00 02 00 00 01 04 00` | 0.1.4 |
| `0x03` mode | `08 02 03 00` | `00 02 00 01 00` | hardware (iCUE quit) |
| `0x01` poll rate | `08 02 01 00` | `00 02 00 04 00` | 1 ms |
| `0x0F` / `0x10` battery | `08 02 0f 00` | `00 02 05 …` | status `0x05` not supported (wired) |

Note that the event collection's input report is 64 bytes even though the
command collection uses 128.

### Commands

| Byte | Name | Args | Notes |
|---|---|---|---|
| `0x01` | SET | `prop_lo prop_hi value LE…` | refused (`0x09`) unless software mode |
| `0x02` | GET | `prop_lo prop_hi` | read-only, safe to probe |
| `0x05` | close handle | `0x01 handle` | (`ckb`, `olh`) |
| `0x06` | write data | `handle len_lo len_hi 0 0 data…` | first chunk |
| `0x07` | continue write | `handle data…` | following chunks |
| `0x08` | read data | `handle` | |
| `0x09` | probe handle | `handle` | reply carries the resource's size (`omp`) |
| `0x0B` | delete resource | `res_lo res_hi` | **never send**; iCUE sends it before rewriting a profile table on the Ironclaw (`omp`) |
| `0x0D` | open handle | `handle res_lo res_hi` | resource is 16-bit (`ckb` bragi_common.c) |
| `0x12` | heartbeat | – | `olh` sends it every 20 s while in software mode |
| `0x24` | list paired devices | – | receivers only (`olh` slipstream, headsetdongle) |

Sources: `ckb` bragi_proto.h for 0x01–0x0D, `olh` for 0x12 and 0x24.

### Properties (GET/SET)

| Prop | Meaning | Values |
|---|---|---|
| `0x01` | poll rate | 1 = 8 ms, 2 = 4 ms, 3 = 2 ms, 4 = 1 ms (`ckb`) |
| `0x02` | brightness | 0–1000 |
| `0x03` | mode | 1 = hardware, 2 = software, 4 = sleep (`olh`) (newer keyboards use 6 for software) |
| `0x06` | lift-off distance | 2 to 4 (`omp`); the Scimitar RGB Elite has 2 (observed) |
| `0x07` | angle snap | bool; 0 (observed) |
| `0x0D` / `0x0E` | sleep enable / timeout | (`olh`, `hsc`) |
| `0x0F` | battery level | 0–1000, ÷10 for percent |
| `0x10` | battery status | 1 charging, 2 discharging, 3 full |
| `0x11` | USB VID | `0x1B1C` for Corsair; used to detect Bragi |
| `0x12` | USB PID | |
| `0x13` / `0x14` | app / bootloader firmware version | |
| `0x15` / `0x16` | radio app / bootloader firmware | wireless only |
| `0x1E` / `0x1F` | DPI stage index / enabled mask | |
| `0x20`–`0x22` | DPI values (`0x21` X, `0x22` Y; simpler mice such as Katar PRO and M55 take `0x20` for both, `olh`) | |
| `0x2F`–`0x31` | DPI stage colours | (`ckb`) |
| `0x36` | receiver sub-device bitfield | which paired slots are connected |
| `0x40` | seconds since last use | wireless devices (`olh`) |
| `0x41` | hardware layout | keyboards (ANSI/ISO…) |
| `0x44` | coarse brightness | keyboards (`ckb`) |
| `0x46` / `0x47` | sidetone enable / volume | headsets |
| `0x96` | max poll rate | as `0x01`; 4 on the Scimitar RGB Elite (observed) |
| `0xA6` | mic status | HS80 (`hsc`) |

Battery on wireless headsets can be read **without** switching to software
mode, which avoids an audible pop (`hsc` `wakeDevice`). The tray app's battery
feature therefore needs GETs only.

### Resources (opened with `0x0D`)

| Resource | Meaning |
|---|---|
| `0x01` | lighting (RRR…GGG…BBB planes) |
| `0x02` | key enable map (mice: one byte per button) |
| `0x05` / `0x06` | pairing ID / encryption key (never touch) |
| `0x10` | monochrome lighting |
| `0x22` | alternate lighting (RGBRGB…) |
| `0x2E` | extra lighting |

## Unsolicited input

On the event interface (MI_02 for mice), payload byte 1 says what it is (`ckb`
`BRAGI_INPUT_*`, `olh` scimitar listener):

| `payload[1]` | Meaning |
|---|---|
| `0x01` | notification; `payload[2]` = id, e.g. `0x36` receiver connection status; battery changes may also arrive here |
| `0x02` | button bitfield, u32 LE at bytes 2..6 (only buttons disabled in the key map) |
| `0x05` | dial |
| `0x09` | tilt |

## Software mode and safety

- SETs need software mode (prop `0x03` = 2). Leaving a device in software mode
  leaves it without its hardware lighting/DPI behaviour, so the app must set
  hardware mode (`0x03` = 1) on exit.
- `olh` sends a heartbeat (`0x12`) every 20 s while it holds a device in
  software mode.
- *Observed* (Scimitar `0x1BE3`, 2026-12-14, `corsair-lab heartbeat` and
  `silent`): SET mode `08 01 03 00 02` is accepted (reply command echo `0x01`,
  status `0x00`). With **no** heartbeat the mouse stayed in software mode for
  90 s of complete silence, and for 60 s with only mode GETs. So the device
  does **not** fall back to hardware mode by itself (at least not within
  90 s): crash safety has to come from our own handlers plus a start-up
  check that restores hardware mode.
- Never send: firmware writes, bootloader or reset commands, anything on
  resources `0x05`/`0x06`, or unknown commands.

## Key remapping on Bragi mice

How `olh` does it for the Scimitar RGB Elite (`0x1BE3`, 17 buttons):

1. Open handle 1 on resource `0x02`: `[0x08, 0x0D, 0x01, 0x02]`.
2. Write the map: `[0x08, 0x06, 0x01, len_lo, len_hi, 0x00, 0x00, b0 … b16]`,
   one byte per button, 1 = normal HID behaviour, 0 = disabled.
3. Close the handle: `[0x08, 0x05, 0x01, 0x01]`.
4. Disabled buttons now report on MI_02 as `payload[1] = 0x02` with a u32
   button bitfield, and the app performs the bound action in software.

Open question (see [plan.md](../plan.md#open-questions)): whether the key map
survives a switch back to hardware mode.

Side effect to check: `keel` reports that on its Bragi keyboard, keys with an
onboard remap send **nothing** over normal HID while the device is in software
mode. If the Scimitar does the same, onboard binds go dead whenever our app
holds it in software mode, so the app would have to perform them itself.

## Live lighting and DPI

Used by the tray app on the Scimitar RGB Elite. Both are live values, not
stored in the mouse.

- **Lighting:** open handle 0 on resource `0x01` and keep it open. Each frame is
  one write, `[0x08, 0x06, 0x00, len_lo, len_hi, 0, 0, data]`, with all reds,
  then all greens, then all blues (15 bytes for 5 LEDs). (`olh`, `omp`)
- **LED order:** logo, scroll wheel, front right, side buttons, front left
  (`orgb`). `olh` uses the last one to show the DPI stage.
- **DPI:** SET `0x21` (X) and `0x22` (Y), u16, 100 to 18000. Values outside that
  range answer status `0x01`. (`omp`)
- In software mode the DPI button does nothing by itself (`olh` handles it in
  software), so the app disables it in the key map and steps the DPI itself.
- *Observed* (2026-12-16): our mouse accepts the lighting writes (status `0x00`,
  also at 20 frames per second) and the DPI SETs. Which LED is which is not
  confirmed yet.
- *Observed* (2026-12-16): the **brightness property `0x02` applies to live
  colours too**. Ours was stored as 0, so every frame was accepted and the LEDs
  stayed dark. The app raises it to 1000 once, when it has colours to show. This
  is the only stored value it writes.

## Onboard profiles

### Observed on our mouse

Read with `corsair-lab profiles` on 2026-12-16 (`0x1BE3`, firmware 1.2.21,
hardware mode, nothing written):
[observations/2026-12-16-scimitar-onboard-baseline.txt](../observations/2026-12-16-scimitar-onboard-baseline.txt).

Our mouse is laid out differently from `omp`'s. The list `0x000F`, headers
`0x0007`–`0x0009` and `0x6D70` don't exist (open answers status `0x06`, in
both modes and on handles 0–2). Eight files do, `0x6D60`–`0x6D67`:

| File | Magic (bytes) | Contents |
|---|---|---|
| `0x6D60` | `0B B1` | iCUE's own copy of the profile: 3-byte prefix, u32 **BE** uncompressed size, zlib stream, XML inside. Its `<actions>` list is empty: no custom binds saved |
| `0x6D61` | `0B B1` | small record that refers to `0x6D60` |
| `0x6D62`, `0x6D63` | `6E 07` | one action each (10 bytes): `04 00 … 06 00` and `04 01 … 08 00` |
| `0x6D64` | `3D AC` | **bindings list**: two 8-byte entries, `03 01 00 00 62 6D 61 00` and `04 01 00 00 63 6D 21 00` |
| `0x6D65` | `AF 0B` | 17 bytes after the magic: `01 01 01 00 00`, then twelve `01` |
| `0x6D66` | `69 6C` | lighting list, empty |
| `0x6D67` | `3D D4` | settings: DPI 800/1500/3000/6000/9000, sniper 400 |

Interpretation, not confirmed: a bindings entry starts with the 0-based button
index and carries the action file's ID at byte 4. Buttons 3 and 4 (DPI and
Profile switch in our model file) are bound, and `0x6D65` is a key enable map
with 0 for exactly those two, which fits the button order from `olh`. Unknown:
the last two bytes of an entry (`61 00`, `21 00`) and the action file's layout
for a **keystroke**. No file with the `1E F1` header magic was in the range we
scan, so which record makes a profile active is unknown too.

A probe reply can carry stale bytes after a failed or empty probe; only trust
the size when the status is 0 and the read succeeds.

### From `omp`

The rest comes from `omp`,
which read and captured the same mouse as ours (`0x1BE3`, firmware 1.2.21)
plus two relatives. `ckb`, `olh` and `orgb` have no onboard binds for Bragi
mice (`ckb` switches hardware profiles off for every Bragi device,
`device_bragi.c`).

A profile is a small set of linked resources, opened with `0x0D` like any other:

| Resource | Contents |
|---|---|
| `0x000F` | profile list: u16 type, u16 slot count, then one u16 header resource per slot (0 = empty). On `0x1BE3`: `0x0007`, `0x0008`, `0x0009` |
| profile header (`0x0007`…) | bytes `1E F1`, u16 revision at 2, then u16 resource IDs: **bindings list at 6**, settings at 8, lighting list at 12; u16 name length at 30, name from 32 |
| bindings list (`0x6D70` on `0x1BE3`) | lists the per-button entries, `0x6D62`–`0x6D6F`. **Format not documented anywhere we found** |
| settings (`3D D4` magic) | u16 count, then (u16 id, u32 value) entries: DPI stages `0x23`–`0x2C`, sniper `0x2D`/`0x2E`, stage mask `0x1F`, stage colours `0x2F`–`0x34` |
| lighting list (`69 6C` magic) | u16 count, then (u16 flags, u16 layer resource) |

The `0x6Dxx` numbers can differ between mice and profiles: always follow the
IDs in the header, never hard-code them.

How iCUE saves a DPI change on the wired Ironclaw (`omp` capture
`wired-dpi-save.hex`), the pattern to expect for a bind too:

1. Software mode, then delete the settings table (`0x0B`).
2. Open it on handle 1, probe it (size 0), write the whole table
   (`0x06`, then `0x07`), close.
3. Open the profile header, write it back with the revision raised by one, close.

Two resource writes took about 170 ms to be acknowledged, so a write needs a
longer timeout than a GET. `omp` also saved a DPI stage by overwriting the
table in place, without the delete, and it survived a replug.

Differences between models (`omp`):

- `0x1BE3`: resources can be read in hardware mode.
- Ironclaw Wireless `0x1B4C` and Scimitar Elite Wireless SE `0x2B22`: opening
  resources needs software mode (status `0x03` otherwise). The Ironclaw
  refuses `0x000F` altogether; its header is at `0x0007`.

More `omp` facts for `0x1BE3`: property `0x4F` is the active DPI stage
(0-based), `0x06` is lift-off distance (2–4), and setting the poll rate makes
the mouse re-enumerate on USB. Live DPI is lost on a replug; brightness, angle
snap and poll rate are kept. These SETs were accepted in hardware mode, so the
"refused unless software mode" rule above does not hold for this mouse.
Status `0x01` = invalid value, `0x03` = refused or failed.

**Danger:** `omp` once sent a Bragi packet to the Scimitar SE's *keyboard*
interface (MI_03). The mouse restarted with only two interfaces and a flashing
LED until it was power-cycled. Only ever write to the `0xFF42` / usage `0x01`
collection.

## Receivers (Slipstream)

- A receiver is a Bragi device of its own (`target 0x08`). Paired devices are
  addressed as `0x09`, `0x0A`, … on the **same** handle.
- `0x24` lists paired devices; prop `0x36` and notification `0x36` report
  which slots are connected. Each connected slot becomes a device of its own in
  our model, looked up in the device table by its PID (GET `0x12` on that
  target).
- Wireless devices on a USB cable (`…WU` in `olh`) enumerate with their own
  PID and are talked to directly.

## Mice behind a receiver

From `olh` (slipstream, katarproW) and not tried by us.

- The receiver goes into software mode first, then the mouse (target `0x08 + n`).
  On the way out the mouse goes first. Both get heartbeats.
- Events of all paired devices arrive on the receiver's MI_02. Byte 0 is the
  device number n, the rest is as on a wired mouse.
- `xx 01 36` on MI_02 means a device came or went. The app then compares property
  `0x36` with what it knew; it also asks every 10 s in case an event is lost.
- `olh` waits a few seconds before it talks to a mouse that has just connected, so
  discovery tries again for a moment when a connected device doesn't answer.
- In software mode `olh` puts the mouse to sleep itself: when property `0x40`
  passes the limit it sets mode 4. We do that after 15 minutes. A mouse that wakes
  up has lost our settings and is taken over again.
- The Katar PRO Wireless has a receiver of its own with the mouse's product ID;
  the mouse is target `0x09`.
- The tilt "buttons" of the M65 Ultra and Darkstar report as event `09` and need
  their own commands; the app leaves them alone.

## Keyboards

Used by the tray app on keyboards with a cable. From `olh` and `ckb`; not tried on
a real keyboard. Numbers per model are in `data/models`.

- A keyboard is taken over like a mouse: software mode, heartbeat, key map on
  resource `0x02`, events on MI_02.
- **Keys** are numbered by their HID usage (A = 4) up to 101. After that: 102-104 mute
  and volume, 105-112 modifiers (108 and 112 are the Windows keys), 113 brightness,
  114 Windows lock, 122 Fn, 123-126 media, 127 MR, 131-136 G1-G6.
- **Key map:** one byte per key. On most keyboards 1 is normal and 0 only reports an
  event. Newer ones use 57 for a normal key and 63 for a modifier; without the
  lowest bit the key no longer types. The app only clears that bit for bound
  G-keys and for the Windows keys while they are locked.
- **Long writes:** what doesn't fit in the `0x06` packet follows in
  `[target, 0x07, handle, data]` packets. Each is answered.
- **Events:** `payload[1] = 0x02`, then a bit per key, also for keys that work
  normally. `payload[1] = 0x05` is the volume wheel: `payload[4]` is 1 for up and
  255 for down.
- **In software mode** the keyboard no longer does brightness, Windows lock, the
  media keys on the Fn row or the wheel by itself. The app does them.
- **Lights, older:** resource `0x01`, all reds, greens and blues as on mice. `olh`
  writes 137 lights to the K60 RGB PRO and `ckb` 123; we write 123.
- **Lights, newer:** resource `0x22`, `12 00` and then red, green and blue per light.
  The length counts the two bytes as well. `ckb` finds out which one a keyboard
  has by trying `0x01` first; we have it in the model file.
- **Brightness:** property `0x02` (0 to 1000), or `0x44` (0 to 3) on keyboards without it.
- **Behind a receiver** keyboards get their colours in another way (`olh`: K57, K100 AIR,
  K70 CORE TKL): mode 6, then a list of keys per colour written to resource `0x6D61` or
  `0x6D65`. Those numbers are in the range of the onboard files (see Onboard profiles), so
  this seems to store the colours in the keyboard. The app doesn't do that and leaves
  these lights alone.

## Mousepads

MM700 (`olh`, `ckb`): software mode and lights on resource `0x01`, three of them: left,
right, logo. It has no key map. Not tried on a real one.
