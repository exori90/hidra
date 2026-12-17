# Sources

Everything in this repository is our own work. The projects below were read to
learn **facts** about USB protocols (command bytes, property numbers,
product IDs, packet sizes). No code, comments or data structures were copied
from them, and none may be: most are GPL or AGPL licensed and this project is
not. We treat the permissively licensed ones the same way.

When a doc states a protocol fact, it names the source with a tag from this
table. "Observed" means we saw it ourselves on real hardware (probe output or a
USB capture kept under `captures/`).

| Tag | Project | License | Commit reviewed | Files that matter |
|---|---|---|---|---|
| `ckb` | [ckb-next](https://github.com/ckb-next/ckb-next) | GPL-2.0 | `e22eaf2` (2026-10-21) | `src/daemon/bragi_proto.h`, `nxp_proto.h`, `usb.h` (PID list, protocol and packet-size macros), `device_bragi.c`, `device.c` (NXP battery) |
| `olh` | [OpenLinkHub](https://github.com/jurkovic-nikola/OpenLinkHub) | GPL-3.0 | `cad8201` (2026-12-11) | `src/devices/devices.go` (PID → module, interface, usage page), `scimitar/` (Bragi mouse, key assignment, heartbeat), `scimitarWU/`, `slipstream/` (receiver, paired devices), `headsetdongle/`, `virtuoso*/`, `hs80*/`, `voidV2*/` |
| `hsc` | [HeadsetControl](https://github.com/Sapd/HeadsetControl) | GPL-3.0 | `34831c9` (2026-12-13) | `lib/devices/corsair_device.hpp` (VOID battery), `corsair_void_rich.hpp`, `corsair_virtuoso_xt.hpp` (report 0x02/0x01 framing), `corsair_void_v2w.hpp`, `steelseries_*.hpp` (Arctis headsets), `protocols/steelseries_protocol.hpp` |
| `orgb` | [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) | GPL-2.0 | `2ed333c` (2026-12-15) | `Controllers/CorsairPeripheralV2Controller/`: lighting and mode only, no binds or onboard profiles; lists the Scimitar `0x1BE3` with 5 LEDs |
| `ckbp` | [ckb-next/corsair-protocol](https://github.com/ckb-next/corsair-protocol) | see repo | `d628c91` (2020-03-13), partly read | ckb-next's own notes on the older NXP protocol; nothing on Bragi found |
| `omp` | [OpenMouse mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol) | AGPL-3.0 | `d2b86af` (2026-12-16) | `captures/corsair-*/README.md` and captures, including the wired Scimitar RGB Elite `0x1BE3` on our firmware (1.2.21); `src/corsair/bragi.ts` for the onboard profile layout |
| `keel` | [keel](https://github.com/twidtwid/keel) | MIT | `08537f6` (2026-12-06) | `docs/PROTOCOLS.md`: onboard key remaps in software mode (keyboards) |
| `cpg` | [cpg-docs](https://github.com/Logitech/cpg-docs), Logitech's own documents | see repo | `f9107a4` (2020-07-02) | HID++ 2.0 and its features |
| `rat` | [libratbag](https://github.com/libratbag/libratbag) | MIT | `f77322f` (2026-12-07) | `src/hidpp20.c`, `src/driver-hidpp20.c`, `data/devices/logitech-*.device` |
| `sol` | [Solaar](https://github.com/pwr-Solaar/Solaar) | GPL-2.0 | `e7304c4` (2026-08-18) | `lib/logitech_receiver/`: receivers, features, device names |
| `cvu` | [cvuchener/hidpp](https://github.com/cvuchener/hidpp) | GPL-3.0 | `474ac10` (2023-05-31) | onboard profile layout |
| `gear` | [opengear](https://github.com/MathisBrProton/opengear) | MIT or Apache-2.0 | `2ae4040` (2026-12-13) | HID++ features |
| `orz` | [openrazer](https://github.com/openrazer/openrazer) | GPL-2.0 | `d2ef627` (2026-12-08) | `driver/`, `daemon/openrazer_daemon/hardware/`: commands, what each product has |
| `rqd` | [razerqdhid](https://github.com/geezmolycos/razerqdhid) | MIT | `4363a88` (2026-01-10) | `docs/*-en.md`: the Basilisk V3, with buttons and profiles |
| `rbr` | [razer-battery-report](https://github.com/xzeldon/razer-battery-report) | MIT | `a2dbf9d` (2026-12-16) | `crates/razer-hid`: which collection answers on Windows |
| `rvl` | [rivalcfg](https://github.com/flozz/rivalcfg) | WTFPL | `189ff05` (2026-11-16) | `rivalcfg/devices/`, `rivalcfg/handlers/`: the commands of SteelSeries mice |
| `wsdk` | [wooting-rgb-sdk](https://github.com/WootingKb/wooting-rgb-sdk), Wooting's own library | MPL-2.0 | `master` on 2026-12-16 | `src/`: commands, layouts and light numbers |
| `ghlp` | [G-Helper](https://github.com/seerge/g-helper) | GPL-3.0 | `ddece35` (2026-12-07) | `app/Peripherals/`: ASUS mice and their receivers |
| `mxw` | [mxw](https://github.com/korkje/mxw) | MIT | `5b517db` | `src/report/`, `src/util/devices.rs`: Glorious mice of the first generation |
| `gbm` | [GloriousBatteryMonitor](https://github.com/AwesomeTy18/GloriousBatteryMonitor) | GPL-3.0 | `e508d73` | `Mice/`: product IDs, charging |
| `o2` | [o2ctl](https://github.com/danexpo/o2ctl) | MIT | `1e58bb4` | `docs/PROTOCOL.md`: the Glorious Model O 2 Wireless |
| `i2` | [glorious-i2-battery](https://github.com/tvollstaedt/glorious-i2-battery) | GPL-2.0 | `1ebd2d5` | `tools/gi2-battery.py` |
| `o3` | [glorious-model-o3-tools](https://github.com/andrewandneil/glorious-model-o3-tools) | MIT | `518282c` | `o3.py`: the Glorious Model O 3 Wireless |
| `uch` | [uchroma](https://github.com/hyperb1iss/uchroma) | LGPL-3.0 | `ab05c7f` (2026-01-24) | `docs/reference/` |
| `asm` | [Arctis-Sound-Manager](https://github.com/loteran/Arctis-Sound-Manager) | GPL-3.0 | read 2026-12-17 | settings of the Arctis Pro Wireless |
| `claw` | clawdseries | none, so facts only | read 2026-12-17 | equalizer presets of the same |
| `cham` | [chameth.com](https://chameth.com) | none, so facts only | read 2026-12-17 | the same headset |

For SteelSeries mice, `orgb` was read too; their keyboards and mousepads are from `orgb` alone. HyperX headsets are from `hsc` (`hyperx_*.hpp`), their other devices from `orgb`. Wooting keyboards are from `wsdk`, with `orgb` for the layouts. ASUS mice are from `ghlp` and `orgb`, their other devices from `orgb`. For Razer, `orgb` gave the lights of each product and the key positions.
For Logitech, `orgb` (lighting, product IDs) and `hsc` (headset battery, sidetone) were read too.

The full commit hashes of the Corsair sources are pinned in `tools/gen_device_table.py` and printed in
the header of `data/devices.csv`.

## Rules for contributors (and for Claude)

1. Read the GPL sources for facts, close them, then write our implementation
   from the docs in this folder. Do not paste or translate their functions.
2. Every new protocol fact in `docs/protocol/` gets a source tag, or "observed"
   with a capture file.
3. Facts that only one source states, or that sources disagree on, are marked
   *unverified* until we observe them.
