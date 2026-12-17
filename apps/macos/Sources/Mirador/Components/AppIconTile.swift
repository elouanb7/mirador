import AppKit
import SwiftUI

/// An app's own icon in a square tile (Réglages › Éditeurs, Outils d’IA), read from the app on
/// the Mac: its path first, then its bundle identifier. Without the app, the name's initials on
/// a sunken tile. Mirador ships no other app's logo: the icons come from the apps installed.
struct AppIconTile: View {
    /// « Cursor », « Claude Code ».
    let name: String
    /// nil: the initials, whatever is installed.
    var bundleIdentifier: String?
    var appPath: String?
    var size: CGFloat = 28

    var body: some View {
        if let image = EditorIcons.tileIcon(bundleIdentifier: bundleIdentifier, path: appPath, points: size + 6) {
            // An app icon keeps a transparent margin around its shape: drawn a little larger, it
            // weighs as much as the tile beside it.
            Image(nsImage: image)
                .resizable()
                .interpolation(.high)
                .frame(width: size + 6, height: size + 6)
                .frame(width: size, height: size)
                .accessibilityHidden(true)
        } else {
            Text(Self.initials(of: name))
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink2)
                .frame(width: size, height: size)
                .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous)))
                .overlay(RoundedRectangle(cornerRadius: 7, style: .continuous).strokeBorder(Palette.line, lineWidth: 1))
                .accessibilityHidden(true)
        }
    }

    /// « Cursor » → « C », « VS Code » and « Visual Studio Code » → « VS ».
    static func initials(of name: String) -> String {
        let words = name.split(separator: " ").map(String.init)
        guard let first = words.first else { return "" }
        if first.count <= 3, first == first.uppercased() { return first }
        if words.count >= 3, let second = words.dropFirst().first, second.first?.isUppercase == true {
            return String(first.prefix(1) + second.prefix(1)).uppercased()
        }
        return String(first.prefix(1)).uppercased()
    }
}
