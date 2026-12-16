# Glorious mice

Evidence, facts only: `mxw` (MIT), `gbm` = GloriousBatteryMonitor (GPL-3.0), `o2` = o2ctl
(MIT), `i2` = glorious-i2-battery (GPL-2.0), `o3` = glorious-model-o3-tools (MIT), `orgb` =
OpenRGB (GPL-2.0); see [sources](../sources.md). We have none of these mice, so nothing here
is observed. All numbers are hexadecimal unless they have a unit.

Only the battery is read. Nothing is ever changed in these mice.

| Mouse | Cable | Receiver | Asked by |
|---|---|---|---|
| Model O, O-, D, D- Wireless (`mxw`) | `258A:2011`, `2013`, `2012`, `2014` | `258A:2022`, `2024`, `2023`, `2025` | `83` |
| Model O Pro, Series One Pro, Series 2 Pro (`gbm`) | `258A:2015`, `2018`, `201D` | `258A:2027`, `2031`, `2039` | `83` |
| Model O 2 Pro, D 2 Pro (`gbm`) | `258A:2019`, `201A` | `258A:2033`, `2034` | `83` |
| the same with 4K/8K (`gbm`) | `258A:201B`, `201C` | `258A:2035`, `2036` | `83` |
| Model O 2 Wireless (`o2`) | `093A:822A` | `093A:822D` | `08`; says it itself |
| Model I 2 Wireless (`i2`) | - | `093A:821D` | says it itself |
| Model O 3 Wireless (`o3`) | `3794:A312` | `3794:A300` | `BB 82` |

- **`83`:** feature report of 64 bytes without a number: `00 00 02 02 00 83`. 50 ms later the same
  report holds the answer: [0] = `A1` there, `A4` asleep, `A0` waking up; [5] = `83`; [6] = 1
  charging (`gbm`); [7] = percent.
- **Says it itself:** input report 6: `FB percent charging`, about every minute while the mouse
  is used. While it charges it says nothing more (`o2`). After ten silent minutes we call it
  asleep.
- **`08`:** feature report 3: `08 FA 14`; the same report then holds `08 14 percent charging`. Only
  with the cable.
- **`BB 82`:** feature report 3: `BB 82`; 110 ms later it holds `BB 82 length`, and for the
  battery that can be swapped and the one inside: state, percent, millivolts in 2 bytes.
  States: 0 not there, 1 charging, 2 discharging, 3 full. An answer can fail to come, so we ask
  three times.

Left out: lights, also those of the mice with a cable. Every command for them in `orgb` and `o2`
changes what is stored in the mouse. An effect would do that many times per second, and the
memory of a mouse wears out. The same goes for DPI and buttons.
