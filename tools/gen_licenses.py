"""Write LICENSES-THIRD-PARTY.txt: the licence texts of everything in the programs.

    python -I tools/gen_licenses.py            write it
    python -I tools/gen_licenses.py --check    fail if it is out of date

Needs the crates downloaded (`cargo fetch`). Where a library offers a choice, the
first one of CHOICES applies.
"""

import json
import re
import subprocess
import sys
from itertools import product
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "LICENSES-THIRD-PARTY.txt"
TARGETS = ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin"]
PROGRAMS = ["hidra", "hidra-settings"]
# Licence -> names its file may have, without extension.
CHOICES = {
    "MIT": ["license-mit", "license_mit", "license"],
    "Apache-2.0": ["license-apache", "license-apache-2.0", "license_apache-2.0", "license"],
    "BSD-3-Clause": ["license"],
    "ISC": ["license"],
    "CC0-1.0": ["license-cc0", "license"],
    "Zlib": ["license-zlib", "license"],
    "Unicode-3.0": ["license-unicode", "license"],
    "Unlicense": ["unlicense", "license", "copying"],
    "CDLA-Permissive-2.0": ["license"],
    "OFL-1.1": ["fonts/ofl"],
    "Ubuntu-font-1.0": ["fonts/ufl"],
}
# More texts that belong to a library, by path.
EXTRA = {
    "dpi": ["LICENSE-LIBM-MIT"],
    "crossbeam-channel": ["LICENSE-THIRD-PARTY"],
    "epaint_default_fonts": ["fonts/Hack-Regular.txt", "fonts/egui-icons.txt", "fonts/emoji-icon-font-mit-license.txt"],
}
# Repositories of libraries that come without their text, and our copies of it.
MISSING = {"https://github.com/madsmtm/objc2": "objc2.txt", "http://github.com/SSheldon/rust-dispatch": "dispatch.txt"}
NOTICES = ["notice", "copyright"]
LINE = "=" * 78


def run(*args):
    return subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8").stdout


def needed(expression):
    """The licences to follow: one of each OR, all of each AND."""
    parts = re.sub(r"/", " OR ", expression)
    out = []
    for part in re.split(r"\s+AND\s+", parts):
        options = re.split(r"\s+OR\s+", part.strip("() "))
        out.append(next((c for c in CHOICES if c in options), None) or sys.exit(f"no choice for {expression!r}"))
    return out


def read(path):
    text = path.read_text(encoding="utf-8-sig", errors="replace").replace("\r\n", "\n")
    return "\n".join(line.rstrip() for line in text.split("\n")).strip("\n")


def names(files, wanted):
    stem = lambda n: re.sub(r"\.(txt|md)$", "", n.lower())
    return next((files[f] for w in wanted for f in files if stem(f) == w), None)


def main():
    used = set()
    for program, target in product(PROGRAMS, TARGETS):
        # Not what only runs while building: build scripts and macros.
        tree = run("cargo", "tree", "--locked", "-p", program, "-e", "normal,no-proc-macro", "--target", target, "--prefix", "none", "-f", "{p}")
        used |= {tuple(line.split()[:2]) for line in tree.splitlines() if line}
    packages = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]
    packages = [p for p in packages if p["source"] and (p["name"], "v" + p["version"]) in used]
    packages.sort(key=lambda p: (p["name"], p["version"]))

    sysroot = Path(run("rustc", "--print", "sysroot").strip())
    common = sysroot / "share/doc/rust/licenses"
    texts = {}  # text -> who it is for
    add = lambda text, who: texts.setdefault(text, []).append(who)
    for p in packages:
        who = f'{p["name"]} {p["version"]}'
        folder = Path(p["manifest_path"]).parent
        files = {f.relative_to(folder).as_posix(): f for d in (folder, folder / "fonts") if d.is_dir() for f in d.iterdir() if f.is_file()}
        for licence in needed(p["license"]):
            found = names(files, CHOICES[licence])
            if not found and "Apache-2.0" in p["license"]:
                # Some leave the text out. This one is the same for everybody.
                found = common / "Apache-2.0.txt"
            if not found and p["repository"] in MISSING:
                found = ROOT / "licenses" / MISSING[p["repository"]]
            if not found:
                sys.exit(f"{who}: no text for {licence}")
            if who not in texts.get(read(found), []):
                add(read(found), who)
        extra = [files[f] for f in EXTRA.get(p["name"], [])] + [f for n in NOTICES if (f := names(files, [n]))]
        for f in extra:
            add(read(f), who)
    add(read(common / "Apache-2.0.txt"), "The Rust standard library, by The Rust Project Developers")

    out = ["Hidra contains the libraries and fonts below. Each text applies to what is listed", "above it.", ""]
    for text, who in sorted(texts.items(), key=lambda t: t[1][0].lower()):
        out += [LINE, *who, LINE, "", text, ""]
    new = "\n".join(out)
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != new:
            sys.exit("LICENSES-THIRD-PARTY.txt is out of date: run tools/gen_licenses.py")
        return
    OUT.write_text(new, encoding="utf-8", newline="\n")
    print(f"{len(packages)} libraries, {len(texts)} texts, {len(new) // 1024} KB")


main()
