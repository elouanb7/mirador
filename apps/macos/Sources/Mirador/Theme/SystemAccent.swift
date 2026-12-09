import AppKit

/// « Couleur d'accent du Mac »: hands the Mac's accent color to the core, which derives the
/// signal and accent palettes from it (the core does not read the system). Sent at start, when
/// the user picks another accent in Réglages Système › Apparence (`systemColorsDidChange`), and
/// when Mirador comes back to the front, in case a change went unannounced. The core only tells
/// the app when the color really changed.
@MainActor
final class SystemAccent {
    private let onChange: (String?) -> Void
    private var observers: [NSObjectProtocol] = []

    init(onChange: @escaping (String?) -> Void) {
        self.onChange = onChange
        let center = NotificationCenter.default
        observers = [NSColor.systemColorsDidChangeNotification, NSApplication.didBecomeActiveNotification].map { name in
            center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated { self?.send() }
            }
        }
        send()
    }

    isolated deinit {
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
    }

    private func send() {
        onChange(Self.hex)
    }

    /// The accent as `#rrggbb` in sRGB, as the light appearance draws it: the core derives the
    /// dark theme's from the same color. With « Multicolore », the system's blue (Mirador
    /// declares no accent of its own).
    static var hex: String? {
        var resolved: NSColor?
        NSAppearance(named: .aqua)?.performAsCurrentDrawingAppearance {
            resolved = NSColor.controlAccentColor.usingColorSpace(.sRGB)
        }
        guard let color = resolved else { return nil }
        let channel = { (value: CGFloat) in Int((min(max(value, 0), 1) * 255).rounded()) }
        return String(
            format: "#%02x%02x%02x",
            channel(color.redComponent), channel(color.greenComponent), channel(color.blueComponent))
    }
}
