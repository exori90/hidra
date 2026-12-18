# Hidra

One small app for the mice, keyboards, headsets and mousepads of several brands,
instead of one big program per brand. For Windows 10 and 11,
[Linux](docs/linux.md) and, as an experiment, [macOS](docs/macos.md). Not connected
to any of the brands. **It is a beta:** see [what works](#what-works).

![The Home page: a card for each device with its battery, lights and DPI](docs/images/home.png)

- **Home:** a card for each device, with its battery, lights, DPI and equalizer.
- **Buttons:** keys, shortcuts, media, clicks, texts, programs and macros.
- **Lighting:** effects, a colour for each light or key, or on Windows lights that follow
  your music or the colours on your screen, on all devices together.
- **DPI:** your own steps, and a sniper button.
- **Profiles:** a game or program can have its own buttons, lights, DPI and equalizer. Switch
  yourself with a button or a hotkey, and see for a moment what changed.
- **Share profiles** as files, or take them to another computer.
- **Quick panel:** click the icon next to the clock for the batteries, and to switch the
  profile, equalizer or DPI step.
- **Widget:** a small window that stays on top, where you want it, with batteries, the profile,
  equalizer and DPI. Always, or only when a battery is low, in some profiles, or for a moment
  after a change.
- **Batteries** next to the clock, with two warnings when one runs low, a notice when it
  is full, a graph of the last weeks and how long they will last. Sidetone,
  equalizer presets and more for headsets, polling rate for mice, if the device has them.

No kernel driver, no service, no account. When you quit, buttons, lights and DPI go back to
how they were. SteelSeries mice, mousepads and Apex 3 keyboards, ASUS keyboards, mousepads
and stands, and the HyperX Pulsefire Dart can't do that; unplug those to undo what you set.
Some Razer lights go back to the standard colour cycle instead.

![The buttons of a mouse, with their own actions in one game](docs/images/buttons.png)

![The Widget page: what the small window shows and when](docs/images/widget.png)

![A colour for each key of a keyboard](docs/images/keyboard.png)

## What works

ASUS, Corsair, Glorious, HyperX, Logitech, Razer, SteelSeries and Wooting devices: see the
[list of supported devices](docs/supported-devices.md). **Only the Corsair
Scimitar RGB Elite and the battery of the SteelSeries Arctis Pro Wireless have been tried on the real
thing.** The rest is built from what others found out about these devices, and *should* work.
If you have one, please [say whether it does](https://github.com/exori90/hidra/issues/new?template=device.yml).
That helps a lot.

A brand's own program and Hidra can't both be in charge. While iCUE or Synapse, for
example, is running, Hidra leaves the devices of that brand alone.

## Install

On Linux and macOS: see [Hidra on Linux](docs/linux.md) and [Hidra on macOS](docs/macos.md),
also for what is different there. On Windows:

Run `hidra-setup-<version>.exe` from the
[releases](https://github.com/exori90/hidra/releases). It installs to Program Files, and if you leave the box
ticked, Hidra starts with Windows. A welcome page shows what was found.

Hidra looks for new versions on GitHub a few times a day and offers them in its menu;
*General* in the settings turns that off. That is all it uses the internet for.
Uninstall it in Windows' Settings; your settings file stays.

## Use

Click the mouse icon next to the clock, or *Hidra* in the Start menu. Changes are saved
and applied as you make them; *Undo changes* goes back to how things were when the window
opened. *Add a program* on the Buttons page gives a game its own buttons, starting as a
copy of *All programs*.

Buttons with their own action stop sending their normal input, and the app performs the
action instead. So it has to keep running. To quit, right-click the icon.

The settings are in `%APPDATA%\Hidra\config.toml` (on Linux `~/.config/hidra/config.toml`, on macOS
`~/Library/Application Support/Hidra/config.toml`) and can be edited by hand. The version from before the window last changed it is `config.toml.bak`.

```toml
[[profiles]]
name = "Default"
[profiles.binds]
"Side 1" = "F13"
"Side 2" = "media:play_pause"

[[profiles]]
name = "Game"
apps = ["game.exe"]
dpi = { stages = [800, 1600] }
headset = { equalizer = 1 }

[hotkeys]
"ctrl+alt+p" = "profile:next"
"ctrl+alt+e" = "equalizer:next"

[widget]
on = true
always = false
below = 20
```

A profile uses what is set for all programs unless it has its own. Its buttons are all its own.

Button names are the ones in the window. For Corsair they come from `data/models/`,
Logitech devices name their own, and the ones for Razer are in
`crates/hidra-razer/src/buttons.rs`.

### If something goes wrong

- The log is `%LOCALAPPDATA%\Hidra\hidra.log`.
- If Hidra crashes, it gives your devices back, restarts and tells you. A report is saved in
  `%LOCALAPPDATA%\Hidra\crashes`. It is never sent anywhere; add it to an
  issue if you like. It holds the error, the Windows version and the end of the log, which
  names your devices.

## Build

A plain `cargo build` works, except for sending keys to programs that run as administrator.
To build the installer:

```powershell
.\tools\Publish.ps1
```

It needs the Windows SDK, Inno Setup 6, and SimplySign Desktop connected, because
both programs and the installer are signed. The result is in `target\dist`.
`.\tools\Release.ps1` then puts it on GitHub as a draft, and `.\tools\Release.ps1 -Publish`
makes that public. The notes are in `docs/releases`. The Linux packages come from
`.\tools\Publish-Linux.ps1`, which needs Docker. The Mac app is built on GitHub for every
change; `.\tools\Publish-MacOS.ps1` gets the one of this commit.

The signature isn't decoration. Windows drops the keys an app sends to programs
that run as administrator, such as some games, unless the app has `uiAccess`, and
it gives that only to signed programs in Program Files. The app itself doesn't
run as administrator.

The pictures above are drawn by the window's own test:
`cargo test -p hidra-settings -- --ignored pictures`.

### Probe for Corsair devices

```powershell
cargo run -p corsair-probe -- --raw
```

The probe sends only GET requests. The probe and the app don't touch devices
while iCUE is running.

## Docs

- [Plan, milestones and open questions](docs/plan.md)
- [Architecture](docs/architecture.md)
- [Linux](docs/linux.md)
- [macOS](docs/macos.md)
- Protocol notes: [Bragi](docs/protocol/bragi.md), [NXP](docs/protocol/nxp.md),
  [Logitech](docs/protocol/logitech.md), [Razer](docs/protocol/razer.md),
  [SteelSeries](docs/protocol/steelseries.md), [HyperX](docs/protocol/hyperx.md),
  [Wooting](docs/protocol/wooting.md), [ASUS](docs/protocol/asus.md),
  [Glorious](docs/protocol/glorious.md), [headset legacy](docs/protocol/headset-legacy.md),
  [other families](docs/protocol/other-families.md)
- [Device table](docs/devices.md) (generated by `tools/gen_device_table.py`,
  data in `data/devices.csv`)
- [Capturing iCUE's USB traffic](docs/capture-howto.md)
- [Sources and the no-GPL-code rule](docs/sources.md)

## Regenerating the device tables

`tools/gen_razer_table.py` says what it needs for Razer. For Corsair:

```powershell
python -I tools/gen_device_table.py --fetch $env:TEMP\corsair-refs
```

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you like. What you contribute is under
both, unless you say otherwise. The libraries and fonts in the programs have
[their own licences](LICENSES-THIRD-PARTY.txt), collected by `tools/gen_licenses.py`.
