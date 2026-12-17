# Hidra on Linux

Everything the Windows version does, for 64-bit PCs with a system from 2022 or newer
(glibc 2.35: Ubuntu 22.04, Debian 12, Fedora 36 and later).
**Nobody has tried it on a real computer yet**, only with a simulated mouse and desktop.

## Install

From the [releases](https://github.com/exori90/hidra/releases):

- **Ubuntu, Debian, Mint, Pop!_OS:** `sudo apt install ./hidra_<version>_amd64.deb`
- **Others:** unpack `hidra-<version>-linux-x86_64.tar.gz` and run `sudo ./install.sh` in it.
  `sudo ./install.sh remove` takes it away again.

Then start *Hidra* from the menu. Hidra tells you about new versions; you install them the
same way, then quit Hidra and start it again.

## Access to devices

Linux keeps programs from talking to devices directly unless a rule allows it. The package
comes with [those rules](../packaging/linux/70-hidra.rules). They let the person who is
logged in at the computer use devices of the brands Hidra knows, and make the virtual
keyboard and mouse that press the keys for your buttons. Hidra itself never runs as root.

That access is for every program you run, not just for Hidra. A program could
press keys for you through it. OpenRGB, Solaar and Steam come with similar rules.

If Hidra still says that Linux doesn't let it use something:

1. Unplug the device and plug it in again.
2. Log out and in, or restart.
3. See whether `/usr/lib/udev/rules.d/70-hidra.rules` is there (`/etc/udev/rules.d` if you
   used `install.sh`).

The rules need systemd-logind or elogind. They don't work for somebody who is logged in
over SSH only.

## What is different

- **GNOME** shows no tray icons without the
  [AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/);
  Ubuntu has it already. Without it, start Hidra again to get to the settings, and
  use `hidra --quit` to quit.
- **Buttons per program** go by the program in front. On Wayland, Hidra can only see that for
  programs that run through XWayland, as most games do. For the others the buttons of *All
  programs* apply.
- **Hotkeys** need X11, and Ctrl + Alt + F1 to F12 belong to the system. On Wayland they only work while a program that runs through XWayland
  is in front; switch with a mouse button instead.
- **Texts and shortcuts** go by your keyboard layout as X11 or XWayland knows it. Characters
  that aren't on your layout are left out.
- **Other programs for the same device**, such as OpenRazer, Solaar, logiops, ckb-next and
  OpenLinkHub: while one of them runs, Hidra leaves the devices of that brand alone.

## Files

| | |
|---|---|
| Settings | `~/.config/hidra/config.toml` |
| Log and crash reports | `~/.local/state/hidra` |
| Start at login | `~/.config/autostart/hidra.desktop` |

## Build

`sudo apt install gcc pkg-config libudev-dev`, then `cargo build --release`. The packages
are made by `tools/package-linux.sh`, or on Windows by `tools\Publish-Linux.ps1` with Docker.
`tools/simulate_mouse.py` tries the result with a simulated mouse; GitHub does that for every
change.
