"""Try Hidra on Linux with a simulated mouse, a Corsair Scimitar RGB Elite.

    sudo python3 -I tools/simulate_mouse.py <folder with the hidra program>

Makes the mouse with the kernel's uhid, starts Hidra with a bind for a side button,
presses that button, reads the keys that come out, and checks that quitting gives the
mouse back. Needs root, uhid, uinput, a D-Bus session (dbus-run-session), and a
desktop (xvfb-run) with openbox, xterm and xdotool, to try a program with its own profile. It uses
a settings folder of its own. The answers are those of docs/protocol/bragi.md.
"""

import glob
import os
import select
import struct
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

VID, PID = 0x1B1C, 0x1BE3
BUTTONS = 17
DPI, SIDE_1, SIDE_2 = 3, 5, 6
LEFT_CTRL, Z, LEFT_SHIFT, A, B = 29, 44, 42, 30, 48
# From linux/uhid.h.
DESTROY, OUTPUT, GET_REPORT, GET_REPORT_REPLY, CREATE2, INPUT2, SET_REPORT, SET_REPORT_REPLY = 1, 6, 9, 10, 11, 12, 13, 14


def descriptor(usage, size_in, size_out):
    """A vendor collection without report numbers."""
    d = bytes([0x06, 0x42, 0xFF, 0x09, usage, 0xA1, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08])
    d += bytes([0x95, size_in, 0x09, 0x01, 0x81, 0x02])
    if size_out:
        d += bytes([0x95, size_out, 0x09, 0x02, 0x91, 0x02])
    return d + b"\xC0"


class Interface:
    def __init__(self, number, desc, size, on_output=None):
        self.size, self.on_output = size, on_output
        self.fd = os.open("/dev/uhid", os.O_RDWR | os.O_CLOEXEC)
        head = struct.pack("<128s64s64sHHIIII", b"Corsair SCIMITAR RGB ELITE", b"simulated/input%d" % number, b"SIMULATED", len(desc), 3, VID, PID, 0x111, 0)
        os.write(self.fd, struct.pack("<I", CREATE2) + head + desc.ljust(4096, b"\0"))
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                event = os.read(self.fd, 4400)
            except OSError:
                return
            kind, = struct.unpack_from("<I", event)
            if kind == OUTPUT and self.on_output:
                size, = struct.unpack_from("<H", event, 4 + 4096)
                # Some kernels leave the report number in, which is 0 here.
                self.on_output(event[4:4 + size][-self.size:])
            elif kind in (GET_REPORT, SET_REPORT):
                number, = struct.unpack_from("<I", event, 4)
                reply = GET_REPORT_REPLY if kind == GET_REPORT else SET_REPORT_REPLY
                os.write(self.fd, struct.pack("<IIH", reply, number, 5).ljust(4 + 4 + 2 + 2 + 4096, b"\0"))

    def send(self, data):
        os.write(self.fd, struct.pack("<IH", INPUT2, self.size) + data.ljust(self.size, b"\0"))

    def remove(self):
        os.write(self.fd, struct.pack("<I", DESTROY))


class Mouse:
    def __init__(self):
        self.mode, self.keys, self.open, self.colours = 1, [1] * BUTTONS, {}, None
        self.values = {0x01: 4, 0x02: 1000, 0x11: VID, 0x12: PID, 0x13: 0x00150201, 0x21: 1600, 0x22: 1600}
        self.before = dict(self.values)
        self.commands = Interface(1, descriptor(1, 128, 128), 128, self.answer)
        self.events = Interface(2, descriptor(2, 64, 0), 64)

    def answer(self, p):
        command, status, value = p[1], 0, b""
        prop, = struct.unpack_from("<H", p, 2)
        if command == 0x02:
            known = self.mode if prop == 3 else self.values.get(prop)
            status, value = (5, b"") if known is None else (0, struct.pack("<I", known))
        elif command == 0x01 and prop == 3:
            self.mode = p[4]
        elif self.mode != 2 and command != 0x12:
            status = 9
        elif command == 0x01:
            self.values[prop], = struct.unpack_from("<H", p, 4)
        elif command == 0x0D:
            self.open[p[2]] = p[3]
        elif command == 0x05:
            self.open.pop(p[3], None)
        elif command == 0x06:
            data = p[7:7 + struct.unpack_from("<H", p, 3)[0]]
            if self.open.get(p[2]) == 2:
                self.keys = list(data)
            elif self.open.get(p[2]) == 1:
                self.colours = bytes(data)
        elif command != 0x12:
            print(f"FAILED: a command this mouse should never get: {p[:8].hex(' ')}", flush=True)
            os._exit(1)
        self.commands.send(bytes([0, command, status]) + value)

    def press(self, bits):
        self.events.send(struct.pack("<BBI", 0, 2, bits))


def until(what, check, seconds=20):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if result := check():
            print(f"ok: {what}", flush=True)
            return result
        time.sleep(0.05)
    sys.exit(f"FAILED: {what}")


def keyboard():
    """The event file of the keyboard Hidra makes."""
    for name in glob.glob("/sys/class/input/event*/device/name"):
        if "hidra" in (text := Path(name).read_text().lower()) and "keyboard" in text:
            return "/dev/input/" + name.split("/")[4]


def keys(fd, count):
    out, end = [], time.monotonic() + 5
    while len(out) < count and time.monotonic() < end:
        if select.select([fd], [], [], 0.2)[0]:
            for _, _, kind, code, value in struct.iter_unpack("<qqHHi", os.read(fd, 24 * 64)):
                if kind == 1:
                    out.append((code, value))
    return out


def widget(env):
    """The window of the widget: its id and where it is, if it shows."""
    found = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "^Hidra widget$"], env=env, capture_output=True, text=True, timeout=20).stdout.split()
    if not found:
        return None
    out = subprocess.run(["xdotool", "getwindowgeometry", "--shell", found[0]], env=env, capture_output=True, text=True, timeout=20).stdout
    at = dict(line.split("=") for line in out.split() if "=" in line)
    return tuple(int(at[k]) for k in ("X", "Y", "WIDTH", "HEIGHT")) if "HEIGHT" in at else None


def drag(env, start, by):
    """Move the mouse with its button held, as a person would."""
    steps = [["mousemove", *start], ["mousedown", 1]] + [["mousemove_relative", "--", *by]] * 5 + [["mouseup", 1]]
    for step in steps:
        subprocess.run(["xdotool", *map(str, step)], env=env, check=True, timeout=20)
        time.sleep(0.2)


def main():
    program = Path(sys.argv[1]).resolve() / "hidra"
    home = tempfile.mkdtemp()
    os.makedirs(f"{home}/.config/hidra")
    Path(f"{home}/.config/hidra/config.toml").write_text(
        'welcomed = true\ncheck_updates = false\n[lighting]\neffect = "static"\ncolor = "#0000ff"\n[[profiles]]\nname = "Default"\n[profiles.binds]\n"Side 1" = "ctrl+z"\n'
        '[[profiles]]\nname = "Terminal"\napps = ["xterm"]\n[profiles.lighting]\neffect = "static"\ncolor = "#ff0000"\n[profiles.binds]\n"Side 1" = "text:aB"\n"Side 2" = "profile:Music"\n'
        '[[profiles]]\nname = "Music"\n[profiles.lighting]\neffect = "static"\ncolor = "#00ff00"\n[hotkeys]\n"ctrl+alt+p" = "profile:next"\n[widget]\non = true\nalways = false\nbelow = 0\nswitched = true\nseconds = 8\n'
    )
    run = f"{home}/run"
    os.mkdir(run, 0o700)
    env = {k: v for k, v in os.environ.items() if not k.startswith("XDG_")} | {"HOME": home, "XDG_RUNTIME_DIR": run}
    mouse = Mouse()
    time.sleep(1)
    others = [subprocess.Popen(["openbox"], env=env)]
    time.sleep(1)
    app = subprocess.Popen([program, "--background"], env=env)
    try:
        until("the mouse is taken over", lambda: mouse.mode == 2)
        # Hidra does the DPI steps too.
        until("we get the side and DPI buttons and no others", lambda: mouse.keys == [int(i not in (DPI, SIDE_1)) for i in range(BUTTONS)])
        until("all five lights are blue", lambda: mouse.colours == bytes(10) + b"\xFF" * 5)
        fd = os.open(until("there is a keyboard to press keys on", keyboard), os.O_RDONLY)
        time.sleep(5)
        looks = sum(Path(f).read_text().count("Corsair devices") for f in glob.glob(f"{home}/.local/state/hidra/*.log"))
        until(f"devices are looked for at the start only: {looks}", lambda: looks <= 2, 0.1)
        mouse.press(1 << SIDE_1)
        down = keys(fd, 2)
        mouse.press(0)
        up = keys(fd, 2)
        until(f"Ctrl+Z comes out: {down} {up}", lambda: (down, up) == ([(LEFT_CTRL, 1), (Z, 1)], [(Z, 0), (LEFT_CTRL, 0)]), 0.1)
        others.append(subprocess.Popen(["xterm"], env=env))
        time.sleep(3)
        mouse.press(1 << SIDE_1)
        text = keys(fd, 6)
        mouse.press(0)
        until(f"with xterm in front, its own text comes out: {text}", lambda: text == [(A, 1), (A, 0), (LEFT_SHIFT, 1), (B, 1), (B, 0), (LEFT_SHIFT, 0)], 0.1)
        until("and its own lights are red", lambda: mouse.colours == b"\xFF" * 5 + bytes(10))
        mouse.press(1 << SIDE_2)
        until("a button switches to a profile with green lights", lambda: mouse.colours == bytes(5) + b"\xFF" * 5 + bytes(5))
        mouse.press(0)
        x, y, w, h = until("the widget shows the switch", lambda: widget(env))
        if len(sys.argv) > 2:
            time.sleep(1)
            subprocess.run(["import", "-window", "root", sys.argv[2]], env=env, timeout=20)
        drag(env, (x + w // 2, y + h // 2), (-40, -30))
        moved = until(f"it can be dragged from {x}, {y}", lambda: (now := widget(env)) and now[0] < x - 100 and now[1] < y - 80 and now, 5)
        kept = until("its place is kept", lambda: "".join(Path(f).read_text() for f in glob.glob(f"{home}/.local/state/hidra/widget-place.toml")), 5)
        print(f"dragged to {moved}: {kept.split()}", flush=True)
        until("a click on it changes no profile", lambda: mouse.colours == bytes(5) + b"\xFF" * 5 + bytes(5), 0.1)
        until("it goes by itself", lambda: not widget(env), 15)
        subprocess.run(["xdotool", "key", "ctrl+alt+p"], env=env, check=True, timeout=20)
        until("a hotkey goes on to the first profile", lambda: mouse.colours == bytes(10) + b"\xFF" * 5)
        subprocess.run([program, "--quit"], env=env, check=True, timeout=20)
        app.wait(20)
        until("the mouse is as it was", lambda: mouse.mode == 1 and mouse.keys == [1] * BUTTONS and mouse.values == mouse.before and not mouse.open, 1)
    finally:
        app.kill()
        for other in others:
            other.kill()
        for log in glob.glob(f"{home}/.local/state/hidra/*.log"):
            print(Path(log).read_text())
        mouse.commands.remove()
        mouse.events.remove()


main()
