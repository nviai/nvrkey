#!/bin/sh
# Build NVRKey.app (in target/release) for this Mac, to develop with. `release.sh` builds the
# one to give to other Macs.
#
# SIGN_IDENTITY selects a signing identity; by default the first "Apple Development" identity in
# the keychain, else ad hoc. With a real identity, macOS keeps the accessibility permission
# across rebuilds; ad hoc, it must be given again.
# BINARY uses an already built executable instead of building one; APP puts the app elsewhere;
# SIGN_OPTIONS adds codesign options.
set -eu
cd "$(dirname "$0")/../.."
if [ -z "${BINARY:-}" ]; then
    cargo build --release -p nvrkey-macos
    BINARY=target/release/nvrkey
fi
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
app=${APP:-target/release/NVRKey.app}
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$BINARY" "$app/Contents/MacOS/NVRKey"
# icons: drawn by assets/make-icons.swift
cp assets/macos/AppIcon.icns assets/macos/status-*.png "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>NVRKey</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundleIdentifier</key><string>com.nviai.NVRKey</string>
    <key>CFBundleName</key><string>NVRKey</string>
    <key>CFBundleDisplayName</key><string>NVRKey</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSUIElement</key><true/>
    <key>NSHumanReadableCopyright</key><string>NVIAI Vietnamese Rust Key. GPL-3.0. Based on OpenKey by Tuyen Mai.</string>
</dict>
</plist>
PLIST
if [ -z "${SIGN_IDENTITY:-}" ]; then
    SIGN_IDENTITY=$(security find-identity -v -p codesigning 2>/dev/null |
        sed -n 's/^ *[0-9]*) \([0-9A-F]\{40\}\) "Apple Development:.*/\1/p' | head -n 1)
fi
# shellcheck disable=SC2086 # SIGN_OPTIONS holds several options
codesign --force --sign "${SIGN_IDENTITY:--}" ${SIGN_OPTIONS:-} "$app"
echo "$app"
