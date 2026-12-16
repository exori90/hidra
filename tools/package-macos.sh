#!/bin/bash
# Build Hidra.app for Intel and Apple Macs, and hidra-<version>-macos.dmg with it, in
# the folder given (target/dist). Runs on a Mac; GitHub does it for every change.
#
# The signature is "ad hoc": without Apple's paid membership there is no other. Users
# have to allow the app by hand (docs/macos.md).
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p "${1:-target/dist}"
out=$(cd "${1:-target/dist}" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
export MACOSX_DEPLOYMENT_TARGET=12.0
rustup component add rust-docs
python3 -I tools/gen_licenses.py --check
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/dmg/Hidra.app/Contents
mkdir -p "$app/MacOS" "$app/Resources" "$work/hidra.iconset"

targets="aarch64-apple-darwin x86_64-apple-darwin"
for t in $targets; do
    rustup target add "$t"
    cargo build --release --locked --target "$t" -p hidra -p hidra-settings
done
for p in hidra hidra-settings; do
    lipo -create -output "$app/MacOS/$p" $(for t in $targets; do echo "${CARGO_TARGET_DIR:-target}/$t/release/$p"; done)
    strip -x "$app/MacOS/$p"
done
sed "s/VERSION/$version/" packaging/macos/Info.plist > "$app/Info.plist"
plutil -lint "$app/Info.plist"
for size in 16 32 128; do
    sips -z $size $size packaging/linux/hidra.png --out "$work/hidra.iconset/icon_${size}x$size.png" > /dev/null
done
iconutil -c icns -o "$app/Resources/hidra.icns" "$work/hidra.iconset"
cp LICENSE-MIT LICENSE-APACHE LICENSES-THIRD-PARTY.txt "$app/Resources"
codesign --force --sign - "$app/MacOS/hidra-settings"
codesign --force --sign - "$work/dmg/Hidra.app"
codesign --verify --deep --strict "$work/dmg/Hidra.app"

ln -s /Applications "$work/dmg/Applications"
hdiutil create -quiet -ov -volname Hidra -srcfolder "$work/dmg" -format UDZO "$out/hidra-$version-macos.dmg"
ls -l "$out/hidra-$version-macos.dmg"
