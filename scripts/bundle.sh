#!/bin/sh
# Builds and signs Hepatis.app in target/bundle.
#
#   scripts/bundle.sh                 arm64 build, signed ad hoc, for testing
#   UNIVERSAL=1 scripts/bundle.sh     arm64 + x86_64 in one binary
#   SANDBOX=1 scripts/bundle.sh       in the App Sandbox, with a history of
#                                     its own in the container
#
# For the App Store set SANDBOX=1, SIGN_IDENTITY ("Apple Distribution: …"),
# PROVISIONING_PROFILE (the .provisionprofile) and INSTALLER_IDENTITY
# ("3rd Party Mac Developer Installer: …"); a Hepatis.pkg is then made
# beside the app, ready for Transporter. BUILD sets CFBundleVersion.
set -eu
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
BUILD=${BUILD:-$(git rev-list --count HEAD 2>/dev/null || echo 1)}
SIGN_IDENTITY=${SIGN_IDENTITY:--}
SANDBOX=${SANDBOX:-0}
if [ -n "${INSTALLER_IDENTITY:-}" ] && [ "$SANDBOX" != 1 ]; then
    echo "bundle.sh: a package for the App Store needs SANDBOX=1" >&2
    exit 2
fi
APP=target/bundle/Hepatis.app

if [ "${UNIVERSAL:-0}" = 1 ]; then
    rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
    cargo build --release -p hepatis --target aarch64-apple-darwin
    cargo build --release -p hepatis --target x86_64-apple-darwin
    BINARY=target/bundle/hepatis
    mkdir -p target/bundle
    lipo -create -output "$BINARY" \
        target/aarch64-apple-darwin/release/hepatis target/x86_64-apple-darwin/release/hepatis
else
    cargo build --release -p hepatis
    BINARY=target/release/hepatis
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BINARY" "$APP/Contents/MacOS/hepatis"
sed -e "s/\$(VERSION)/$VERSION/" -e "s/\$(BUILD)/$BUILD/" bundle/Info.plist >"$APP/Contents/Info.plist"
cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
for lproj in bundle/*.lproj; do
    [ -d "$lproj" ] && cp -R "$lproj" "$APP/Contents/Resources/"
done
if [ -n "${PROVISIONING_PROFILE:-}" ]; then
    cp "$PROVISIONING_PROFILE" "$APP/Contents/embedded.provisionprofile"
fi

set --
if [ "$SANDBOX" = 1 ]; then
    set -- --entitlements bundle/Hepatis.entitlements
fi
codesign --force --options runtime --timestamp=none "$@" --sign "$SIGN_IDENTITY" "$APP"
codesign --verify --strict "$APP"
echo "built $APP ($VERSION, $BUILD)"

if [ -n "${INSTALLER_IDENTITY:-}" ]; then
    productbuild --component "$APP" /Applications --sign "$INSTALLER_IDENTITY" target/bundle/Hepatis.pkg
    echo "built target/bundle/Hepatis.pkg"
fi
