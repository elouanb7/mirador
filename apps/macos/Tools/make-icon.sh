#!/bin/sh
# Builds Resources/AppIcon.icns, the flat fallback icon, from the layered icon
# Resources/AppIcon.icon (Icon Composer). The app's real icon is AppIcon.icon, compiled by
# actool into Assets.car by bundle.sh; the .icns only serves when Assets.car is missing.
# ictool (shipped with Icon Composer, in Xcode 26 or later) renders the Default style at 1648px,
# in the installed Xcode's design generation (26 or 27: no --design-generation, which older
# ictool builds may not know); AppKit then draws it on the macOS grid (824px body in a 1024px
# canvas) at every size of an .iconset (16 to 1024, with the @2x variants), and iconutil packs them.
# Run it again after any change to AppIcon.icon. With MIRADOR_DEV=1, the same for the icon of
# « Mirador Dev », AppIconDev.icon and AppIconDev.icns.
# Usage: Tools/make-icon.sh [folder]  (the folder, optional, also receives the .iconset PNGs and
# one 1024px PNG per style: Default, Dark, ClearLight, ClearDark, TintedLight, TintedDark)
set -eu
APP_DIR=$(cd "$(dirname "$0")/.." && pwd)
NAME=AppIcon
[ -z "${MIRADOR_DEV:-}" ] || NAME=AppIconDev
ICON="$APP_DIR/Resources/$NAME.icon"
OUT="$APP_DIR/Resources/$NAME.icns"
ICTOOL="$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool"
if [ ! -x "$ICTOOL" ]; then
    echo "make-icon.sh: ictool not found ($ICTOOL). Install Xcode 26 or later." >&2
    exit 1
fi

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
ICONSET="$WORK/$NAME.iconset"
mkdir -p "$ICONSET" "$APP_DIR/Resources"

# Renders one style of the icon, full bleed (the canvas is the icon's body).
render() { # style size output
    "$ICTOOL" "$ICON" --export-image --output-file "$3" --platform macOS --rendition "$1" \
        --width "$2" --height "$2" --scale 1 >/dev/null
}
render Default 1648 "$WORK/body.png"

cat > "$WORK/render.swift" <<'SWIFT'
import AppKit
import UniformTypeIdentifiers

let arguments = CommandLine.arguments
guard arguments.count == 3,
    let body = NSImage(contentsOf: URL(fileURLWithPath: arguments[1]))
else {
    FileHandle.standardError.write("cannot read the rendered icon\n".data(using: .utf8)!)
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
        // macOS grid: an 824px body centred in a 1024px canvas.
        let unit = CGFloat(pixels) / 1024
        body.draw(in: NSRect(x: 100 * unit, y: 100 * unit, width: 824 * unit, height: 824 * unit))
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

xcrun swift "$WORK/render.swift" "$WORK/body.png" "$ICONSET"
iconutil -c icns "$ICONSET" -o "$OUT"
if [ $# -gt 0 ]; then
    mkdir -p "$1"
    cp "$ICONSET"/*.png "$1"/
    for style in Default Dark ClearLight ClearDark TintedLight TintedDark; do
        render "$style" 1024 "$1/$NAME-$style.png"
    done
fi
echo "$OUT"
