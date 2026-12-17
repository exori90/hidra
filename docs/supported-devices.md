# Supported devices

<!-- Written by a test. After changing a device, run
     HIDRA_WRITE_DOCS=1 cargo test -p hidra supported_devices -->

- **Tested:** used with the real device. What isn't confirmed yet is noted below.
- **Should work:** the device speaks a protocol the app has, but nobody has tried
  it with this app. Please expect surprises.
- **Planned:** not supported yet. The app leaves these devices alone.

Wireless devices count both with a cable and through their receiver. Corsair's
wireless keyboards are different: lighting and G-keys need the cable. Logitech
devices say themselves what they can do, so ones that are not listed may work
too. Newer Razer mice are asked whether their buttons can be bound, so that may
work on more than the ones listed with it. SteelSeries mice and mousepads can't say
what they are set to: what you set stays until they lose power. While SteelSeries
GG runs too, the last change wins. The same goes for the programs of ASUS, HyperX
and Wooting. ASUS keyboards, mousepads and stands keep the last colours until they
lose power, too. Firmware updates and pairing are not planned. Cooling, power supplies,
memory and displays are out of scope.

## Tested

| Brand | Kind | Device | What works |
|---|---|---|---|
| Corsair | mouse | Scimitar RGB Elite | buttons, DPI, lighting |
| SteelSeries | headset | Arctis Pro Wireless | battery, sidetone, automatic switch-off, equalizer presets, microphone light, base station screen |

Not confirmed on the tested devices yet:

- **Scimitar RGB Elite:** binds on right, middle and profile switch, the sniper
  button, and which light is which. There is an older version of this mouse with
  another protocol (`1B1C:1B8B`); that one has not been tried.
- **Its sensor settings** (polling rate, lift-off distance, angle snapping): reading them
  works, changing them has not been tried. Other Corsair mice with a cable are asked
  which of these they have.
- **Arctis Pro Wireless:** the headset does what its sidetone, switch-off time and
  microphone light are set to.

## Should work

| Brand | Kind | Device | What works |
|---|---|---|---|
| ASUS | headset stand | ROG Throne | lighting |
| ASUS | headset stand | ROG Throne Qi | lighting |
| ASUS | headset stand | ROG Throne Qi Gundam | lighting |
| ASUS | keyboard | ROG Azoth | lighting |
| ASUS | keyboard | ROG Falchion | lighting |
| ASUS | keyboard | ROG Strix Flare | lighting |
| ASUS | keyboard | ROG Strix Flare COD | lighting |
| ASUS | keyboard | ROG Strix Flare II | lighting |
| ASUS | keyboard | ROG Strix Flare II Animate | lighting |
| ASUS | keyboard | ROG Strix Flare PNK LTD | lighting |
| ASUS | keyboard | ROG Strix Scope | lighting |
| ASUS | keyboard | ROG Strix Scope II | lighting |
| ASUS | keyboard | ROG Strix Scope II 96 RX Wireless | lighting |
| ASUS | keyboard | ROG Strix Scope II 96 Wireless | lighting |
| ASUS | keyboard | ROG Strix Scope II RX | lighting |
| ASUS | keyboard | ROG Strix Scope NX TKL Moonlight White | lighting |
| ASUS | keyboard | ROG Strix Scope NX Wireless Deluxe | lighting |
| ASUS | keyboard | ROG Strix Scope RX | lighting |
| ASUS | keyboard | ROG Strix Scope RX EVA-02 | lighting |
| ASUS | keyboard | ROG Strix Scope RX TKL Wireless Deluxe | lighting |
| ASUS | keyboard | ROG Strix Scope TKL | lighting |
| ASUS | keyboard | ROG Strix Scope TKL PNK LTD | lighting |
| ASUS | keyboard | TUF Gaming K1 | lighting |
| ASUS | keyboard | TUF Gaming K3 | lighting |
| ASUS | keyboard | TUF Gaming K3 Gen II | lighting |
| ASUS | keyboard | TUF Gaming K3 Gen II Miku Edition | lighting |
| ASUS | keyboard | TUF Gaming K5 | lighting |
| ASUS | keyboard | TUF Gaming K7 | lighting |
| ASUS | mouse | ProArt Mouse MD301 | battery |
| ASUS | mouse | ROG Chakram | battery, lighting |
| ASUS | mouse | ROG Chakram Core | lighting |
| ASUS | mouse | ROG Chakram X | battery, lighting |
| ASUS | mouse | ROG Gladius II | lighting |
| ASUS | mouse | ROG Gladius II Core | lighting |
| ASUS | mouse | ROG Gladius II Origin | lighting |
| ASUS | mouse | ROG Gladius II Origin COD | lighting |
| ASUS | mouse | ROG Gladius II Wireless | battery, lighting |
| ASUS | mouse | ROG Gladius III | lighting |
| ASUS | mouse | ROG Gladius III Core | lighting |
| ASUS | mouse | ROG Gladius III Wireless | battery, lighting |
| ASUS | mouse | ROG Gladius III Wireless AimPoint | battery, lighting |
| ASUS | mouse | ROG Gladius III Wireless AimPoint EVA-02 | battery, lighting |
| ASUS | mouse | ROG Harpe Ace Aim Lab Edition | battery, lighting |
| ASUS | mouse | ROG Harpe Ace Extreme | battery, lighting |
| ASUS | mouse | ROG Harpe Ace Mini | battery, lighting |
| ASUS | mouse | ROG Harpe II Ace | battery, lighting |
| ASUS | mouse | ROG Harpe Mini Core | lighting |
| ASUS | mouse | ROG Keris | lighting |
| ASUS | mouse | ROG Keris II Ace | battery, lighting |
| ASUS | mouse | ROG Keris II Origin | battery, lighting |
| ASUS | mouse | ROG Keris II Origin KJP | battery, lighting |
| ASUS | mouse | ROG Keris Wireless | battery, lighting |
| ASUS | mouse | ROG Keris Wireless AimPoint | battery, lighting |
| ASUS | mouse | ROG Keris Wireless EVA | battery, lighting |
| ASUS | mouse | ROG Pugio | lighting |
| ASUS | mouse | ROG Pugio II | battery, lighting |
| ASUS | mouse | ROG Spatha X | battery, lighting |
| ASUS | mouse | ROG Strix Carry | battery |
| ASUS | mouse | ROG Strix Evolve | lighting |
| ASUS | mouse | ROG Strix Impact | lighting |
| ASUS | mouse | ROG Strix Impact II | lighting |
| ASUS | mouse | ROG Strix Impact II Electro Punk | lighting |
| ASUS | mouse | ROG Strix Impact II Gundam | lighting |
| ASUS | mouse | ROG Strix Impact II Moonlight White | lighting |
| ASUS | mouse | ROG Strix Impact II Wireless | battery, lighting |
| ASUS | mouse | ROG Strix Impact III | lighting |
| ASUS | mouse | ROG Strix Impact III Wireless | battery, lighting |
| ASUS | mouse | TUF Gaming M3 | lighting |
| ASUS | mouse | TUF Gaming M3 Gen II | lighting |
| ASUS | mouse | TUF Gaming M4 Wireless | battery |
| ASUS | mouse | TUF Gaming M5 | lighting |
| ASUS | mouse | TX Gaming Mouse | battery |
| ASUS | mouse | TX Gaming Mouse Mini | battery |
| ASUS | mousepad | ROG Balteus | lighting |
| ASUS | mousepad | ROG Balteus Qi | lighting |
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
| Glorious | mouse | Model D 2 Pro | battery |
| Glorious | mouse | Model D 2 Pro 4K/8K | battery |
| Glorious | mouse | Model D Wireless | battery |
| Glorious | mouse | Model D- Wireless | battery |
| Glorious | mouse | Model I 2 Wireless | battery |
| Glorious | mouse | Model O 2 Pro | battery |
| Glorious | mouse | Model O 2 Pro 4K/8K | battery |
| Glorious | mouse | Model O 2 Wireless | battery |
| Glorious | mouse | Model O 3 Wireless | battery |
| Glorious | mouse | Model O Pro | battery |
| Glorious | mouse | Model O Wireless | battery |
| Glorious | mouse | Model O- Wireless | battery |
| Glorious | mouse | Series 2 Pro | battery |
| Glorious | mouse | Series One Pro | battery |
| HyperX | headset | Cloud Alpha 2 Wireless | battery, sidetone |
| HyperX | headset | Cloud Alpha Wireless | battery, sidetone, automatic switch-off |
| HyperX | headset | Cloud Flight | battery |
| HyperX | headset | Cloud II Wireless | battery, automatic switch-off |
| HyperX | headset | Cloud III | sidetone |
| HyperX | headset | Cloud III S Wireless | battery, sidetone, automatic switch-off |
| HyperX | keyboard | Alloy Elite 2 | lighting |
| HyperX | keyboard | Alloy Elite RGB | lighting |
| HyperX | keyboard | Alloy FPS RGB | lighting |
| HyperX | keyboard | Alloy Origins | lighting |
| HyperX | keyboard | Alloy Origins 60 | lighting |
| HyperX | keyboard | Alloy Origins 65 | lighting |
| HyperX | keyboard | Alloy Origins Core | lighting |
| HyperX | keyboard | Eve 1800 | lighting |
| HyperX | keyboard | Origins 2 65 | lighting |
| HyperX | mouse | Pulsefire Core | lighting |
| HyperX | mouse | Pulsefire Dart | lighting |
| HyperX | mouse | Pulsefire FPS Pro | lighting |
| HyperX | mouse | Pulsefire Haste | lighting |
| HyperX | mouse | Pulsefire Raid | lighting |
| HyperX | mouse | Pulsefire Surge | lighting |
| HyperX | mousepad | Fury Ultra | lighting |
| HyperX | mousepad | Pulsefire Mat | lighting |
| HyperX | mousepad | Pulsefire Mat XL | lighting |
| Logitech | headset | G Pro | sidetone |
| Logitech | headset | G Pro X | sidetone |
| Logitech | headset | G Pro X Wireless | sidetone, automatic switch-off, battery |
| Logitech | headset | G431 | sidetone |
| Logitech | headset | G432 | sidetone |
| Logitech | headset | G433 | sidetone |
| Logitech | headset | G533 | sidetone, automatic switch-off, battery |
| Logitech | headset | G535 | sidetone, automatic switch-off, battery |
| Logitech | headset | G633 Artemis Spectrum | G-keys, lighting, sidetone |
| Logitech | headset | G635 | G-keys, lighting, sidetone |
| Logitech | headset | G733 | G-keys, lighting, sidetone, automatic switch-off, battery |
| Logitech | headset | G933 Artemis Spectrum | G-keys, lighting, sidetone, automatic switch-off, battery |
| Logitech | headset | G935 | G-keys, lighting, sidetone, automatic switch-off, battery |
| Logitech | keyboard | Craft | battery |
| Logitech | keyboard | G Pro Keyboard | lighting |
| Logitech | keyboard | G213 Prodigy | lighting |
| Logitech | keyboard | G410 Atlas Spectrum | lighting |
| Logitech | keyboard | G512 | lighting |
| Logitech | keyboard | G513 | lighting |
| Logitech | keyboard | G515 Lightspeed TKL | lighting, battery |
| Logitech | keyboard | G610 Orion | lighting |
| Logitech | keyboard | G810 Orion Spectrum | lighting |
| Logitech | keyboard | G815 | G-keys, lighting |
| Logitech | keyboard | G910 Orion Spark | G-keys, lighting |
| Logitech | keyboard | G915 | G-keys, lighting, battery |
| Logitech | keyboard | G915 TKL | lighting, battery |
| Logitech | keyboard | K375s | battery |
| Logitech | keyboard | K380 | battery |
| Logitech | keyboard | K470 | battery |
| Logitech | keyboard | K780 | battery |
| Logitech | keyboard | K800 | battery |
| Logitech | keyboard | MX Keys | battery |
| Logitech | mouse | G Pro | buttons, DPI, lighting |
| Logitech | mouse | G Pro Hero | buttons, DPI, lighting |
| Logitech | mouse | G Pro Wireless | buttons, DPI, lighting, battery |
| Logitech | mouse | G102 / G203 | buttons, DPI, lighting |
| Logitech | mouse | G302 Daedalus Prime | buttons, DPI |
| Logitech | mouse | G303 Daedalus Apex | buttons, DPI, lighting |
| Logitech | mouse | G303 Shroud Edition | buttons, DPI, battery |
| Logitech | mouse | G305 | buttons, DPI, battery |
| Logitech | mouse | G402 Hyperion Fury | buttons, DPI |
| Logitech | mouse | G403 | buttons, DPI, lighting |
| Logitech | mouse | G403 Hero | buttons, DPI, lighting |
| Logitech | mouse | G403 Wireless | buttons, DPI, lighting, battery |
| Logitech | mouse | G502 Hero | buttons, DPI, lighting |
| Logitech | mouse | G502 Lightspeed | buttons, DPI, lighting, battery |
| Logitech | mouse | G502 Proteus Core | buttons, DPI |
| Logitech | mouse | G502 Proteus Spectrum | buttons, DPI, lighting |
| Logitech | mouse | G502 X | buttons, DPI |
| Logitech | mouse | G502 X Lightspeed | buttons, DPI, battery |
| Logitech | mouse | G502 X Plus | buttons, DPI, lighting, battery |
| Logitech | mouse | G602 | buttons, DPI, battery |
| Logitech | mouse | G603 | buttons, DPI, battery |
| Logitech | mouse | G604 | buttons, DPI, battery |
| Logitech | mouse | G703 | buttons, DPI, lighting, battery |
| Logitech | mouse | G703 Hero | buttons, DPI, lighting, battery |
| Logitech | mouse | G705 | buttons, DPI, lighting, battery |
| Logitech | mouse | G900 Chaos Spectrum | buttons, DPI, lighting, battery |
| Logitech | mouse | G903 | buttons, DPI, lighting, battery |
| Logitech | mouse | G903 Hero | buttons, DPI, lighting, battery |
| Logitech | mouse | M500s | buttons, DPI |
| Logitech | mouse | M585 / M590 | buttons, DPI, battery |
| Logitech | mouse | M720 Triathlon | buttons, DPI, battery |
| Logitech | mouse | MX Anywhere 2 | buttons, DPI, battery |
| Logitech | mouse | MX Anywhere 2S | buttons, DPI, battery |
| Logitech | mouse | MX Anywhere 3 | buttons, DPI, battery |
| Logitech | mouse | MX Anywhere 3S | buttons, DPI, battery |
| Logitech | mouse | MX Ergo | buttons, DPI, battery |
| Logitech | mouse | MX Master | buttons, DPI, battery |
| Logitech | mouse | MX Master 2S | buttons, DPI, battery |
| Logitech | mouse | MX Master 3 | buttons, DPI, battery |
| Logitech | mouse | MX Master 3S | buttons, DPI, battery |
| Logitech | mouse | MX Master 4 | buttons, DPI, battery |
| Logitech | mouse | MX Vertical | buttons, DPI, battery |
| Logitech | mouse | MX518 Legendary | buttons, DPI |
| Logitech | mouse | Pro X Superlight | buttons, DPI, battery |
| Razer | headset | Kraken Kitty Edition | lighting |
| Razer | headset stand | Base Station Chroma | lighting |
| Razer | headset stand | Base Station V2 Chroma | lighting |
| Razer | keyboard | BlackWidow 2019 | lighting |
| Razer | keyboard | BlackWidow Chroma | lighting |
| Razer | keyboard | BlackWidow Chroma (Overwatch) | lighting |
| Razer | keyboard | BlackWidow Chroma Tournament Edition | lighting |
| Razer | keyboard | BlackWidow Chroma V2 | lighting |
| Razer | keyboard | BlackWidow Elite | lighting |
| Razer | keyboard | BlackWidow V3 | lighting |
| Razer | keyboard | BlackWidow V3 Mini HyperSpeed | lighting, battery |
| Razer | keyboard | BlackWidow V3 Pro | lighting, battery |
| Razer | keyboard | BlackWidow V3 Tenkeyless | lighting |
| Razer | keyboard | BlackWidow V4 75% | lighting |
| Razer | keyboard | BlackWidow V4 Low-profile Tenkeyless HyperSpeed | lighting, battery |
| Razer | keyboard | BlackWidow V4 Mini HyperSpeed | battery |
| Razer | keyboard | BlackWidow V4 Pro 75% | lighting |
| Razer | keyboard | BlackWidow V4 Tenkeyless HyperSpeed | lighting, battery |
| Razer | keyboard | BlackWidow V4 X | lighting |
| Razer | keyboard | BlackWidow X Chroma | lighting |
| Razer | keyboard | BlackWidow X Chroma Tournament Edition | lighting |
| Razer | keyboard | Cynosa Chroma | lighting |
| Razer | keyboard | Cynosa Lite | lighting |
| Razer | keyboard | Cynosa V2 | lighting |
| Razer | keyboard | DeathStalker Chroma | lighting |
| Razer | keyboard | DeathStalker V2 | lighting |
| Razer | keyboard | DeathStalker V2 Pro | lighting, battery |
| Razer | keyboard | DeathStalker V2 Pro TKL | lighting, battery |
| Razer | keyboard | Huntsman | lighting |
| Razer | keyboard | Huntsman Elite | lighting |
| Razer | keyboard | Huntsman Mini | lighting |
| Razer | keyboard | Huntsman Mini Analog | lighting |
| Razer | keyboard | Huntsman Tournament Edition | lighting |
| Razer | keyboard | Huntsman V2 | lighting |
| Razer | keyboard | Huntsman V2 Analog | lighting |
| Razer | keyboard | Huntsman V2 Tenkeyless | lighting |
| Razer | keyboard | Huntsman V3 HE Magnetic Mini | lighting |
| Razer | keyboard | Huntsman V3 Pro | lighting |
| Razer | keyboard | Huntsman V3 Pro TKL | lighting |
| Razer | keyboard | Joro | battery |
| Razer | keyboard | Ornata Chroma | lighting |
| Razer | keyboard | Ornata V2 | lighting |
| Razer | keyboard | Ornata V3 | lighting |
| Razer | keyboard | Ornata V3 Tenkeyless | lighting |
| Razer | keyboard | Ornata V3 X | lighting |
| Razer | keyboard | Tartarus Pro | lighting |
| Razer | keyboard | Tartarus V2 | lighting |
| Razer | mouse | Abyssus 2000 | DPI |
| Razer | mouse | Abyssus Elite (D.Va Edition) | DPI, lighting |
| Razer | mouse | Abyssus Essential | DPI, lighting |
| Razer | mouse | Abyssus V2 | DPI |
| Razer | mouse | Atheris | DPI, battery |
| Razer | mouse | Basilisk | DPI, lighting |
| Razer | mouse | Basilisk Essential | DPI, lighting |
| Razer | mouse | Basilisk Mobile | DPI, battery |
| Razer | mouse | Basilisk Ultimate | DPI, lighting, battery |
| Razer | mouse | Basilisk V2 | DPI, lighting |
| Razer | mouse | Basilisk V3 | buttons, DPI, lighting |
| Razer | mouse | Basilisk V3 35K | DPI, lighting |
| Razer | mouse | Basilisk V3 Pro | buttons, DPI, lighting, battery |
| Razer | mouse | Basilisk V3 Pro 35K | DPI, lighting, battery |
| Razer | mouse | Basilisk V3 Pro 35K Phantom Green Edition | DPI, lighting, battery |
| Razer | mouse | Basilisk V3 X HyperSpeed | DPI, lighting, battery |
| Razer | mouse | Basilisk V4 Pro | lighting |
| Razer | mouse | Basilisk X HyperSpeed | DPI, battery |
| Razer | mouse | Cobra | DPI, lighting |
| Razer | mouse | Cobra HyperSpeed | DPI, battery |
| Razer | mouse | Cobra Pro | DPI, lighting, battery |
| Razer | mouse | DeathAdder 2000 | DPI |
| Razer | mouse | DeathAdder 3500 | DPI |
| Razer | mouse | DeathAdder Chroma | DPI |
| Razer | mouse | DeathAdder Elite | DPI, lighting |
| Razer | mouse | DeathAdder Essential | DPI, lighting |
| Razer | mouse | DeathAdder Essential (2021) | DPI, lighting |
| Razer | mouse | DeathAdder Essential (White Edition) | DPI, lighting |
| Razer | mouse | DeathAdder V2 | DPI, lighting |
| Razer | mouse | DeathAdder V2 Lite | DPI |
| Razer | mouse | DeathAdder V2 Mini | DPI, lighting |
| Razer | mouse | DeathAdder V2 Pro | DPI, lighting, battery |
| Razer | mouse | DeathAdder V2 X HyperSpeed | DPI, battery |
| Razer | mouse | DeathAdder V3 | DPI |
| Razer | mouse | DeathAdder V3 HyperSpeed | DPI, battery |
| Razer | mouse | DeathAdder V3 Pro | DPI, battery |
| Razer | mouse | DeathAdder V4 Pro | DPI, battery |
| Razer | mouse | Diamondback Chroma | DPI, lighting |
| Razer | mouse | HyperPolling Wireless Dongle | DPI, battery |
| Razer | mouse | Imperator 2012 | DPI |
| Razer | mouse | Lancehead | DPI, lighting, battery |
| Razer | mouse | Lancehead Tournament Edition | DPI, lighting |
| Razer | mouse | Lancehead Wireless | DPI, lighting, battery |
| Razer | mouse | Mamba | DPI, lighting, battery |
| Razer | mouse | Mamba 2012 | DPI, battery |
| Razer | mouse | Mamba Elite | DPI, lighting |
| Razer | mouse | Mamba Hyperflux | lighting |
| Razer | mouse | Mamba Tournament Edition | DPI, lighting |
| Razer | mouse | Mamba Wireless | DPI, lighting, battery |
| Razer | mouse | Naga 2014 | DPI |
| Razer | mouse | Naga Chroma | DPI, lighting |
| Razer | mouse | Naga Classic | lighting |
| Razer | mouse | Naga Epic | battery |
| Razer | mouse | Naga Epic Chroma | DPI, battery |
| Razer | mouse | Naga Epic Chroma Dock | DPI, battery |
| Razer | mouse | Naga Hex V2 | DPI, lighting |
| Razer | mouse | Naga Left-Handed Edition 2020 | DPI, lighting |
| Razer | mouse | Naga Pro | DPI, lighting, battery |
| Razer | mouse | Naga Pro V3 | lighting |
| Razer | mouse | Naga Trinity | DPI, lighting |
| Razer | mouse | Naga V2 HyperSpeed | DPI, battery |
| Razer | mouse | Naga V2 Pro | DPI, lighting, battery |
| Razer | mouse | Naga X | DPI |
| Razer | mouse | Orochi | DPI |
| Razer | mouse | Orochi 2013 | DPI |
| Razer | mouse | Orochi V2 | DPI, battery |
| Razer | mouse | Orochi V2 2026 | DPI, battery |
| Razer | mouse | Ouroboros | DPI, battery |
| Razer | mouse | Pro Click | DPI, battery |
| Razer | mouse | Pro Click Mini | DPI, battery |
| Razer | mouse | Pro Click V2 | DPI, battery |
| Razer | mouse | Pro Click V2 Vertical Edition | DPI, battery |
| Razer | mouse | Taipan | DPI |
| Razer | mouse | Viper | DPI, lighting |
| Razer | mouse | Viper 8KHz | DPI, lighting |
| Razer | mouse | Viper Mini | DPI, lighting |
| Razer | mouse | Viper Mini Signature Edition | DPI, battery |
| Razer | mouse | Viper Ultimate | DPI, lighting, battery |
| Razer | mouse | Viper V2 Pro | DPI, battery |
| Razer | mouse | Viper V3 HyperSpeed | DPI, battery |
| Razer | mouse | Viper V3 Pro | DPI, battery |
| Razer | mouse | Viper V3 Pro SE | DPI, battery |
| Razer | mouse | Viper V4 Pro | DPI, battery |
| Razer | mousepad | Firefly | lighting |
| Razer | mousepad | Firefly Hyperflux | lighting |
| Razer | mousepad | Firefly V2 | lighting |
| Razer | mousepad | Firefly V2 Pro | lighting |
| Razer | mousepad | Goliathus | lighting |
| Razer | mousepad | Goliathus Chroma 3XL | lighting |
| Razer | mousepad | Goliathus Extended | lighting |
| Razer | mousepad | Strider Chroma | lighting |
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
| SteelSeries | keyboard | Apex 3 | lighting |
| SteelSeries | keyboard | Apex 3 TKL | lighting |
| SteelSeries | keyboard | Apex 5 | lighting |
| SteelSeries | keyboard | Apex 7 | lighting |
| SteelSeries | keyboard | Apex 7 TKL | lighting |
| SteelSeries | keyboard | Apex 9 Mini | lighting |
| SteelSeries | keyboard | Apex 9 TKL | lighting |
| SteelSeries | keyboard | Apex Pro | lighting |
| SteelSeries | keyboard | Apex Pro TKL | lighting |
| SteelSeries | keyboard | Apex Pro TKL (2023) | lighting |
| SteelSeries | keyboard | Apex Pro TKL Gen 3 | lighting |
| SteelSeries | keyboard | Apex Pro TKL Wireless (2023) | lighting |
| SteelSeries | keyboard | Apex Pro TKL Wireless Gen 3 | lighting |
| SteelSeries | mouse | Aerox 3 | DPI, lighting |
| SteelSeries | mouse | Aerox 3 Wireless | DPI, lighting, battery |
| SteelSeries | mouse | Aerox 5 | DPI, lighting |
| SteelSeries | mouse | Aerox 5 Wireless | DPI, lighting, battery |
| SteelSeries | mouse | Aerox 9 Wireless | DPI, lighting, battery |
| SteelSeries | mouse | Kana v2 | DPI |
| SteelSeries | mouse | Kinzu v2 | DPI |
| SteelSeries | mouse | Prime | DPI, lighting |
| SteelSeries | mouse | Prime Mini | DPI, lighting |
| SteelSeries | mouse | Prime Mini Wireless | DPI, lighting, battery |
| SteelSeries | mouse | Prime Wireless | DPI, lighting, battery |
| SteelSeries | mouse | Prime+ | DPI, lighting |
| SteelSeries | mouse | Rival | DPI, lighting |
| SteelSeries | mouse | Rival 100 | DPI, lighting |
| SteelSeries | mouse | Rival 100 PC Bang | DPI |
| SteelSeries | mouse | Rival 105 | DPI, lighting |
| SteelSeries | mouse | Rival 106 | DPI, lighting |
| SteelSeries | mouse | Rival 110 | DPI, lighting |
| SteelSeries | mouse | Rival 3 | DPI, lighting |
| SteelSeries | mouse | Rival 3 Gen 2 | DPI, lighting |
| SteelSeries | mouse | Rival 3 Wireless | DPI, battery |
| SteelSeries | mouse | Rival 3 Wireless Gen 2 | DPI, battery |
| SteelSeries | mouse | Rival 300 | DPI, lighting |
| SteelSeries | mouse | Rival 300S | DPI, lighting |
| SteelSeries | mouse | Rival 310 | DPI |
| SteelSeries | mouse | Rival 500 | DPI |
| SteelSeries | mouse | Rival 600 | DPI |
| SteelSeries | mouse | Rival 650 Wireless | DPI, battery |
| SteelSeries | mouse | Rival 700 | DPI |
| SteelSeries | mouse | Rival 710 | DPI |
| SteelSeries | mouse | Rival 95 | DPI |
| SteelSeries | mouse | Sensei 310 | DPI |
| SteelSeries | mouse | Sensei RAW | DPI |
| SteelSeries | mouse | Sensei TEN | DPI |
| SteelSeries | mousepad | QcK Prism Cloth 3XL | lighting |
| SteelSeries | mousepad | QcK Prism Cloth 4XL | lighting |
| SteelSeries | mousepad | QcK Prism Cloth 5XL | lighting |
| SteelSeries | mousepad | QcK Prism Cloth M | lighting |
| SteelSeries | mousepad | QcK Prism Cloth XL | lighting |
| Wooting | keyboard | Wooting 60HE | lighting |
| Wooting | keyboard | Wooting 60HE v2 | lighting |
| Wooting | keyboard | Wooting 60HE+ | lighting |
| Wooting | keyboard | Wooting 80HE | lighting |
| Wooting | keyboard | Wooting One | lighting |
| Wooting | keyboard | Wooting Two | lighting |
| Wooting | keyboard | Wooting Two HE | lighting |
| Wooting | keyboard | Wooting Two Lekker Edition | lighting |
| Wooting | keyboard | Wooting UwU RGB | lighting |

## Planned

- **ASUS, keyboard:** ROG Claymore
- **ASUS, mouse:** ROG Gladius II Origin PNK LTD
- **Corsair, headset:** HS80 RGB USB
- **Corsair, keyboard:** Clipper Mini PRO 60, Galleon 100 SD, K60 PRO Mono, K63 (non-RGB), K65 LUX, K65 PRO Mini, K65 RGB Mini, K66, K68 (non-RGB), K70 LUX, K70 Rfire (non-RGB), Strafe (non-RGB), Strafe (non-RGB) 2, Vanguard 96, Vanguard 96 PRO
- **Corsair, mouse:** Sabre V3 PRO
- **HyperX, headset:** Cloud Alpha S, Cloud II Wireless (Kingston)
- **Logitech, headset:** Astro A20 X, Astro A50, G522, G735, Pro X 2 Lightspeed, Pro X 3 Lightspeed
- **Logitech, mouse:** G300, G500, G500s, G600, G700, G700s, G9, G9x, M570, M705
- **Razer, headset:** BlackShark V2 Pro, Kraken 7.1 Chroma, Kraken 7.1 V2, Kraken Kitty V2, Kraken Kitty V2 Pro, Kraken Kitty V3 Pro, Kraken Ultimate, Kraken V3, Kraken V3 HyperSense, Kraken V3 X, Kraken V4
- **Razer, keyboard:** Anansi, BlackWidow Essential, BlackWidow Lite, BlackWidow Stealth, BlackWidow Stealth Edition, BlackWidow Tournament Edition 2014, BlackWidow Ultimate 2012, BlackWidow Ultimate 2013, BlackWidow Ultimate 2016, BlackWidow V4, BlackWidow V4 Pro, BlackWidow X Ultimate, Cynosa Chroma Pro, Deathstalker (Essential), Deathstalker Expert, Huntsman Mini (JP), Huntsman V3 HE Magnetic Tenkeyless 8KHz, Huntsman V3 Pro 8KHz, Huntsman V3 Pro Mini, Nostromo, Orbweaver, Orbweaver Chroma, Ornata, Reclusa X Mini 65%, Tartarus, Tartarus Chroma
- **Razer, mouse:** Abyssus 1800, Abyssus 2014, DeathAdder 1800, DeathAdder 2013, DeathAdder 3.5G, DeathAdder 3.5G Black, Naga, Naga 2012, Naga Hex, Naga Hex (Red), Orochi 2011
- **SteelSeries, headset:** Arctis 9, Arctis Nova 3
- **SteelSeries, keyboard:** Apex, Apex 350, Apex M750, Apex Pro Gen 3
- **SteelSeries, mouse:** Rival 5
