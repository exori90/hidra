# Wooting keyboards

Evidence: `wsdk` = wooting-rgb-sdk, Wooting's own library (MPL-2.0, facts only), `orgb` =
OpenRGB (GPL-2.0, facts only), see [sources](../sources.md). We have no Wooting keyboard, so
nothing here is observed. All numbers are hexadecimal unless they have a unit.

| Keyboard | Product |
|---|---|
| One, Two, first firmware | `03EB:FF01`, `FF02` |
| One, Two | `31E3:1100`, `1200` |
| Two Lekker Edition, Two HE, Two HE (ARM) | `31E3:1210`, `1220`, `1230` |
| 60HE, 60HE (ARM), 60HE+, 60HE v2 | `31E3:1300`, `1310`, `1320`, `1340` |
| 80HE | `31E3:1400` |
| UwU RGB | `31E3:1510` |

With `31E3` the last digit says which game controller the keyboard pretends to be.

## Commands (`wsdk`)

The collection with usage page `FF55` takes the third version of the protocol (firmware
2.12 and later). Without it, `1337` takes the second, or the first with `03EB`.

A command is a feature report: `id magic DA command p3 p2 p1 p0`. Id and magic are `01 D1` in
the third version and `00 D0` before. The keyboard answers with one or more input reports,
which have to be read.

| Command | |
|---|---|
| `21` | we set the colours from now on; before the first ones |
| `20` | everything back to what the keyboard is set to |
| `0B` | the colours; an output report, without an answer |

Nothing here is stored in the keyboard. The commands that change profiles are not used.

## Colours (`wsdk`)

- **Second version:** `D0 DA 0B`, then 6 rows of 21 colours of 2 bytes, low byte first: 5 bits
  red, 6 green, 5 blue. 256 bytes; a keyboard with reports of 64 bytes gets them in 4.
- **Third version:** the same after `D1 DA 0B`, in output report 5. `orgb` uses 4, so we take
  that one if there is no 5.
- **First version:** for every 24 lights one report of 128 bytes: `D0 DA 0B chip start`, with
  *chip start* = `00 00`, `00 60`, `01 00`, `01 60`, and `02 00` for the Two. Light *i* of the
  24 has red at *i* / 12 × 48 + (*i* / 6 mod 2) × 8 + *i* mod 6, green 16 bytes further and
  blue 32. At the end a CRC-16 (polynomial `1021`, from 0) over the first 127 bytes, counting the
  report number 0, low byte first. Which light is where is in `keyboard.rs`.

`wsdk` also makes dark colours darker in the first version, to look more like on a screen. We
don't.

Left out: how far a key is pressed, actuation points, profiles.
