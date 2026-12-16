# ASUS ROG and TUF devices

Evidence: `orgb` = OpenRGB (GPL-2.0), `ghlp` = G-Helper (GPL-3.0), facts only, see
[sources](../sources.md). We have none of these devices, so nothing here is observed. All
numbers are hexadecimal unless they have a unit.

Everything is ASUS' `0B05`. Commands are output reports of 64 bytes, without a number unless one
is given. Answers start with the same two bytes as the command. `FF AA` means no, and only zeros
mean that the receiver is there but the mouse isn't. Positions count from the command, without
the report number.

## Mice

The table with product IDs, interfaces and zones is `mouse.rs`: `orgb` has the older ones,
`ghlp` most of them.

| Command | |
|---|---|
| `12 07` | battery: percent at [4]; on the Keris, Chakram, Pugio II, Strix Impact II Wireless and Gladius II Wireless 0 to 4 for steps of 25 %. Over 0 at [9]: charging. The Strix Carry has 0 to 4 at [6] (`ghlp`) |
| `12 03 n` | what zone number *n* of the mouse is set to, from [4]: mode, brightness, red, green, blue, direction, random, speed (`ghlp`) |
| `12 03 00` | on older mice: from [4] for all zones mode, brightness, red, green, blue (`ghlp`) |
| `51 28 zone 00` | sets it: mode, brightness, red, green, blue, direction, random, speed (both) |
| `51 29 n 00 first` | up to 5 times red, green, blue: single lights, on the Chakram X and Spatha X (`orgb`) |

- **Zones:** 0 logo, 1 wheel, 2 underglow. **Modes:** 0 one colour, 1 breathing, 2 colour cycle, 3 wave,
  4 reacts to clicks, 5 comet, 6 battery level, `F0` or `FF` off.
- **Brightness** goes up to 100, on older mice up to 4.
- **Stored** is only what is followed by `50 03` (both). We never send that. So we read what the
  zones are set to before the first colour, and set that again at the end. Older mice don't say
  how fast their waves and comets are; we set them to medium. If a mouse gives no answer, our
  last colour stays until it loses power.

**Shared receiver (`ghlp`):** `1ACE`, interface 2. Output report 1: `A0 00 00` is answered with a
list from [4], 4 bytes each, that begin with the product ID of what is paired, low byte first,
and end with 0. The mouse takes the commands above in report 3. The Harpe II Ace has a receiver
of its own with the same report (`1AD0`). Only one mouse can be used at a time.

## Keyboards, mousepads, headset stands (`orgb`)

| Devices | Where | Colours |
|---|---|---|
| Keyboards, see `keyboard.rs` | interface 1, `FF00` | `C0 81 count 00`, then up to 15 times number, red, green, blue |
| TUF K1, K5 | interface 2, `FF00` | the same with 5 zones, all number 0 |
| Balteus, Balteus Qi | `FF06` | report `EE`: `C0 81 00 00`, then 15 times `00`, red, green, blue |
| Throne, Throne Qi | interface 0 | `C0 81 part 00`, then the same; 17 lights below and the logo in two parts |

The numbers of the keys are in `keys.rs`. The Azoth has other numbers for Enter and the key next
to it in Europe. It says which it is: `12 12` is answered with 2 at [3].

These colours are never stored. Nobody has written down how to ask for a keyboard's own effect or
to go back to it, so our last colours stay until it loses power.

Left out:

- **Claymore:** the numbers depend on its country and on the side where its number pad is.
- **Gladius II Origin PNK LTD:** two colours per zone, in another order.
- DPI, polling rate, buttons, switch-off time: `ghlp` stores each change, and we don't write to
  the memory of devices.
- Battery of keyboards; keyboards behind the shared receiver; mice over Bluetooth.
