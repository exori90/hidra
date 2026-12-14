#!/usr/bin/env python3
"""Generate the Corsair peripheral table (data/devices.csv and docs/devices.md).

The table is built from *facts* (USB product IDs, product names, packet sizes,
interface numbers) found in three GPL projects. No code from those projects is
copied into this repository: this script only reads their source files and
extracts identifiers and constants with regular expressions.

  ckb-next        (GPL-2.0)  src/daemon/usb.h
  OpenLinkHub     (GPL-3.0)  src/devices/devices.go and src/devices/<module>/*.go
  HeadsetControl  (GPL-3.0)  lib/devices/corsair_*.hpp

Usage (stdlib only, Python 3.10+):

    python -I tools/gen_device_table.py --fetch <cache-dir>
    python -I tools/gen_device_table.py --ckb-next DIR --openlinkhub DIR --headsetcontrol DIR

--fetch clones the three repositories at the pinned commits below into
<cache-dir> (shallow clones; skipped if already present). Bump the pins on
purpose, regenerate, and review the diff of data/devices.csv.

Merge rules (one row per product ID):
  * name:      OpenLinkHub > ckb-next > HeadsetControl
  * protocol / packet size / framing: the first source that knows it, in the
    order OpenLinkHub > ckb-next > HeadsetControl; disagreements are written to
    the notes column instead of being silently dropped.
  * category: derived from the source's own grouping (ckb-next IS_MOUSE etc.,
    OpenLinkHub receiver registration, HeadsetControl = headset) plus a name
    keyword fallback. Unknown names make the script fail, so a new product
    family is noticed instead of being misfiled.
"""

from __future__ import annotations

import argparse
import csv
import io
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

PINS = {
    "ckb-next": ("https://github.com/ckb-next/ckb-next.git",
                 "e22eaf2fba7f93764b4c6d4413bb83eeca75d10a"),
    "OpenLinkHub": ("https://github.com/jurkovic-nikola/OpenLinkHub.git",
                    "cad8201df2e44d5f2b2c4aa8e74715f12cd7ee1f"),
    "HeadsetControl": ("https://github.com/Sapd/HeadsetControl.git",
                       "34831c9a8fe8bc05116f62025865802deeb128d1"),
}

REPO_ROOT = Path(__file__).resolve().parent.parent

# ---------------------------------------------------------------------------
# Vocabulary
# ---------------------------------------------------------------------------
# protocol: bragi | nxp | legacy | headset-legacy | sabre-ultralight | n/a
# framing:  unnumbered       HID payload starts at byte 0, no report ID
#           report-02/01     Bragi wrapped in output report 0x02 / input 0x01
#           report-id-cmd    the report ID *is* the command (VOID 0xC8..0xCB)
#           ""               unknown
# category: mouse | keyboard | headset | receiver | headset-receiver |
#           mousepad | stand | out-of-scope:<kind>

OUT_OF_SCOPE_MODULES = {
    "memory": "memory",
    "lsh": "cooling", "cc": "cooling", "ccxt": "cooling", "cduo": "cooling",
    "platinum": "cooling", "hydro": "cooling", "elite": "cooling",
    "cone": "cooling", "xc7": "cooling", "nautilusLcd": "cooling",
    "lncore": "lighting", "lnpro": "lighting", "cpro": "cooling",
    "lt100": "lighting", "nexus": "display", "xeneonedge": "display",
    "psuhid": "psu", "psudongle": "psu",
    "scufenvisionproWU": "controller", "scufenvisionproV2WU": "controller",
    "scufdongle": "controller", "scufdongleV2": "controller",
}

HEADSET_RECEIVER_MODULES = {
    "headsetdongle", "virtuosomaxdongle", "hs80maxdongle", "hs80maxV2dongle",
    "voidV2dongle", "voidelitedongle",
}

# The SABRE v2/v3 PRO ultralight family uses a different chipset whose command
# set does not match Bragi even though OpenLinkHub frames it the same way.
SABRE_ULTRALIGHT_MODULES = {"sabrev2proWU", "sabrev2prodongle", "sabrev3proWU"}

KEYBOARD_WORDS = ("K5", "K6", "K7", "K9", "K10", "STRAFE", "MAKR", "GALLEON",
                  "VANGUARD", "CLIPPER", "POLARIS_KB")
MOUSE_WORDS = ("KATAR", "IRONCLAW", "DARK CORE", "DARK_CORE", "NIGHTSABRE",
               "SCIMITAR", "M55", "M65", "M75", "M95", "HARPOON", "NIGHTSWORD",
               "GLAIVE", "SABRE", "DARKSTAR")
HEADSET_WORDS = ("VIRTUOSO", "HS80", "VOID", "HEADSET")


def category_from_name(name: str) -> str:
    up = name.upper()
    if up.startswith("MM") or "POLARIS" in up:
        return "mousepad"
    if up.startswith("ST100"):
        return "stand"
    if any(w in up for w in HEADSET_WORDS):
        return "headset"
    if any(w in up for w in MOUSE_WORDS):
        return "mouse"
    if any(up.startswith(w) or (" " + w) in up for w in KEYBOARD_WORDS):
        return "keyboard"
    raise SystemExit(f"cannot categorise product name {name!r}; extend the word lists")


@dataclass
class Row:
    pid: int
    name: str = ""
    category: str = ""
    protocol: str = ""
    packet_size: int | None = None
    framing: str = ""
    wireless: bool = False
    interface: int | None = None
    usage_page: int | None = None
    sources: list[str] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)

    @property
    def in_scope(self) -> bool:
        return not self.category.startswith("out-of-scope") and self.protocol not in ("legacy",)


class Table:
    def __init__(self) -> None:
        self.rows: dict[int, Row] = {}

    def add(self, src: str, pid: int, *, name: str = "", category: str = "",
            protocol: str = "", packet_size: int | None = None, framing: str = "",
            wireless: bool = False, interface: int | None = None,
            usage_page: int | None = None, note: str = "") -> None:
        row = self.rows.setdefault(pid, Row(pid))
        if src not in row.sources:
            row.sources.append(src)
        if note and note not in row.notes:
            row.notes.append(note)

        def merge(attr: str, value, label: str) -> None:
            if value in (None, ""):
                return
            cur = getattr(row, attr)
            if cur in (None, ""):
                setattr(row, attr, value)
            elif cur != value:
                shown = f"0x{value:X}" if attr == "usage_page" else value
                msg = f"{src} says {label}={shown}"
                if msg not in row.notes:
                    row.notes.append(msg)

        if name and not row.name:
            row.name = name
        merge("category", category, "category")
        merge("protocol", protocol, "protocol")
        merge("packet_size", packet_size, "packet")
        merge("framing", framing, "framing")
        merge("interface", interface, "interface")
        merge("usage_page", usage_page, "usage_page")
        row.wireless = row.wireless or wireless


# ---------------------------------------------------------------------------
# OpenLinkHub
# ---------------------------------------------------------------------------
OLH_ENTRY = re.compile(
    r"^\s*(\d+):\s*\{(\d+),\s*(\d+),\s*\"([^\"]*)\",\s*([\w.]+|nil),\s*([\w.]+|nil)\}",
    re.M)
OLH_CASE = re.compile(r"^\s*case\s+([\d,\s]+):\s*//\s*(.+?)\s*$", re.M)


def olh_module_facts(module_dir: Path) -> dict:
    """Read packet size, framing and protocol hints from one module's source."""
    text = "\n".join(p.read_text(encoding="utf-8", errors="replace")
                     for p in sorted(module_dir.glob("*.go")))
    facts: dict = {}
    m = re.search(r"^\s*bufferSize\s*=\s*(\d+)", text, re.M)
    if m:
        facts["packet_size"] = int(m.group(1))
    bragi_mode = re.search(r"cmdSoftwareMode\s*=\s*\[\]byte\{0x01,\s*0x03,\s*0x00,\s*0x02\}", text)
    nxp_mode = re.search(r"cmdSoftwareMode\s*=\s*\[\]byte\{0x04,\s*0x02\}", text)
    nxp_read = re.search(r"cmdRead\s*=\s*byte\(0x0e\)", text)
    w08 = "bufferW[1] = 0x08" in text
    w02 = "bufferW[1] = 0x02" in text
    if module_dir.name in SABRE_ULTRALIGHT_MODULES:
        facts["protocol"] = "sabre-ultralight"
        facts["framing"] = "unnumbered"
    elif bragi_mode or w08 or w02:
        facts["protocol"] = "bragi"
        facts["framing"] = "report-02/01" if w02 else "unnumbered"
    elif nxp_mode or nxp_read:
        facts["protocol"] = "nxp"
        facts["framing"] = "unnumbered"
    return facts


def load_openlinkhub(root: Path, table: Table) -> None:
    devices_go = root / "src/devices/devices.go"
    text = devices_go.read_text(encoding="utf-8")
    start = text.index("var deviceRegisterMap")
    body = text[start:text.index("\n}\n", start)]
    receivers: list[str] = []
    for m in OLH_ENTRY.finditer(body):
        pid, iface, upage, name, init, init_ex = m.groups()
        pid, iface, upage = int(pid), int(iface), int(upage)
        if pid == 0:
            continue  # memory pseudo-entry
        module = (init if init != "nil" else init_ex).split(".")[0]
        if module in OUT_OF_SCOPE_MODULES:
            table.add("olh", pid, name=name,
                      category="out-of-scope:" + OUT_OF_SCOPE_MODULES[module],
                      protocol="n/a")
            continue
        facts = olh_module_facts(root / "src/devices" / module)
        wireless = bool(re.search(r"(W|WU|dongle|Wdongle)$", module)) or "WIRELESS" in name.upper()
        if init_ex != "nil":
            category = "headset-receiver" if module in HEADSET_RECEIVER_MODULES else "receiver"
            receivers.append(module)
            wireless = True
        else:
            category = category_from_name(name)
        if module in ("hs80rgb", "voidelitedongle"):
            facts.setdefault("protocol", "headset-legacy")
        table.add("olh", pid, name=name, category=category,
                  protocol=facts.get("protocol", ""),
                  packet_size=facts.get("packet_size"),
                  framing=facts.get("framing", ""), wireless=wireless,
                  interface=iface, usage_page=upage or None)

    # Sub-devices that a receiver module knows by product ID.
    for module in receivers:
        mdir = root / "src/devices" / module
        for path in sorted(mdir.glob("*.go")):
            for m in OLH_CASE.finditer(path.read_text(encoding="utf-8", errors="replace")):
                pids = [int(x) for x in m.group(1).replace(" ", "").split(",") if x]
                label = m.group(2)
                if any(p < 1000 for p in pids):
                    continue  # small switch values, not product IDs
                for pid in pids:
                    known = pid in table.rows
                    table.add("olh", pid,
                              name="" if known else label.upper(),
                              category="" if known else category_from_name(label),
                              protocol="" if known else "bragi", wireless=True,
                              note=f"paired via {module}")


# ---------------------------------------------------------------------------
# ckb-next
# ---------------------------------------------------------------------------
CKB_DEFINE = re.compile(r"^#define\s+(P_\w+)\s+(0x[0-9a-fA-F]+)", re.M)


def ckb_macro_members(text: str, macro: str) -> set[str]:
    m = re.search(r"^#define\s+" + macro + r"\((?:vendor, product|kb)\)\s+(.+)$", text, re.M)
    if not m:
        raise SystemExit(f"ckb-next macro {macro} not found")
    members = set(re.findall(r"\bP_\w+", m.group(1)))
    # Expand nested IS_* macros used inside the definition.
    for nested in re.findall(r"\b(IS_\w+)\(kb\)", m.group(1)):
        members |= ckb_macro_members(text, nested)
    return members


def ckb_name(macro: str) -> str:
    n = macro[2:].replace("_", " ")
    n = re.sub(r"\bNRGB\b", "(non-RGB)", n)
    n = re.sub(r"\bWL\d?\b", "WIRELESS", n)
    return n


def load_ckb(root: Path, table: Table) -> None:
    text = (root / "src/daemon/usb.h").read_text(encoding="utf-8")
    defines = {name: int(val, 16) for name, val in CKB_DEFINE.findall(text)}
    bragi = ckb_macro_members(text, "USES_BRAGI")
    jumbo = ckb_macro_members(text, "USES_BRAGI_JUMBO")
    large = ckb_macro_members(text, "USES_BRAGI_LARGE")
    legacy = ckb_macro_members(text, "IS_LEGACY")
    mice = ckb_macro_members(text, "IS_MOUSE")
    pads = ckb_macro_members(text, "IS_MOUSEPAD")
    wireless = ckb_macro_members(text, "IS_WIRELESS")
    dongles = ckb_macro_members(text, "IS_DONGLE")
    for macro, pid in sorted(defines.items(), key=lambda kv: kv[1]):
        if macro in dongles or macro == "P_GENERIC_BRAGI_DONGLE":
            category = "receiver"
        elif macro in mice:
            category = "mouse"
        elif macro in pads:
            category = "mousepad"
        elif macro == "P_ST100":
            category = "stand"
        else:
            category = "keyboard"
        if macro in legacy:
            protocol, size = "legacy", None
        elif macro in bragi:
            protocol = "bragi"
            size = 1024 if macro in jumbo else 128 if macro in large else 64
        else:
            protocol, size = "nxp", 64
        table.add("ckb", pid, name=ckb_name(macro), category=category,
                  protocol=protocol, packet_size=size,
                  framing="" if protocol == "legacy" else "unnumbered",
                  wireless=macro in wireless)


# ---------------------------------------------------------------------------
# HeadsetControl
# ---------------------------------------------------------------------------
def hex_ids(s: str) -> list[int]:
    return [int(x, 16) for x in re.findall(r"0x([0-9a-fA-F]{4})\b", s)]


def load_headsetcontrol(root: Path, table: Table) -> None:
    d = root / "lib/devices"
    rich = (d / "corsair_void_rich.hpp").read_text(encoding="utf-8")
    m = re.search(r"SUPPORTED_PRODUCT_IDS\s*\{([^}]*)\}", rich)
    for pid in hex_ids(m.group(1)):
        note = "PID equals Corsair's vendor ID; unverified" if pid == 0x1B1C else ""
        # HeadsetControl does not tell receivers from headsets; only fill the
        # category when no other source knows the product.
        category = "" if pid in table.rows else "headset"
        table.add("hsc", pid, name="VOID (family)", category=category,
                  protocol="headset-legacy", framing="report-id-cmd",
                  interface=3, usage_page=0xFFC5, note=note)

    xt = (d / "corsair_virtuoso_xt.hpp").read_text(encoding="utf-8")
    for const, pid in re.findall(r"(PID_\w+)\s*=\s*0x([0-9a-fA-F]{4})", xt):
        pid = int(pid, 16)
        model = "VIRTUOSO RGB WIRELESS XT" if "_XT_" in const else "VIRTUOSO SE"
        is_rx = const.endswith("WIRELESS")
        table.add("hsc", pid, name=model + (" (receiver)" if is_rx else ""),
                  category="headset-receiver" if is_rx else "headset",
                  protocol="bragi", packet_size=64, framing="report-02/01",
                  wireless=True, interface=3, usage_page=0xFF42)

    v2 = (d / "corsair_void_v2w.hpp").read_text(encoding="utf-8")
    m = re.search(r"SUPPORTED_PRODUCT_IDS\s*\{([^}]*)\}", v2)
    for line in m.group(1).splitlines():
        ids = hex_ids(line)
        if not ids:
            continue
        label = line.split("//", 1)[1].strip() if "//" in line else "Corsair wireless headset"
        table.add("hsc", ids[0], name=label.upper(), category="headset-receiver",
                  protocol="bragi", packet_size=64, framing="report-02/01",
                  wireless=True, interface=4)


# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------
COLUMNS = ["pid", "name", "category", "protocol", "packet_size", "framing",
           "wireless", "interface", "usage_page", "in_scope", "sources", "notes"]


def row_values(r: Row) -> list[str]:
    return [
        f"0x{r.pid:04X}", r.name, r.category, r.protocol,
        "" if r.packet_size is None else str(r.packet_size), r.framing,
        "yes" if r.wireless else "no",
        "" if r.interface is None else str(r.interface),
        "" if r.usage_page is None else f"0x{r.usage_page:04X}",
        "yes" if r.in_scope else "no",
        "+".join(r.sources), "; ".join(r.notes),
    ]


def write_outputs(table: Table, commits: dict[str, str]) -> None:
    rows = sorted(table.rows.values(), key=lambda r: (not r.in_scope, r.category, r.pid))
    header = ("# Generated by tools/gen_device_table.py. Do not edit by hand.\n"
              + "".join(f"# {k} @ {v}\n" for k, v in commits.items()))
    buf = io.StringIO()
    w = csv.writer(buf, lineterminator="\n")
    w.writerow(COLUMNS)
    for r in rows:
        w.writerow(row_values(r))
    (REPO_ROOT / "data").mkdir(exist_ok=True)
    (REPO_ROOT / "data/devices.csv").write_text(header + buf.getvalue(), encoding="utf-8", newline="\n")

    counts: dict[str, int] = {}
    for r in rows:
        counts[r.category] = counts.get(r.category, 0) + 1
    md = ["# Device table", "",
          "Generated by `tools/gen_device_table.py` from the sources listed in",
          "[sources.md](sources.md). Do not edit by hand: change the generator or",
          "its pins and regenerate. The machine-readable copy is",
          "[`data/devices.csv`](../data/devices.csv).", "",
          "Source commits:", ""]
    md += [f"- {k}: `{v}`" for k, v in commits.items()]
    md += ["", "Column meanings: `interface` is the USB interface number (MI_xx) the",
           "source opens for commands, `usage_page` is the HID usage page it filters",
           "on (blank = the source does not filter). `framing` is explained in",
           "[protocol/bragi.md](protocol/bragi.md#framing). Sources: `olh` OpenLinkHub,",
           "`ckb` ckb-next, `hsc` HeadsetControl. `notes` lists where sources disagree.",
           "", "## Counts", "", "| Category | Rows |", "|---|---|"]
    md += [f"| {k} | {v} |" for k, v in sorted(counts.items())]
    md += ["", "## Table", "",
           "| PID | Name | Category | Protocol | Packet | Framing | Wireless | MI | Usage page | In scope | Sources | Notes |",
           "|---|---|---|---|---|---|---|---|---|---|---|---|"]
    for r in rows:
        md.append("| " + " | ".join(v.replace("|", "\\|") for v in row_values(r)) + " |")
    (REPO_ROOT / "docs/devices.md").write_text("\n".join(md) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} rows; " + ", ".join(f"{k}={v}" for k, v in sorted(counts.items())))


def fetch(cache: Path) -> dict[str, Path]:
    cache.mkdir(parents=True, exist_ok=True)
    out = {}
    for name, (url, commit) in PINS.items():
        dest = cache / name
        if not dest.exists():
            subprocess.run(["git", "init", "-q", str(dest)], check=True)
            subprocess.run(["git", "-C", str(dest), "fetch", "-q", "--depth", "1", url, commit], check=True)
            subprocess.run(["git", "-C", str(dest), "checkout", "-q", "FETCH_HEAD"], check=True)
        out[name] = dest
    return out


def head_commit(path: Path) -> str:
    try:
        return subprocess.run(["git", "-C", str(path), "rev-parse", "HEAD"], check=True,
                              capture_output=True, text=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--fetch", type=Path, help="clone the pinned sources into this directory")
    ap.add_argument("--ckb-next", type=Path)
    ap.add_argument("--openlinkhub", type=Path)
    ap.add_argument("--headsetcontrol", type=Path)
    a = ap.parse_args()
    if a.fetch:
        paths = fetch(a.fetch)
    else:
        if not (a.ckb_next and a.openlinkhub and a.headsetcontrol):
            ap.error("give --fetch DIR or all three source directories")
        paths = {"ckb-next": a.ckb_next, "OpenLinkHub": a.openlinkhub,
                 "HeadsetControl": a.headsetcontrol}
    commits = {k: head_commit(v) for k, v in paths.items()}
    for k, v in commits.items():
        if v != PINS[k][1]:
            print(f"warning: {k} is at {v}, pin is {PINS[k][1]}", file=sys.stderr)
    table = Table()
    load_openlinkhub(paths["OpenLinkHub"], table)
    load_ckb(paths["ckb-next"], table)
    load_headsetcontrol(paths["HeadsetControl"], table)
    write_outputs(table, commits)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
