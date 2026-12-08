#!/bin/sh
# Builds Resources/AppIcon.icns from the charter's app icon,
# docs/charte/logos/mirador-objectif-app-icon.svg (1024px on the macOS grid).
# AppKit renders the SVG itself (NSImage reads SVG), at every size of an .iconset (16 to 1024,
# with the @2x variants), then iconutil packs them. Run it again after any change to the SVG.
# Usage: Tools/make-icon.sh [folder]  (the folder, optional, also receives the PNGs, to check them)
set -eu
APP_DIR=$(cd "$(dirname "$0")/.." && pwd)
ROOT=$(cd "$APP_DIR/../.." && pwd)
SVG="$ROOT/docs/charte/logos/mirador-objectif-app-icon.svg"
OUT="$APP_DIR/Resources/AppIcon.icns"

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET" "$APP_DIR/Resources"

cat > "$WORK/render.swift" <<'SWIFT'
import AppKit
import UniformTypeIdentifiers

let arguments = CommandLine.arguments
guard arguments.count == 3,
    let svg = NSImage(contentsOf: URL(fileURLWithPath: arguments[1]))
else {
    FileHandle.standardError.write("cannot read the SVG\n".data(using: .utf8)!)
    exit(1)
}
let iconset = URL(fileURLWithPath: arguments[2])
let sRGB = CGColorSpace(name: CGColorSpace.sRGB)!

// iconutil's names: icon_<points>x<points>[@2x].png
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let pixels = points * scale
        let context = CGContext(
            data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0,
            space: sRGB, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.interpolationQuality = .high
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
        svg.draw(in: NSRect(x: 0, y: 0, width: pixels, height: pixels))
        NSGraphicsContext.restoreGraphicsState()

        let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
        let destination = CGImageDestinationCreateWithURL(
            iconset.appendingPathComponent(name) as CFURL, UTType.png.identifier as CFString, 1,
            nil)!
        CGImageDestinationAddImage(destination, context.makeImage()!, nil)
        guard CGImageDestinationFinalize(destination) else { exit(1) }
    }
}
SWIFT

xcrun swift "$WORK/render.swift" "$SVG" "$ICONSET"
iconutil -c icns "$ICONSET" -o "$OUT"
if [ $# -gt 0 ]; then
    mkdir -p "$1"
    cp "$ICONSET"/*.png "$1"/
fi
echo "$OUT"
