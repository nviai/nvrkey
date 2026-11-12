#!/bin/sh
# Install a prebuilt NVRKey IBus engine (from a GitHub release tarball), then restart IBus.
#
#   ./install-release.sh                                  # /usr/lib/ibus (Debian, Ubuntu, Arch)
#   LIBEXECDIR=/usr/libexec ./install-release.sh          # Fedora, openSUSE
#   ./install-release.sh --uninstall
#
# Needs: ibus, and for the settings window libfontconfig (installed on most desktops).
set -eu

here=$(cd "$(dirname "$0")" && pwd)
libexecdir=${LIBEXECDIR:-/usr/lib/ibus}
componentdir=${COMPONENTDIR:-/usr/share/ibus/component}
sudo=${SUDO-sudo}

if [ "${1-}" = "--uninstall" ]; then
    $sudo rm -f "$libexecdir/ibus-engine-nvrkey" "$componentdir/nvrkey.xml" \
        /usr/share/icons/hicolor/128x128/apps/nvrkey.png
else
    component=$(mktemp)
    trap 'rm -f "$component"' EXIT
    sed "s|/usr/lib/ibus|$libexecdir|g" "$here/nvrkey.xml" >"$component"
    $sudo install -Dm755 "$here/ibus-engine-nvrkey" "$libexecdir/ibus-engine-nvrkey"
    $sudo install -Dm644 "$component" "$componentdir/nvrkey.xml"
    $sudo install -Dm644 "$here/icon-128.png" /usr/share/icons/hicolor/128x128/apps/nvrkey.png
fi

# the daemon reads components at start (and caches them)
if command -v ibus >/dev/null 2>&1; then
    ibus write-cache >/dev/null 2>&1 || true
    ibus restart >/dev/null 2>&1 || echo "Restart IBus (ibus restart, or log out and in)."
fi
echo "Done. Add \"Vietnamese (NVRKey)\" as an input source in your desktop's keyboard settings."
