#!/bin/sh
# Builds the Rust core for the macOS app: the static library, its C header and the Swift
# bindings (UniFFI). Run it before `swift build`, and again after any change in core/ or ffi/.
set -eu
export MACOSX_DEPLOYMENT_TARGET=26.0
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
APP="$ROOT/apps/macos"
OUT="$APP/.core"
cd "$ROOT"

cargo build --release -p mirador-ffi -p mirador-hook
rm -rf "$OUT/bindings"
cargo run --release -q -p mirador-ffi --features bindgen --bin uniffi-bindgen -- \
    generate --library target/release/libmirador_ffi.dylib --language swift --out-dir "$OUT/bindings"

# Only the static library in the search path: the app must not depend on the dylib.
mkdir -p "$OUT/lib"
cp target/release/libmirador_ffi.a "$OUT/lib/"
cp target/release/mirador-hook "$OUT/"

# The generated files are not in git: a fresh clone has no include folder yet.
mkdir -p "$APP/Sources/MiradorFFI/include"
cp "$OUT/bindings/mirador_ffiFFI.h" "$APP/Sources/MiradorFFI/include/"
cp "$OUT/bindings/mirador_ffiFFI.modulemap" "$APP/Sources/MiradorFFI/include/module.modulemap"
cp "$OUT/bindings/mirador_ffi.swift" "$APP/Sources/MiradorCore/MiradorCore.swift"
echo "Core ready: $OUT"
