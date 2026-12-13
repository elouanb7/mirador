#!/bin/sh
# Redraws the README's pictures (docs/images/*.webp) from the Mac app's previews, light and dark,
# in English, with invented data. Run it when a screen the README shows has changed, then look at
# the pictures: a sample still in French is missing from samples.en.json.
#
# It works on a copy of the repository, kept between two runs so only what changed is built again.
# The app is never opened: the copy's binary draws its views to files, with its own data folder.
#
# Needs what building the Mac app needs, plus Python 3 with Pillow.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
WORK=${README_IMAGES_DIR:-${TMPDIR:-/tmp}/mirador-readme-images}
COPY="$WORK/repo"
python3 -c "import PIL" 2>/dev/null || { echo "Pillow is missing: python3 -m pip install Pillow" >&2; exit 1; }

mkdir -p "$COPY" "$WORK/data"
rm -rf "$WORK/previews"
mkdir -p "$WORK/previews"
rsync -a --delete --exclude .git --exclude target --exclude node_modules --exclude dist \
    --exclude .build --exclude .core --exclude Mirador.app --exclude '.env*' --exclude '.claude' \
    --exclude MiradorCore.swift --exclude Sources/MiradorFFI/include "$ROOT/" "$COPY/"
python3 "$HERE/translate.py" "$COPY"

sh "$COPY/apps/macos/build-core.sh"
(cd "$COPY/apps/macos" && swift build)

export MIRADOR_LANGUAGE=en MIRADOR_DATA_DIR="$WORK/data" MIRADOR_SOCKET="$WORK/mirador.sock"
"$COPY/apps/macos/.build/debug/Mirador" --render-previews "$WORK/previews" >/dev/null
"$COPY/apps/macos/.build/debug/Mirador" --render-window-previews "$WORK/previews" >/dev/null
python3 "$HERE/convert.py" "$WORK/previews" "$ROOT/docs/images"
