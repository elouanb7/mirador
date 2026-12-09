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

/// The editors' icons, read once from Launch Services.
@MainActor
enum EditorIcons {
    private static var cache: [String: NSImage?] = [:]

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
}
