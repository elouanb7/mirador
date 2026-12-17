import AppKit
import SwiftUI

/// The editor's own icon (Cursor, Windsurf, VS Code…), read from the app installed on the Mac.
/// A click opens the workspace there, or brings its window forward. A dot under the icon, as
/// in the Dock, when a window of the workspace is already open.
struct EditorIconButton: View {
    /// « Cursor ».
    let editorName: String
    /// The editor's bundle identifier, to find its icon; `nil`: a generic symbol.
    let bundleIdentifier: String?
    var isOpen = false
    var iconSize: CGFloat = 22
    let action: () -> Void

    @State private var isHovered = false
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        Button(action: action) {
            // The icon centred in its box (the row's middle); the dot in the bottom margin, so
            // it does not push the icon up.
            EditorIcon(bundleIdentifier: bundleIdentifier, size: iconSize)
                .padding(6)
                .overlay(alignment: .bottom) {
                    if isOpen {
                        Circle()
                            .fill(Palette.ink2)
                            .frame(width: 4, height: 4)
                            .padding(.bottom, 1)
                    }
                }
                .background(
                    RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                        .fill(isHovered && isEnabled ? Palette.controlFillHover : .clear)
                )
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(help)
        .accessibilityLabel(help)
    }

    private var help: String {
        isOpen ? tr("Ouvert dans \(editorName) · afficher la fenêtre") : tr("Ouvrir dans \(editorName)")
    }
}

/// An editor's app icon, or a generic symbol when the app is not found.
struct EditorIcon: View {
    let bundleIdentifier: String?
    var size: CGFloat = 22

    var body: some View {
        if let image = EditorIcons.icon(for: bundleIdentifier) {
            Image(nsImage: image)
                .resizable()
                .interpolation(.high)
                .frame(width: size, height: size)
                .accessibilityHidden(true)
        } else {
            Image(systemName: "arrow.up.forward.app")
                .font(.system(size: size * 0.7))
                .foregroundStyle(Palette.ink2)
                .frame(width: size, height: size)
                .accessibilityHidden(true)
        }
    }
}

/// The apps' icons (editors, AI tools), read once from Launch Services or the app's bundle.
@MainActor
enum EditorIcons {
    private static var cache: [String: NSImage?] = [:]
    private static var pathCache: [String: NSImage?] = [:]

    static func icon(for bundleIdentifier: String?) -> NSImage? {
        guard let id = bundleIdentifier, !id.isEmpty else { return nil }
        if let cached = cache[id] { return cached }
        // Mirador itself (a session it runs): the running app's icon, wherever it was launched from.
        if id == Bundle.main.bundleIdentifier { return NSApp.applicationIconImage }
        let image = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id)
            .map { NSWorkspace.shared.icon(forFile: $0.path) }
        cache[id] = image
        return image
    }

    /// The icon of the app at `path` (`/Applications/Codex.app`), nil when it is not there.
    static func icon(atPath path: String?) -> NSImage? {
        guard let path, !path.isEmpty else { return nil }
        if let cached = pathCache[path] { return cached }
        let image = FileManager.default.fileExists(atPath: path) ? NSWorkspace.shared.icon(forFile: path) : nil
        pathCache[path] = image
        return image
    }

    private static var tileCache: [String: NSImage?] = [:]

    /// An app's icon for a settings tile (`AppIconTile`): the app at `path`, else by its bundle
    /// identifier, drawn once in 8-bit sRGB at `points` × 2. macOS 26's icons may carry HDR,
    /// which would light the tile up beside its text (and turn a preview's picture grey).
    static func tileIcon(bundleIdentifier: String?, path: String?, points: CGFloat) -> NSImage? {
        let key = "\(path ?? "")|\(bundleIdentifier ?? "")|\(points)"
        if let cached = tileCache[key] { return cached }
        let image = (icon(atPath: path) ?? icon(for: bundleIdentifier)).flatMap { standard($0, points: points) }
        tileCache[key] = image
        return image
    }

    private static var ownIcon: (points: CGFloat, image: NSImage?)?

    /// The running app's icon (`NSApp.applicationIconImage`), drawn like a tile's: the update
    /// notice. Drawn once per size.
    static func standardIcon(_ image: NSImage?, points: CGFloat) -> NSImage? {
        if let ownIcon, ownIcon.points == points { return ownIcon.image }
        let drawn = image.flatMap { standard($0, points: points) }
        ownIcon = (points, drawn)
        return drawn
    }

    private static func standard(_ image: NSImage, points: CGFloat) -> NSImage? {
        let pixels = Int(points * 2)
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(
                data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        else { return nil }
        var rect = CGRect(x: 0, y: 0, width: pixels, height: pixels)
        guard let source = image.cgImage(forProposedRect: &rect, context: nil, hints: nil) else { return nil }
        context.interpolationQuality = .high
        context.draw(source, in: CGRect(x: 0, y: 0, width: pixels, height: pixels))
        guard let drawn = context.makeImage() else { return nil }
        return NSImage(cgImage: drawn, size: NSSize(width: points, height: points))
    }
}
