#!/usr/bin/env python3
"""Generate the Razer tables (data/razer.csv and data/razer-keys.tsv).

Like tools/gen_device_table.py this only collects *facts* (product IDs, names,
the number of lights, constants a device expects) from GPL projects. No code
from them is copied into this repository.

  openrazer  (GPL-2.0)  driver/*.h, driver/*.c, daemon/openrazer_daemon/hardware
  OpenRGB    (GPL-2.0)  Controllers/RazerController, KeyboardLayoutManager,
                        RGBController

Usage (stdlib only, Python 3.10+), with clones at the commits below:

    python -I tools/gen_razer_table.py --openrazer DIR --openrgb DIR

Columns of razer.csv:
  id         transaction ID for everything but lighting
  wait_ms    how long the device needs before it has an answer
  dpi_max    highest DPI; empty if the app can't set it
  lights     extended | standard | linear: which commands set the lights
  light_id   transaction ID for lighting
  led        the zone that stands for the whole device in effects
  zones      name:lights, in the order of the lights
  layout     in razer-keys.tsv: the keys of one row of lights per line, with
             nothing where there is no light or no key
  interface, usage_page, usage: the collection that takes the commands
"""

from __future__ import annotations

import argparse
import csv
import re
import subprocess
from pathlib import Path

PINS = {"openrazer": "d2ef6275b0a4b8accc30df10993dd0c2ed7f26dd", "openrgb": "2ed333ce29dc0b0b99ee94efbf544925e4e49a12"}
DATA = Path(__file__).resolve().parent.parent / "data"

KINDS = {"KEYBOARD": "keyboard", "KEYPAD": "keyboard", "MOUSE": "mouse", "MOUSEMAT": "mousepad", "HEADSET": "headset", "HEADSET_STAND": "stand"}
MATRIX = {"EXTENDED": "extended", "STANDARD": "standard", "LINEAR": "linear"}

# OpenRGB's key names -> ours in data/keys.toml. The rest only differ in "Key: ".
KEYS = {
    "Escape": "Esc", "Print Screen": "PrtSc", "Scroll Lock": "ScrLk", "Pause/Break": "Pause", "Insert": "Ins",
    "Page Up": "PgUp", "Delete": "Del", "Page Down": "PgDn", "\\ (ANSI)": "\\", "\\ (ISO)": "< >", "Enter (ISO)": "Enter",
    "Up Arrow": "Up", "Down Arrow": "Down", "Left Arrow": "Left", "Right Arrow": "Right", "Left Control": "Left Ctrl",
    "Right Control": "Right Ctrl", "Left Windows": "Left Win", "Right Windows": "Right Win", "Right Fn": "Right Win",
    "Media Play/Pause": "Play", "Media Previous": "Prev", "Media Next": "Next", "Media Stop": "Stop", "Media Mute": "Mute",
    "Media Volume -": "Vol -", "Media Volume +": "Vol +", "Windows Lock": "Win Lock",
}


def show(repo: Path, path: str) -> str:
    """A file of the checked-out commit, also one a sparse checkout left out."""
    return subprocess.run(["git", "-C", str(repo), "show", f"HEAD:{path}"], check=True, capture_output=True).stdout.decode("utf-8", "replace")


def function(text: str, name: str) -> str:
    return re.search(rf"^static [^\n]*\b{name}\(.*?^}}", text, re.S | re.M)[0]


def cases(body: str, value: str) -> dict[str, str]:
    """`case A: case B: ... value ...;` -> {A: value, B: value}"""
    out, names, fresh = {}, [], True
    for line in body.splitlines():
        if m := re.match(r"\s*case (\w+):", line):
            names = names + [m[1]] if fresh else [m[1]]
            fresh = True
            continue
        fresh = fresh and not line.strip()
        if m := re.search(value, line):
            out.update({n: m[1] for n in names})
        if re.match(r"\s*default:", line):
            names = []
    return out


def openrazer(repo: Path) -> dict[int, dict]:
    rows: dict[int, dict] = {}
    highest, battery_powered = {}, set()
    hardware = "daemon/openrazer_daemon/hardware"
    for module in ("mouse", "keyboards"):
        classes = {}
        for m in re.finditer(r"^class (\w+)\((\w+)\):(.*?)(?=^class |\Z)", show(repo, f"{hardware}/{module}.py"), re.S | re.M):
            name, base, body = m.groups()
            c = dict(classes.get(base, {}))
            if d := re.search(r"^    DPI_MAX = (\d+)", body, re.M):
                c["dpi"] = int(d[1])
            if m := re.search(r"^    METHODS = (.*?)(?=^    \S|^\S|\Z)", body, re.S | re.M):
                named = [n for other in re.findall(r"(\w+)\.METHODS", m[1]) for n in classes[other].get("methods", [])]
                c["methods"] = named + re.findall(r"'(\w+)'", m[1])
            if p := re.search(r"^    USB_PID = (0x\w+)", body, re.M):
                c["pid"] = int(p[1], 16)
            classes[name] = c
            if "pid" in c:
                highest[c["pid"]] = c.get("dpi")
                if "get_battery" in c.get("methods", []):
                    battery_powered.add(c["pid"])
    for driver, kind in (("razermouse", "mouse"), ("razerkbd", "keyboard")):
        pids = {m[1]: int(m[2], 16) for m in re.finditer(r"#define (USB_DEVICE_ID_\w+)\s+(0x\w+)", show(repo, f"driver/{driver}_driver.h"))}
        text = show(repo, f"driver/{driver}_driver.c")
        names = cases(function(text, "razer_attr_read_device_type"), r'device_type = "([^"]+)"')
        battery = cases(function(text, "razer_attr_read_charge_level"), r"transaction_id\.id = (\w+)")
        status = cases(function(text, "razer_attr_read_charge_status"), r"transaction_id\.id = (\w+)")
        dpi, waits, small = {}, {}, set()
        if kind == "mouse":
            body = function(text, "razer_attr_write_dpi")
            dpi = cases(body[body.index("New devices set"):], r"transaction_id\.id = (\w+)")
            waits = cases(function(text, "razer_get_report"), r"(RAZER_\w+_WAIT_US)")
        times = {m[1]: int(m[2]) for m in re.finditer(r"#define (RAZER_\w+_WAIT_US) (\d+)", show(repo, f"driver/{driver}_driver.h"))}
        for define, pid in pids.items():
            # Laptops are out of scope.
            if define not in names or "BLADE" in define or "_BOOK" in define:
                continue
            # The driver would ask some devices that have none.
            has_battery = define in battery and pid in battery_powered
            wireless = has_battery and "WIRED" not in define
            wait = times[waits[define]] if define in waits else 4900 if wireless else 600
            rows[pid] = {
                "name": names[define].removeprefix("Razer "), "kind": kind, "wireless": wireless,
                "id": int(dpi.get(define) or battery.get(define) or "0", 16),
                "wait_ms": -(-wait // 1000), "battery": has_battery, "charging": has_battery and define in status,
                "dpi_max": highest.get(pid) if define in dpi else None,
            }
    return rows


def entries(body: str) -> list[list[str]]:
    body = re.sub(r"/\*.*?\*/|//[^\n]*", "", body, flags=re.S)
    return [[f.strip() for f in re.split(r",\s+|,$", m[1].strip()) if f.strip()] for m in re.finditer(r"\{([^{}]*)\}", body)]


class Layout:
    """Where the keys end up after the changes a model makes to a standard
    layout."""

    def __init__(self):
        self.at: dict[tuple[int, int], str] = {}

    def move(self, row: int, frm: int, by: int):
        self.at = {(r, c + by if r == row and c >= frm else c): k for (r, c), k in self.at.items()}

    def change(self, row: int, col: int, name: str, op: str):
        op = op.removeprefix("KEYBOARD_OPCODE_")
        if op == "INSERT_SHIFT_RIGHT":
            self.move(row, col, 1)
        elif op == "REMOVE_SHIFT_LEFT":
            self.at.pop((row, col), None)
            self.move(row, col + 1, -1)
            return
        elif op == "INSERT_ROW":
            self.at = {(r + (r >= row), c): k for (r, c), k in self.at.items()}
        elif op == "REMOVE_ROW":
            self.at = {(r - (r > row), c): k for (r, c), k in self.at.items() if r != row}
            return
        elif op != "SWAP_ONLY":
            raise SystemExit(f"what does {op} do?")
        if name:
            self.at[row, col] = name
        elif op == "SWAP_ONLY":
            self.at.pop((row, col), None)


def layouts(repo: Path) -> dict[str, dict]:
    words = dict(re.findall(r'const char\* (KEY_\w+)\s*=\s*"((?:[^"\\]|\\.)*)"', show(repo, "RGBController/RGBControllerKeyNames.cpp")))
    plain = lambda s: (words[s] if s in words else s.strip('"')).replace("\\\\", "\\")
    manager = show(repo, "KeyboardLayoutManager/KeyboardLayoutManager.cpp")
    zones = {m[1]: entries(m[2]) for m in re.finditer(r"keyboard_zone_(\w+) =\s*\{(.*?)^\};", manager, re.S | re.M)}
    sizes = {"FULL": ["main", "fn_row", "extras", "numpad"], "TKL": ["main", "fn_row", "extras"], "SEVENTY_FIVE": ["main", "fn_row"], "SIXTY": ["main"], "EMPTY": []}
    out = {}
    text = show(repo, "Controllers/RazerController/RazerDevices.cpp")
    for m in re.finditer(r"^keyboard_keymap_overlay_values (\w+)_layout\s*\{(.*?)^\};", text, re.S | re.M):
        name, body = m.groups()
        size = re.search(r"KEYBOARD_SIZE::KEYBOARD_SIZE_(\w+)", body)[1]
        k = Layout()
        for z in sizes[size]:
            for e in zones[z]:
                k.at[int(e[1]), int(e[2])] = plain(e[4])
        if size == "SIXTY":
            k.change(0, 0, "", "REMOVE_ROW")
            k.at[0, 0] = "Key: Escape"
        # What is the same for every region is the last block.
        for e in entries(body[body.rindex("Edit Keys"):].split("\\*", 1)[1]):
            if len(e) != 7:
                raise SystemExit(f"{name}: {e}")
            k.change(int(e[1]), int(e[2]), plain(e[4]), e[6])
        out[name.removeprefix("razer_")] = {p: key_name(n) for p, n in k.at.items()}
    return out


def key_name(name: str) -> str:
    # Logos, light bars and the numbers on keypads get the colour for all keys.
    if not name.startswith("Key: ") or name.removeprefix("Key: ") not in KEYS and re.fullmatch(r"Key: (\d\d|Scroll Wheel)", name):
        return ""
    name = name.removeprefix("Key: ")
    if name.startswith("Number Pad "):
        return "Num " + name.removeprefix("Number Pad ")
    return KEYS.get(name, name)


def openrgb(repo: Path) -> dict[int, dict]:
    folder = "Controllers/RazerController"
    pids = {m[1]: int(m[2], 16) for m in re.finditer(r"#define (RAZER_\w+_PID)\s+(0x\w+)", show(repo, f"{folder}/RazerDevices.h") + show(repo, f"{folder}/RazerControllerDetect.cpp"))}
    leds = {m[1]: int(m[2], 16) for m in re.finditer(r"(RAZER_LED_ID_\w+)\s*=\s*(0x\w+)", show(repo, f"{folder}/RazerController/RazerController.h"))}
    where = {}
    for m in re.finditer(r"^REGISTER_HID_DETECTOR_(I?PU)\s*\(.*?,\s*(Detect\w+),\s*RAZER_VID,\s*(\w+),([^)]*)\)", show(repo, f"{folder}/RazerControllerDetect.cpp"), re.M):
        place = [int(v, 16) for v in m[4].split(",")]
        where[m[3]] = (m[2], place if m[1] == "IPU" else [None, *place])
    text = show(repo, f"{folder}/RazerDevices.cpp")
    zones = {m[1]: entries(m[0].replace('"', "").split("=", 1)[1])[0] for m in re.finditer(r"static const razer_zone (\w+) =\s*\{[^}]*\}", text)}
    rows = {}
    for m in re.finditer(r"static const razer_device \w+ =\s*\{\s*\"([^\"]+)\",\s*(\w+),\s*DEVICE_TYPE_(\w+),\s*RAZER_MATRIX_TYPE_(\w+),\s*(\w+),\s*(\w+),\s*(\d+),\s*(\d+),\s*\{(.*?)\},\s*(&?\w+)", text, re.S):
        name, pid, kind, matrix, tid, led, height, width, parts, layout = m.groups()
        if "Bungee" in name:
            continue  # listed as a mouse, but only holds the cable of one
        if kind not in KINDS or matrix not in MATRIX or pid not in where or where[pid][0] != "DetectRazerControllers":
            continue
        zone = [zones[z] for z in re.findall(r"&(\w+)", parts)]
        count = sum(int(z[2]) * int(z[3]) for z in zone)
        zone_text = ";".join(f"{'Keys' if z[0] == 'ZONE_EN_KEYBOARD' else z[0]}:{int(z[2]) * int(z[3])}" for z in zone)
        # Zones that don't add up to the lights say nothing about their order.
        if count != int(height) * int(width):
            zone_text = f"Lights:{int(height) * int(width)}"
        rows[pids[pid]] = {
            "name": name.removeprefix("Razer ").replace("Blackwidow", "BlackWidow"), "kind": KINDS[kind], "wireless": "Wireless" in name, "lights": MATRIX[matrix],
            "light_id": int(tid, 16), "led": leds[led], "rows": int(height), "cols": int(width), "zones": zone_text,
            "layout": layout.removeprefix("&razer_").removesuffix("_layout") if layout.startswith("&") else "", "place": where[pid][1],
        }
    return rows


COLUMNS = ["pid", "name", "kind", "wireless", "id", "wait_ms", "battery", "charging", "dpi_max", "lights", "light_id", "led", "rows", "cols", "zones", "layout", "interface", "usage_page", "usage"]


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--openrazer", type=Path, required=True)
    args.add_argument("--openrgb", type=Path, required=True)
    args = args.parse_args()
    for name, pin in PINS.items():
        head = subprocess.run(["git", "-C", str(getattr(args, name)), "rev-parse", "HEAD"], check=True, capture_output=True, text=True).stdout.strip()
        if head != pin:
            raise SystemExit(f"{name} is at {head}, not {pin}")
    base, lit = openrazer(args.openrazer), openrgb(args.openrgb)
    keys = layouts(args.openrgb)
    text = lambda v: "" if v is None else "yes" if v is True else "no" if v is False else str(v)
    hexa = lambda v, n=2: "" if v is None else f"0x{v:0{n}X}"
    with open(DATA / "razer.csv", "w", newline="\n", encoding="utf-8") as f:
        f.write("# Generated by tools/gen_razer_table.py from facts in openrazer and OpenRGB.\n# Don't edit; see that file.\n")
        out = csv.writer(f, lineterminator="\n")
        out.writerow(COLUMNS)
        for pid in sorted({**base, **lit}):
            b, l = base.get(pid, {}), lit.get(pid, {})
            both = {"battery": False, "charging": False, "wait_ms": 5 if l.get("wireless") else 1, **l, **b}
            both["wireless"] = b.get("wireless", False) or l.get("wireless", False)
            interface, page, usage = l.get("place") or ([2, 1, 2] if both["kind"] == "keyboard" else [0, 1, 2])
            values = {
                **both, "pid": hexa(pid, 4), "id": hexa(b.get("id") or l.get("light_id")), "light_id": hexa(l.get("light_id")),
                "led": hexa(l.get("led")), "interface": interface, "usage_page": hexa(page, 4), "usage": hexa(usage, 4),
            }
            out.writerow([text(values.get(c)) for c in COLUMNS])
    used = {l["layout"] for l in lit.values()} - {""}
    with open(DATA / "razer-keys.tsv", "w", newline="\n", encoding="utf-8") as f:
        f.write("# Generated by tools/gen_razer_table.py from facts in OpenRGB. Don't edit.\n")
        for name in sorted(used):
            for row in range(max((r for r, _ in keys[name]), default=-1) + 1):
                cells = {c: k for (r, c), k in keys[name].items() if r == row}
                f.write("\t".join([name, str(row), *(cells.get(c, "") for c in range(max(cells, default=-1) + 1))]).rstrip("\t") + "\n")


if __name__ == "__main__":
    main()
