import Foundation

/// Thin scroll bars that show while scrolling, over the content, as with a trackpad. With a mouse
/// plugged in, macOS would give every list the old wide bar, always there, which takes its room
/// from the content (« Selon la souris ou le trackpad », its default). « Toujours », picked by the
/// user in the system's settings, still wins.
enum ScrollBars {
    private static let key = "AppleShowScrollBars"

    /// Before the first window: AppKit reads the setting then. For this app alone, nothing is
    /// written.
    static func useThin() {
        let defaults = UserDefaults.standard
        guard defaults.string(forKey: key) != "Always" else { return }
        var arguments = defaults.volatileDomain(forName: UserDefaults.argumentDomain)
        arguments[key] = "WhenScrolling"
        defaults.setVolatileDomain(arguments, forName: UserDefaults.argumentDomain)
    }
}
