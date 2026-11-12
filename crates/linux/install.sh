#!/bin/sh
# Build and install NVRKey's IBus engine, then restart IBus.
#
#   crates/linux/install.sh            # /usr/lib/ibus (Debian, Ubuntu, Arch)
#   LIBEXECDIR=/usr/libexec crates/linux/install.sh   # Fedora, openSUSE
#   crates/linux/install.sh --uninstall
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
libexecdir=${LIBEXECDIR:-/usr/lib/ibus}
componentdir=${COMPONENTDIR:-/usr/share/ibus/component}
sudo=${SUDO-sudo}

if [ "${1-}" = "--uninstall" ]; then
    $sudo rm -f "$libexecdir/ibus-engine-nvrkey" "$componentdir/nvrkey.xml" \
        /usr/share/icons/hicolor/128x128/apps/nvrkey.png
else
    (cd "$root" && cargo build --release -p nvrkey-linux)
    component=$(mktemp)
    trap 'rm -f "$component"' EXIT
    sed "s|/usr/lib/ibus|$libexecdir|g" "$root/crates/linux/data/nvrkey.xml" >"$component"
    $sudo install -Dm755 "$root/target/release/ibus-engine-nvrkey" "$libexecdir/ibus-engine-nvrkey"
    $sudo install -Dm644 "$component" "$componentdir/nvrkey.xml"
    # drawn by assets/make-icons.swift
    $sudo install -Dm644 "$root/assets/icon-128.png" /usr/share/icons/hicolor/128x128/apps/nvrkey.png
fi

# the daemon reads components at start (and caches them)
if command -v ibus >/dev/null 2>&1; then
    ibus write-cache >/dev/null 2>&1 || true
    ibus restart >/dev/null 2>&1 || echo "Restart IBus (ibus restart, or log out and in)."
fi
echo "Done. Add \"Vietnamese (NVRKey)\" as an input source in your desktop's keyboard settings."
