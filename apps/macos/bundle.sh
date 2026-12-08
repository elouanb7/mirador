#!/bin/sh
# Builds Mirador.app: the Rust core, the app, and mirador-hook in Contents/Helpers.
# Signed ad hoc (no Apple Developer account in V1): fine on this Mac.
set -eu
APP_DIR=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$APP_DIR/../.." && pwd)
"$APP_DIR/build-core.sh"
cd "$APP_DIR"
swift build -c release
BIN=$(swift build -c release --show-bin-path)
BUNDLE="$APP_DIR/Mirador.app"
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)

rm -rf "$BUNDLE"
mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Helpers" "$BUNDLE/Contents/Resources"
cp "$BIN/Mirador" "$BUNDLE/Contents/MacOS/Mirador"
cp "$APP_DIR/.core/mirador-hook" "$BUNDLE/Contents/Helpers/mirador-hook"
cp "$APP_DIR/Resources/AppIcon.icns" "$BUNDLE/Contents/Resources/AppIcon.icns"
sed "s/@VERSION@/$VERSION/g" "$APP_DIR/Info.plist" > "$BUNDLE/Contents/Info.plist"
# Signing identity: MIRADOR_SIGN_IDENTITY, else the first « Apple Development » certificate
# (free with an Apple ID in Xcode › Settings › Accounts), else ad hoc.
IDENTITY="${MIRADOR_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null \
    | sed -n 's/.*"\(Apple Development: [^"]*\)".*/\1/p' | head -n 1)}"
BUNDLE_ID=$(/usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier" "$BUNDLE/Contents/Info.plist")
if [ -n "$IDENTITY" ]; then
    # A certificate gives a team: the keychain and the permissions recognise every build.
    codesign --force --sign "$IDENTITY" "$BUNDLE/Contents/Helpers/mirador-hook"
    codesign --force --sign "$IDENTITY" "$BUNDLE"
else
    # Ad hoc, the keychain knows the app by this build's hash only: macOS asks again for the
    # keys after every build. The permissions (screen recording, Accessibility) are kept by
    # naming the app by its identifier.
    echo "bundle.sh: no « Apple Development » certificate, signed ad hoc (the keychain will ask again)." >&2
    codesign --force --sign - "$BUNDLE/Contents/Helpers/mirador-hook"
    codesign --force --sign - --requirements "=designated => identifier \"$BUNDLE_ID\"" "$BUNDLE"
fi
echo "$BUNDLE"
