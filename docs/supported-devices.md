# Supported devices

<!-- Written by a test. After changing a device, run
     HIDRA_WRITE_DOCS=1 cargo test -p hidra supported_devices -->

- **Tested:** used with the real device. What isn't confirmed yet is noted below.
- **Should work:** the device speaks a protocol the app has, but nobody has tried
  it with this app. Please expect surprises.
- **Planned:** not supported yet. The app leaves these devices alone.

Wireless devices count both with a cable and through their receiver. Wireless
keyboards are different: lighting and G-keys need the cable. Firmware
updates and pairing are not planned. Cooling, power supplies, memory and
displays are out of scope.

## Tested

| Brand | Kind | Device | What works |
|---|---|---|---|
| Corsair | mouse | Scimitar RGB Elite | buttons, DPI, lighting |
| SteelSeries | headset | Arctis Pro Wireless | battery, sidetone, automatic switch-off |

Not confirmed on the tested devices yet:

- **Scimitar RGB Elite:** binds on right, middle and profile switch, the sniper
  button, and which light is which. There is an older version of this mouse with
  another protocol (`1B1C:1B8B`); that one has not been tried.
- **Arctis Pro Wireless:** sidetone and automatic switch-off.

## Should work

| Brand | Kind | Device | What works |
|---|---|---|---|
| Corsair | headset | HS80 MAX V2 Wireless | battery |
| Corsair | headset | HS80 MAX Wireless | battery |
| Corsair | headset | HS80 RGB Wireless | battery |
| Corsair | headset | VOID (family) | battery |
| Corsair | headset | VOID Elite Wireless | battery |
| Corsair | headset | VOID MAX Wireless V2 | battery |
| Corsair | headset | VOID Wireless V2 | battery |
| Corsair | headset | Virtuoso | battery |
| Corsair | headset | Virtuoso MAX Wireless | battery |
| Corsair | headset | Virtuoso RGB Wireless XT | battery |
| Corsair | headset | Virtuoso SE | battery |
| Corsair | headset stand | ST100 | lighting |
| Corsair | keyboard | K100 | G-keys, lighting |
| Corsair | keyboard | K100 AIR | G-keys, lighting, battery |
| Corsair | keyboard | K55 Core RGB | lighting |
| Corsair | keyboard | K55 Core TKL RGB | lighting |
| Corsair | keyboard | K55 PRO RGB | G-keys, lighting |
| Corsair | keyboard | K55 RGB | G-keys, lighting |
| Corsair | keyboard | K55 RGB PRO XT | G-keys, lighting |
| Corsair | keyboard | K57 RGB Wireless | G-keys, lighting, battery |
| Corsair | keyboard | K60 PRO RGB SE | lighting |
| Corsair | keyboard | K60 PRO TKL | lighting |
| Corsair | keyboard | K60 RGB PRO | lighting |
| Corsair | keyboard | K60 RGB PRO LP | lighting |
| Corsair | keyboard | K63 (non-RGB) Wireless | battery |
| Corsair | keyboard | K65 Plus Wireless | battery |
| Corsair | keyboard | K65 RGB | lighting |
| Corsair | keyboard | K65 RGB Rapidfire | lighting |
| Corsair | keyboard | K68 RGB | lighting |
| Corsair | keyboard | K70 Core RGB | lighting |
| Corsair | keyboard | K70 Core TKL | lighting |
| Corsair | keyboard | K70 Core TKL Wireless | battery |
| Corsair | keyboard | K70 LUX RGB | lighting |
| Corsair | keyboard | K70 MAX | lighting |
| Corsair | keyboard | K70 PPO Mini | battery |
| Corsair | keyboard | K70 PRO | lighting |
| Corsair | keyboard | K70 PRO TKL | lighting |
| Corsair | keyboard | K70 RGB | lighting |
| Corsair | keyboard | K70 RGB MK2 | lighting |
| Corsair | keyboard | K70 RGB Rapidfire | lighting |
| Corsair | keyboard | K70 RGB TKL | lighting |
| Corsair | keyboard | K70 RGB TKL CS | lighting |
| Corsair | keyboard | K95 | G-keys, lighting |
| Corsair | keyboard | K95 Platinum | G-keys, lighting |
| Corsair | keyboard | K95 Platinum XT | G-keys, lighting |
| Corsair | keyboard | MAKR 75 | battery |
| Corsair | keyboard | Strafe RGB | lighting |
| Corsair | keyboard | Strafe RGB MK2 | lighting |
| Corsair | keyboard | Vanguard 96 Wireless | battery |
| Corsair | keyboard | Vanguard 99 AIR | battery |
| Corsair | mouse | Dark Core | battery |
| Corsair | mouse | Dark Core RGB PRO | buttons, DPI, lighting, battery |
| Corsair | mouse | Dark Core RGB PRO SE | buttons, DPI, lighting, battery |
| Corsair | mouse | Dark Core RGB SE | battery |
| Corsair | mouse | Darkstar RGB Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | Glaive RGB | buttons, DPI, lighting |
| Corsair | mouse | Glaive RGB PRO | buttons, DPI, lighting |
| Corsair | mouse | Harpoon | buttons, DPI, lighting |
| Corsair | mouse | Harpoon RGB PRO | buttons, DPI, lighting |
| Corsair | mouse | Harpoon V2 | buttons, DPI, lighting, battery |
| Corsair | mouse | Harpoon Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | Ironclaw RGB | buttons, DPI, lighting |
| Corsair | mouse | Ironclaw RGB Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | Ironclaw Wireless SE | buttons, DPI, lighting, battery |
| Corsair | mouse | Katar | buttons, DPI, lighting |
| Corsair | mouse | Katar PRO | buttons, DPI, lighting |
| Corsair | mouse | Katar PRO Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | Katar PRO XT | buttons, DPI, lighting |
| Corsair | mouse | M55 | buttons, DPI |
| Corsair | mouse | M55 RGB PRO | buttons, DPI, lighting |
| Corsair | mouse | M55 Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | M65 | buttons, DPI, lighting |
| Corsair | mouse | M65 PRO RGB | buttons, DPI, lighting |
| Corsair | mouse | M65 RGB Elite | buttons, DPI, lighting |
| Corsair | mouse | M65 RGB Ultra | buttons, DPI, lighting |
| Corsair | mouse | M65 RGB Ultra Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | M75 | buttons, DPI, lighting |
| Corsair | mouse | M75 AIR Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | M75 Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | Nightsabre Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | Nightsword RGB | buttons, DPI, lighting |
| Corsair | mouse | Nightsword V2 | buttons, DPI, lighting, battery |
| Corsair | mouse | Sabre L | buttons, DPI, lighting |
| Corsair | mouse | Sabre N | buttons, DPI, lighting |
| Corsair | mouse | Sabre O | buttons, DPI, lighting |
| Corsair | mouse | Sabre O2 | buttons, DPI, lighting |
| Corsair | mouse | Sabre PRO CS | buttons, DPI, lighting |
| Corsair | mouse | Sabre RGB PRO | buttons, DPI, lighting |
| Corsair | mouse | Sabre RGB PRO Wireless | buttons, DPI, lighting, battery |
| Corsair | mouse | Sabre V2 PRO | battery |
| Corsair | mouse | Sabre V2 PRO CF | battery |
| Corsair | mouse | Sabre V2 PRO MG | battery |
| Corsair | mouse | Scimitar Elite Wireless SE | buttons, DPI, lighting, battery |
| Corsair | mouse | Scimitar PRO RGB | buttons, DPI, lighting |
| Corsair | mouse | Scimitar RGB | buttons, DPI, lighting |
| Corsair | mouse | Scimitar RGB Elite Wireless | buttons, DPI, lighting, battery |
| Corsair | mousepad | MM700 3XL RGB | lighting |
| Corsair | mousepad | MM700 RGB | lighting |
| Corsair | mousepad | MM800 RGB Polaris | lighting |
| SteelSeries | headset | Arctis 1 Wireless | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis 7 | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis 7+ | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis 7P | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis 7X | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis GameBuds | battery |
| SteelSeries | headset | Arctis Nova 3P Wireless | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Nova 3X Wireless | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Nova 5 | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Nova 5X | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Nova 7 | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Nova 7 Gen 2 | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Nova 7P | battery, automatic switch-off |
| SteelSeries | headset | Arctis Nova 7X | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Nova Pro Omni | battery, sidetone |
| SteelSeries | headset | Arctis Nova Pro Wireless | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Pro (2019) | battery, sidetone, automatic switch-off |
| SteelSeries | headset | Arctis Pro GameDAC | battery, sidetone, automatic switch-off |

## Planned

- **Corsair, headset:** HS80 RGB USB
- **Corsair, keyboard:** Clipper Mini PRO 60, Galleon 100 SD, K60 PRO Mono, K63 (non-RGB), K65 LUX, K65 PRO Mini, K65 RGB Mini, K66, K68 (non-RGB), K70 LUX, K70 Rfire (non-RGB), Strafe (non-RGB), Strafe (non-RGB) 2, Vanguard 96, Vanguard 96 PRO
- **Corsair, mouse:** Sabre V3 PRO
- **SteelSeries, headset:** Arctis 9, Arctis Nova 3
