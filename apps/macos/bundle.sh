#!/bin/sh
# Builds Mirador.app: the Rust core, the app, mirador-hook in Contents/Helpers and Sparkle (the
# updates) in Contents/Frameworks.
# Signed with the « Apple Development » certificate of this Mac, or with the one named by
# MIRADOR_SIGN_IDENTITY: « Developer ID Application » for a package to distribute, which
# scripts/release/notarize.sh then has Apple check. Ad hoc without a certificate.
# With MIRADOR_DEV=1, builds « Mirador Dev.app » instead, to run in place of the released app
# (dev.sh installs it): another name, identifier and icon, and no update feed.
set -eu
DEV="${MIRADOR_DEV:-}"
APP_DIR=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$APP_DIR/../.." && pwd)
"$APP_DIR/build-core.sh"
cd "$APP_DIR"
swift build -c release
BIN=$(swift build -c release --show-bin-path)
BUNDLE="$APP_DIR/Mirador.app"
ICON=AppIcon
if [ -n "$DEV" ]; then
    BUNDLE="$APP_DIR/.build/Mirador Dev.app"
    ICON=AppIconDev
fi
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/Cargo.toml" | head -1)

rm -rf "$BUNDLE"
mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Helpers" "$BUNDLE/Contents/Resources"
cp "$BIN/Mirador" "$BUNDLE/Contents/MacOS/Mirador"
cp "$APP_DIR/.core/mirador-hook" "$BUNDLE/Contents/Helpers/mirador-hook"
# Sparkle, found through the rpath @executable_path/../Frameworks (Package.swift). ditto keeps the
# framework's symbolic links.
mkdir -p "$BUNDLE/Contents/Frameworks"
ditto "$BIN/Sparkle.framework" "$BUNDLE/Contents/Frameworks/Sparkle.framework"
cp "$APP_DIR/Resources/$ICON.icns" "$BUNDLE/Contents/Resources/$ICON.icns"
# The languages macOS knows the app in (its own menus, panels, the texts of Info.plist). The
# app's texts are translated by the core's catalogs (core/locales), not by these folders.
cp -R "$APP_DIR"/Resources/*.lproj "$BUNDLE/Contents/Resources/"
# The packages' licences ask that their notice goes with every copy of the app.
mkdir -p "$BUNDLE/Contents/Resources/Licenses"
for PACKAGE in Sparkle SwiftTerm; do
    cp "$APP_DIR/.build/checkouts/$PACKAGE/LICENSE" "$BUNDLE/Contents/Resources/Licenses/$PACKAGE.txt"
done
sed "s/@VERSION@/$VERSION/g" "$APP_DIR/Info.plist" > "$BUNDLE/Contents/Info.plist"
# The build, shown in « À propos » and in bug reports: the commit, « + » when built with
# changes not committed, and the day (MiradorBuild, read by AppBuild).
BUILD=$(git -C "$ROOT" rev-parse --short=7 HEAD 2>/dev/null || echo "?")
git -C "$ROOT" diff --quiet HEAD 2>/dev/null || BUILD="$BUILD+"
DAY=$(date +%Y-%m-%d)
if [ -n "$DEV" ]; then
    # Several builds a day, from several branches: their names say which.
    BUILD="$(git -C "$ROOT" branch --show-current 2>/dev/null) $BUILD"
    DAY=$(date "+%Y-%m-%d %H:%M")
    plutil -replace CFBundleIdentifier -string app.mirador.Mirador.dev "$BUNDLE/Contents/Info.plist"
    plutil -replace CFBundleName -string "Mirador Dev" "$BUNDLE/Contents/Info.plist"
    plutil -replace CFBundleDisplayName -string "Mirador Dev" "$BUNDLE/Contents/Info.plist"
    plutil -replace CFBundleIconFile -string "$ICON" "$BUNDLE/Contents/Info.plist"
    plutil -replace CFBundleIconName -string "$ICON" "$BUNDLE/Contents/Info.plist"
    for key in SUFeedURL SUPublicEDKey SUEnableAutomaticChecks SUAutomaticallyUpdate; do
        plutil -remove "$key" "$BUNDLE/Contents/Info.plist"
    done
fi
plutil -insert MiradorBuild -string "$BUILD · $DAY" "$BUNDLE/Contents/Info.plist"
# App icon: the layered Icon Composer icon, compiled by actool into Assets.car (named by
# CFBundleIconName), so macOS draws the Default, Dark, Clear and Tinted styles from its layers.
# Its .icns (CFBundleIconFile) stays as the fallback. Without actool (Command Line Tools only,
# or an Xcode older than 26), the bundle keeps the .icns alone and loses the styles.
ICON_WORK=$(mktemp -d)
if xcrun --find actool >/dev/null 2>&1 \
    && xcrun actool "$APP_DIR/Resources/$ICON.icon" --compile "$ICON_WORK" \
        --platform macosx --target-device mac --minimum-deployment-target 26.0 \
        --app-icon "$ICON" --output-partial-info-plist "$ICON_WORK/$ICON-Info.plist" \
        --errors --warnings --output-format human-readable-text >"$ICON_WORK/actool.log" 2>&1 \
    && [ -f "$ICON_WORK/Assets.car" ]; then
    cp "$ICON_WORK/Assets.car" "$BUNDLE/Contents/Resources/Assets.car"
else
    [ -f "$ICON_WORK/actool.log" ] && cat "$ICON_WORK/actool.log" >&2
    echo "bundle.sh: actool missing or failed (needs Xcode 26 or later), $ICON.icns only: no Dark, Clear or Tinted icon." >&2
    /usr/libexec/PlistBuddy -c "Delete :CFBundleIconName" "$BUNDLE/Contents/Info.plist"
fi
rm -rf "$ICON_WORK"
# Signing identity: MIRADOR_SIGN_IDENTITY, else the first « Apple Development » certificate
# (free with an Apple ID in Xcode › Settings › Accounts), else ad hoc. By its fingerprint: two
# certificates may have the same name, which codesign refuses as ambiguous.
IDENTITY="${MIRADOR_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null \
    | sed -n 's/.*) \([0-9A-F]\{40\}\) "Apple Development: .*/\1/p' | head -n 1)}"
BUNDLE_ID=$(/usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier" "$BUNDLE/Contents/Info.plist")
# Sparkle comes signed by its authors: signed again with the app's identity, from the inside out
# (no --deep), each helper keeping its entitlements.
sign_sparkle() {
    SPARKLE="$BUNDLE/Contents/Frameworks/Sparkle.framework"
    for part in XPCServices/Installer.xpc XPCServices/Downloader.xpc Autoupdate Updater.app; do
        if [ -e "$SPARKLE/Versions/B/$part" ]; then
            codesign --force --sign "$@" --preserve-metadata=entitlements "$SPARKLE/Versions/B/$part"
        fi
    done
    codesign --force --sign "$@" "$SPARKLE"
}
if [ -n "$IDENTITY" ]; then
    # A certificate gives a team: the keychain and the permissions recognise every build.
    # The hardened runtime, which notarization requires: on this Mac's builds too, so that what it
    # refuses shows before a release. Apple's timestamp (network) for a Developer ID only.
    TIMESTAMP=--timestamp=none
    if security find-identity -v -p codesigning | grep -F -- "$IDENTITY" \
        | grep -q '"Developer ID Application: '; then
        TIMESTAMP=--timestamp
    fi
    sign_sparkle "$IDENTITY" --options runtime "$TIMESTAMP"
    codesign --force --sign "$IDENTITY" --options runtime "$TIMESTAMP" \
        "$BUNDLE/Contents/Helpers/mirador-hook"
    codesign --force --sign "$IDENTITY" --options runtime "$TIMESTAMP" \
        --entitlements "$APP_DIR/Mirador.entitlements" "$BUNDLE"
else
    # Ad hoc, the keychain knows the app by this build's hash only: macOS asks again for the
    # keys after every build. The permissions (screen recording, Accessibility) are kept by
    # naming the app by its identifier.
    echo "bundle.sh: no « Apple Development » certificate, signed ad hoc (the keychain will ask again)." >&2
    sign_sparkle -
    codesign --force --sign - "$BUNDLE/Contents/Helpers/mirador-hook"
    codesign --force --sign - --requirements "=designated => identifier \"$BUNDLE_ID\"" "$BUNDLE"
fi
echo "$BUNDLE"
