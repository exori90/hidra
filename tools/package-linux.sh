#!/bin/bash
# Build the Linux packages: hidra_<version>_amd64.deb and hidra-<version>-linux-x86_64.tar.gz
# in the folder given (target/dist). Run it on the oldest system they are for; on
# Windows, tools/Publish-Linux.ps1 does that in a container.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(realpath -m "${1:-target/dist}")
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
from=packaging/linux
python3 -I tools/gen_licenses.py --check
cargo build --release --locked -p hidra -p hidra-settings
bin=${CARGO_TARGET_DIR:-target}/release
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

tree=$work/hidra-$version-linux-x86_64
install -Dm755 -s -t "$tree/usr/bin" "$bin/hidra" "$bin/hidra-settings"
install -Dm644 -t "$tree/usr/share/applications" $from/hidra.desktop
install -Dm644 -t "$tree/usr/share/icons/hicolor/128x128/apps" $from/hidra.png
install -Dm644 -t "$tree/usr/share/doc/hidra" LICENSE-MIT LICENSE-APACHE LICENSES-THIRD-PARTY.txt
install -Dm644 -t "$tree/usr/lib/udev/rules.d" $from/70-hidra.rules
install -Dm644 $from/modules.conf "$tree/usr/lib/modules-load.d/hidra.conf"
desktop-file-validate "$tree/usr/share/applications/hidra.desktop"

deb=$work/deb
mkdir -p "$deb/DEBIAN" "$out"
cp -r "$tree/usr" "$deb/"
cat > "$deb/usr/share/doc/hidra/copyright" <<C
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Hidra
Source: https://github.com/exori90/hidra

Files: *
Copyright: 2026 Gustav Sivander
License: MIT or Apache-2.0
 See LICENSE-MIT and LICENSE-APACHE in this folder. The libraries in the programs
 have their own licences, in LICENSES-THIRD-PARTY.txt.
C
install -m755 $from/postinst $from/prerm "$deb/DEBIAN"
# The window loads the libraries after libudev1 itself, as it needs them.
cat > "$deb/DEBIAN/control" <<C
Package: hidra
Version: $version
Architecture: amd64
Maintainer: Gustav Sivander <exori90@users.noreply.github.com>
Section: utils
Priority: optional
Installed-Size: $(du -sk "$deb/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libudev1, libegl1, libgl1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, xdg-utils, procps
Recommends: xdg-desktop-portal
Homepage: https://github.com/exori90/hidra
Description: settings for mice, keyboards and headsets of several brands
 One small app for devices of ASUS, Corsair, Glorious, HyperX, Logitech, Razer,
 SteelSeries and Wooting: buttons, macros, lights, DPI and batteries.
 .
 Not connected to any of these brands.
C
dpkg-deb --root-owner-group -Zxz --build "$deb" "$out/hidra_${version}_amd64.deb"

install -m755 $from/install.sh $from/postinst "$tree"
tar -C "$work" --owner=0 --group=0 -czf "$out/$(basename "$tree").tar.gz" "$(basename "$tree")"
ls -l "$out"/hidra[_-]"$version"*
