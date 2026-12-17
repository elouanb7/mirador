#!/bin/sh
# Mirador's disk image: the app and a link to Applications, in a laid-out window (background with
# an arrow, icons in place, Mirador's icon on the volume). dmgbuild writes the window's layout
# itself: no Finder, no AppleScript, the same on GitHub's Macs and here.
# usage: scripts/release/disk-image.sh <Mirador.app> <out.dmg>
set -eu

app=$1
out=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
art="$root/apps/macos/Resources/DiskImage"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

python3 -m venv "$work/venv"
"$work/venv/bin/pip" install --quiet --disable-pip-version-check --only-binary :all: \
  --require-hashes -r "$root/scripts/release/dmg-requirements.txt"

# One picture, two resolutions: sharp on a Retina screen.
tiffutil -cathidpicheck "$art/background.png" "$art/background@2x.png" -out "$work/background.tiff"

rm -f "$out"
"$work/venv/bin/dmgbuild" -s "$root/scripts/release/dmg-settings.py" \
  -D app="$app" -D icon="$root/apps/macos/Resources/AppIcon.icns" -D background="$work/background.tiff" \
  Mirador "$out"
hdiutil verify "$out"

# The app comes out of the image as it went in: signed (and notarized, when it was).
mount="$work/mount"
mkdir "$mount"
hdiutil attach -nobrowse -readonly -mountpoint "$mount" "$out" > /dev/null
trap 'hdiutil detach "$mount" > /dev/null 2>&1 || true; rm -rf "$work"' EXIT
codesign --verify --deep --strict "$mount/$(basename "$app")"
ls -la "$mount"
