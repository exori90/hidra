# Hidra on macOS

**Experimental.** It is built and started on GitHub's Macs for every change, but nobody has
tried it with a real device yet. For macOS 12 and newer, on Apple and Intel Macs.

## Install

Open `hidra-<version>-macos.dmg` from the [releases](https://github.com/exori90/hidra/releases)
and drag Hidra to Applications.

Hidra isn't signed with a paid Apple membership, so macOS stops it the first time:

1. Open Hidra. macOS says that it can't check it. Close that message.
2. Open *System Settings*, *Privacy & Security*, scroll down, and choose *Open Anyway*. The
   button is there for about an hour after step 1.

[Apple explains it here](https://support.apple.com/en-au/102445). Hidra then shows up in the
menu bar. It has no icon in the Dock.

## Permissions

Both are in *System Settings*, *Privacy & Security*:

- **Accessibility:** to press the keys and buttons you choose for your mouse. Hidra asks for
  it when it starts.
- **Input Monitoring:** macOS may ask for it when Hidra opens a mouse or keyboard. Hidra
  only talks to the parts of a device that its brand made for settings.

After an update macOS may forget both, even if the list still shows Hidra as ticked. Remove
Hidra from the list and add it again.

## What is different

- **The Command key** is called `win` in the settings file, as it is the same key on a PC.
- **Buttons per program** go by the name of the app, such as `Safari`.
- **Keys that a Mac doesn't have**, such as Print Screen and F21 to F24, do nothing.
- **Other programs for the same device**, such as iCUE, G HUB or Synapse for Mac: quit them
  first. Hidra leaves a Corsair, Logitech or Razer device alone while it sees them running.
- **Updates:** Hidra tells you about a new version; you install it the same way.

## Files

| | |
|---|---|
| Settings | `~/Library/Application Support/Hidra/config.toml` |
| Log and crash reports | `~/Library/Logs/Hidra` |
| Start at login | `~/Library/LaunchAgents/com.github.exori90.hidra.plist` |

To remove Hidra, switch off *Start at login*, quit it, and put the app in the Trash.

## Build

`cargo build --release`, or `tools/package-macos.sh` for the app. Needs Xcode's command line
tools.
