#!/bin/sh
# Builds the work in progress as « Mirador Dev.app » and puts it in /Applications, next to the
# released Mirador. Opened, it takes the released app's place (which comes back when it quits) and
# works on a copy of its data: see Sources/Mirador/System/DevBuild.swift.
# Already running, it offers to relaunch on the new build.
set -eu
APP_DIR=$(cd "$(dirname "$0")" && pwd)
INSTALLED="/Applications/Mirador Dev.app"
MIRADOR_DEV=1 "$APP_DIR/bundle.sh"
# Copied next to its final place first: the app is missing for an instant only.
STAGED="/Applications/.Mirador Dev.new.app"
rm -rf "$STAGED"
ditto "$APP_DIR/.build/Mirador Dev.app" "$STAGED"
rm -rf "$INSTALLED"
mv "$STAGED" "$INSTALLED"
echo "Installed: $INSTALLED (open it, or « Relancer » in it when it is already open)"
