#!/bin/bash
# Install the .dmg given on this Mac, start Hidra, and see that it runs, opens its
# settings and quits. For GitHub's machines: it overwrites /Applications/Hidra.app.
set -euxo pipefail
pictures=$2
mkdir -p "$pictures"
hdiutil attach -quiet -mountpoint /tmp/hidra-dmg "$1"
rm -rf /Applications/Hidra.app
cp -R /tmp/hidra-dmg/Hidra.app /Applications
hdiutil detach -quiet /tmp/hidra-dmg
hidra=/Applications/Hidra.app/Contents/MacOS/hidra
log="$HOME/Library/Logs/Hidra/hidra.log"
fail() { cat "$log" || true; ls "$HOME/Library/Logs/DiagnosticReports" || true; echo "FAILED: $1"; exit 1; }

open /Applications/Hidra.app
sleep 10
pgrep -x hidra || fail "the app doesn't run"
# A new user sees the settings window.
pgrep -x hidra-settings || fail "the settings don't open"
screencapture -x "$pictures/welcome.png" || true
# A second start only shows the settings.
"$hidra"
[ "$(pgrep -x hidra | wc -l)" -eq 1 ] || fail "two at a time"
"$hidra" --quit || fail "it doesn't quit"
sleep 1
! pgrep -x hidra || fail "it is still there"
! pgrep -x hidra-settings || fail "the settings are still there"
cat "$log"
cat "$HOME/Library/Logs/Hidra/status.toml" || true
! ls "$HOME/Library/Logs/Hidra/crashes" || fail "it crashed"
grep -q "quitting" "$log" || fail "it didn't end the normal way"
echo "ok: runs, shows its settings, one at a time, quits"
