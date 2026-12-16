#!/bin/sh
# Installs Hidra to /usr/local, with the rules that let you use your devices
# without being root. "install.sh remove" takes it all away again.
set -e
cd "$(dirname "$0")"
if [ "$(id -u)" != 0 ]; then
    echo "Run this with sudo." >&2
    exit 1
fi
if [ "$1" = remove ]; then
    pkill -TERM -x hidra 2>/dev/null && sleep 2 || true
    rm -f /usr/local/bin/hidra /usr/local/bin/hidra-settings /usr/local/share/applications/hidra.desktop \
        /usr/local/share/icons/hicolor/128x128/apps/hidra.png /etc/udev/rules.d/70-hidra.rules /etc/modules-load.d/hidra.conf
    rm -rf /usr/local/share/doc/hidra
    udevadm control --reload 2>/dev/null || true
    echo "Hidra is removed. Your settings are still in ~/.config/hidra."
    exit 0
fi
install -Dm755 -t /usr/local/bin usr/bin/hidra usr/bin/hidra-settings
install -Dm644 -t /usr/local/share/applications usr/share/applications/hidra.desktop
install -Dm644 -t /usr/local/share/icons/hicolor/128x128/apps usr/share/icons/hicolor/128x128/apps/hidra.png
install -Dm644 -t /usr/local/share/doc/hidra usr/share/doc/hidra/*
install -Dm644 -t /etc/udev/rules.d usr/lib/udev/rules.d/70-hidra.rules
install -Dm644 -t /etc/modules-load.d usr/lib/modules-load.d/hidra.conf
./postinst configure
echo "Hidra is installed. Start it from your menu, or with: hidra"
