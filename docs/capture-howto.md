# Capturing iCUE's USB traffic (Wireshark + USBPcap)

> **Not part of the workflow any more (2026-12-16).** Gustav won't open or use
> iCUE again for this project, so never ask for a step that needs it. Our app
> has to cover what they need. This page stays as a reference only.

Used to answer protocol questions we can't settle from the reference projects,
first of all: **can iCUE store button binds in the Scimitar RGB Elite (Bragi,
`0x1BE3`) itself?** Captures are how a fact becomes *observed* in our docs.

> **USBPcap is a kernel filter driver.** That's fine as a temporary developer
> tool, but it's exactly the kind of thing our app must never need. Install it
> for a capture session and uninstall it afterwards if you prefer a clean
> system. Our app never depends on it.

## 1. Install

1. Download Wireshark from <https://www.wireshark.org/download.html> (Windows
   x64 installer).
2. In the installer's component list, tick **USBPcap**. It's a separate
   installer that Wireshark launches; accept it.
3. Reboot (USBPcap's filter attaches to USB root hubs at boot).
4. Start Wireshark **as administrator** the first time; the capture interfaces
   are named `USBPcap1`, `USBPcap2`, … (one per root hub).

## 2. Find the mouse and record only it

USBPcap's defaults record **every** device on the root hub, keyboard, security
keys and card readers included. Always restrict it to the mouse's address.

1. List the devices (no admin needed, records nothing):

   ```powershell
   & "C:\Program Files\USBPcap\USBPcapCMD.exe" --extcap-interface "\\.\USBPcap1" --extcap-config
   ```

   The product name isn't shown. The Scimitar is the composite device with a
   mouse, two vendor-defined collections, a keyboard and a consumer control
   under it. Its number is the USB address; it can change after a replug or
   reboot, so list again each time.
2. Record from an **administrator** PowerShell, replacing 13 with the address:

   ```powershell
   & "C:\Program Files\USBPcap\USBPcapCMD.exe" -d "\\.\USBPcap1" --devices 13 --inject-descriptors -o "E:\Repositories\corsair\captures\scimitar-onboard-bind.pcap"
   ```

   Stop with Ctrl+C. Don't pass `-A`.

In the Wireshark GUI the same choice is behind the gear next to `USBPcap1`:
untick both *Capture from all devices connected* and *Capture from newly
connected devices*, then tick only the mouse's address.

## 3. Display filters that matter

| Filter | Shows |
|---|---|
| `usb.device_address == 7` | everything for the mouse (use your address) |
| `usb.device_address == 7 && usb.transfer_type == 0x01` | interrupt transfers: Bragi requests (OUT) and replies/events (IN) |
| `usb.device_address == 7 && usb.setup.bRequest == 0x09` | HID SET_REPORT on the control pipe; Windows uses this when an interface has no interrupt OUT endpoint |
| `usb.endpoint_address.direction == 0` | host → device only |
| `usb.bDescriptorType == 0x22` | HID report descriptors |

Add the payload as a column: right-click the data bytes → *Apply as Column*.
Depending on the Wireshark version the field is `usbhid.data` or
`usb.capdata`.

A Bragi request on the Scimitar looks like `08 02 0f 00 00 …` (GET battery
level) on MI_01's OUT endpoint, with a reply on its IN endpoint. Button events
in software mode arrive on MI_02 with byte 1 = `02`.

## 4. Capture recipe: onboard profiles on the Scimitar

Do one action at a time and write down the wall-clock time of each, so the
packets can be matched to actions.

1. Quit any app of ours. iCUE is meant to be running for this one.
2. Start the capture with the mouse selected as above. Wait 10 s doing nothing
   (baseline: heartbeats, polls).
3. In iCUE, open the Scimitar, find the **onboard memory / device memory**
   section (if there is none, that's the answer: write it down and stop).
4. Set **side button 1** to the keystroke `F13` in the onboard profile and
   save it to the device. Note the time.
5. Wait 10 s. Set **side button 2** to `F14` and save again. Note the time.
   Two saves that differ in both button and key let us tell the two apart.
6. Wait 10 s, stop the capture.
7. Quit iCUE completely (tray icon → Quit, and stop the `iCUE` services or
   end the tasks). Check that the side button now sends `F13` without iCUE.
   Unplug and replug the mouse and check again.
8. Save as `captures/YYYY-MM-DD-scimitar-onboard-bind.pcapng` (*File → Export
   Specified Packets → Displayed only*, with the device filter applied) and
   write a short `captures/YYYY-MM-DD-scimitar-onboard-bind.md` with the times
   and what you did.

What to look for (layout in [bragi.md](protocol/bragi.md#onboard-profiles)):

- Opens (`0x0D`) of a profile header (`0x0007`–`0x0009`), the bindings list it
  points to (`0x6D70` on one unit) and the entries in it (`0x6D62`–`0x6D6F`).
- A delete (`0x0B`) before a rewrite, then `0x06`/`0x07` writes.
- `F13` is HID usage `0x68` and `F14` is `0x69`: look for those bytes in the
  entries, and for what differs between the two saves.
- The header's revision (bytes 2–3) changing at the end of each save.

Other recipes worth running the same way, one capture each: switching DPI
stage in iCUE, changing poll rate, enabling iCUE's *hardware lighting* save,
and (for battery devices) a few minutes idle to see notifications.

## 5. Command-line alternative

`USBPcapCMD.exe` (in the USBPcap install folder) runs without the GUI; started
with no arguments it lists root hubs and devices interactively. Wireshark's
`tshark` can turn a capture into text for diffing:

```powershell
tshark -r captures\file.pcapng -Y "usb.device_address == 7 && usb.transfer_type == 0x01" -T fields -e frame.time_relative -e usb.endpoint_address -e usbhid.data
```

## 6. Privacy and the repo

- Commit only filtered captures of the Corsair device. Never commit a capture
  that includes a keyboard collection unless you typed nothing sensitive.
- Captures can contain the device serial number; that's acceptable for a
  private repo, otherwise mask it.

## 7. Uninstall

*Settings → Apps → Installed apps → USBPcap → Uninstall*, then reboot.
Wireshark itself can stay.
