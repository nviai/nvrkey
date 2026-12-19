#!/bin/sh
# Build NVRKey for other Macs: a universal app (Apple silicon and Intel) signed with a
# Developer ID, notarized by Apple and stapled, in target/dist/NVRKey-<version>.dmg.
#
#   crates/macos/release.sh
#
# Needs a "Developer ID Application" identity in the keychain (or SIGN_IDENTITY) and notary
# credentials saved once with
#
#   xcrun notarytool store-credentials NVRKey --apple-id <apple id> --team-id <team id>
#
# (NOTARY_PROFILE names another saved profile). NOTARIZE=0 skips notarizing, for a quick test.
# TARGETS names the Rust targets to build instead of both, e.g. TARGETS=aarch64-apple-darwin
# for an app that runs on Apple silicon only.
set -eu
cd "$(dirname "$0")/../.."

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
profile=${NOTARY_PROFILE:-NVRKey}
notarize=${NOTARIZE:-1}
dist=target/dist
app=$dist/NVRKey.app
dmg=$dist/NVRKey-$version.dmg

if [ -z "${SIGN_IDENTITY:-}" ]; then
    # by hash: the same certificate can be in the keychain twice, and its name is then ambiguous
    SIGN_IDENTITY=$(security find-identity -v -p codesigning 2>/dev/null |
        sed -n 's/^ *[0-9]*) \([0-9A-F]\{40\}\) "Developer ID Application:.*/\1/p' | head -n 1)
fi
if [ -z "$SIGN_IDENTITY" ]; then
    echo "No \"Developer ID Application\" identity in the keychain." >&2
    exit 1
fi
if [ "$notarize" = 1 ] && ! xcrun notarytool history --keychain-profile "$profile" >/dev/null 2>&1; then
    echo "No notary credentials saved as \"$profile\". Save them once with:" >&2
    echo "  xcrun notarytool store-credentials $profile --apple-id <apple id> --team-id <team id>" >&2
    exit 1
fi

# one executable for all the targets: by default, both kinds of Mac
export MACOSX_DEPLOYMENT_TARGET=11.0
binaries=
for target in ${TARGETS:-aarch64-apple-darwin x86_64-apple-darwin}; do
    cargo build --release -p nvrkey-macos --target "$target"
    binaries="$binaries target/$target/release/nvrkey"
done
mkdir -p "$dist"
# shellcheck disable=SC2086 # one path per target
lipo -create -output "$dist/nvrkey" $binaries

# notarization requires the hardened runtime and a secure timestamp
BINARY=$dist/nvrkey APP=$app SIGN_IDENTITY=$SIGN_IDENTITY SIGN_OPTIONS="--options runtime --timestamp" \
    crates/macos/bundle.sh >/dev/null
codesign --verify --strict --verbose=2 "$app"

if [ "$notarize" = 1 ]; then
    # the app first, so that it carries its ticket once copied out of the disk image
    ditto -c -k --keepParent "$app" "$dist/NVRKey.zip"
    xcrun notarytool submit "$dist/NVRKey.zip" --keychain-profile "$profile" --wait
    xcrun stapler staple "$app"
    rm "$dist/NVRKey.zip"
fi

# the disk image: the app and a link to /Applications to drag it to
stage=$dist/stage
rm -rf "$stage" "$dmg"
mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -volname "NVRKey $version" -srcfolder "$stage" -format UDZO -ov "$dmg" >/dev/null
rm -rf "$stage"
codesign --force --sign "$SIGN_IDENTITY" --timestamp "$dmg"

if [ "$notarize" = 1 ]; then
    xcrun notarytool submit "$dmg" --keychain-profile "$profile" --wait
    xcrun stapler staple "$dmg"
    spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
    spctl --assess --type execute --verbose=2 "$app"
fi
echo "$dmg"
