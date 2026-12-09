import AppKit
import MiradorCore
import Observation
import SwiftUI

/// What the settings change in the drawing: « Couleur », « Verre », the style of the Allow
/// button, the number of requests in the expanded notch.
///
/// The app delegate calls `apply` on every change of state. Views read it in `body` (through
/// `Palette.signal…`, the button styles and the notch), so SwiftUI redraws them when it changes.
@MainActor
@Observable
final class ThemeState {
    static let shared = ThemeState()

    /// The chosen signal color and the colors the core derives from it, light and dark.
    /// nil: the charter's orange (`Palette` keeps its tokens). Following the Mac's accent, the
    /// core's palettes from it (the charter's orange for Graphite).
    private(set) var signal: (light: SignalPalette, dark: SignalPalette)?
    /// « Style du bouton Autoriser : Encre »: Autoriser in ink instead of the signal color.
    private(set) var inkButtons = false
    /// Requests shown in the expanded notch (1 to 5); the others are counted below them.
    private(set) var notchCards = NotchView.maxCards
    /// « Verre : Aussi le contenu »: the page lets the blurred desktop through and the panels
    /// are glass. The Mac's « Réduire la transparence » wins (`Surfaces`).
    private(set) var glassContent = true

    /// The colors built from `signal`, once per change rather than on every read.
    @ObservationIgnored private var colors: SignalColors?

    /// The accent the core derives from « Couleur » (the same color as the signal); nil before
    /// the core answers, then the Mac's accent.
    private(set) var accent: (light: SignalPalette, dark: SignalPalette)?
    @ObservationIgnored private var accentFamily: AccentColors?

    /// The accent family for `Palette.run…`; nil: the Mac's accent color. Reading it in `body`
    /// subscribes the view to the accent color.
    var accentColors: AccentColors? {
        _ = accent
        return accentFamily
    }

    /// The signal family for `Palette`; nil: the charter's tokens. Reading it in `body`
    /// subscribes the view to the signal color.
    var signalColors: SignalColors? {
        _ = signal
        return colors
    }

    /// Takes the core's settings and its palettes (`AppModel.signalPalette(dark:)`). Only what
    /// changed is written, so views redraw only when the look changes.
    func apply(
        settings: SettingsView,
        light: SignalPalette?,
        dark: SignalPalette?,
        accentLight: SignalPalette? = nil,
        accentDark: SignalPalette? = nil
    ) {
        let chosenAccent = accentLight.flatMap { light in accentDark.map { (light: light, dark: $0) } }
        if chosenAccent?.light != accent?.light || chosenAccent?.dark != accent?.dark {
            accentFamily = chosenAccent.map { AccentColors(light: $0.light, dark: $0.dark) }
            accent = chosenAccent
        }

        let chosen: (light: SignalPalette, dark: SignalPalette)?
        // A swatch, or the Mac's accent (`followSystemAccent`): the core's colors.
        if settings.signalColor != nil || settings.followSystemAccent, let light, let dark {
            chosen = (light, dark)
        } else {
            chosen = nil
        }
        if chosen?.light != signal?.light || chosen?.dark != signal?.dark {
            colors = chosen.map { SignalColors(light: $0.light, dark: $0.dark) }
            signal = chosen
        }

        let ink = settings.allowButtonStyle == .ink
        if ink != inkButtons { inkButtons = ink }

        let cards = min(max(Int(settings.notchCards), 1), 5)
        if cards != notchCards { notchCards = cards }

        if settings.glassContent != glassContent { glassContent = settings.glassContent }
    }
}

/// The accent family of `Palette` (`run`, `run-soft`, `on-run`), built from a chosen color the
/// way the signal's is: the fill, its soft background, and the text on the fill.
struct AccentColors {
    let run: Color
    let runSoft: Color
    let onRun: Color

    init(light: SignalPalette, dark: SignalPalette) {
        run = SignalColors.dynamic(light: light.signal, dark: dark.signal)
        runSoft = SignalColors.dynamic(light: light.signalSoft, dark: dark.signalSoft)
        onRun = SignalColors.dynamic(light: light.onSignal, dark: dark.onSignal)
    }
}

/// The signal family of `Palette`, built from a chosen color: each follows the Mac's appearance.
/// The notch keeps its black in both themes, so its signal is the color itself, as in the
/// charter's prototype (`--notch-signal: accent`).
struct SignalColors {
    let signal: Color
    let onSignal: Color
    let signalSoft: Color
    let signalText: Color
    let notchSignal: Color
    let onNotchSignal: Color

    init(light: SignalPalette, dark: SignalPalette) {
        signal = Self.dynamic(light: light.signal, dark: dark.signal)
        onSignal = Self.dynamic(light: light.onSignal, dark: dark.onSignal)
        signalSoft = Self.dynamic(light: light.signalSoft, dark: dark.signalSoft)
        signalText = Self.dynamic(light: light.signalText, dark: dark.signalText)
        notchSignal = Self.dynamic(light: dark.signal, dark: dark.signal)
        onNotchSignal = Self.dynamic(light: dark.onSignal, dark: dark.onSignal)
    }

    /// Magenta for a value the core would never send, so it shows.
    static func dynamic(light: String, dark: String) -> Color {
        let lightColor = NSColor(hex: light) ?? .magenta
        let darkColor = NSColor(hex: dark) ?? .magenta
        let color = NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? darkColor : lightColor
        }
        return Color(nsColor: color)
    }
}

extension NSColor {
    /// `#rrggbb` (the core's format), in sRGB.
    convenience init?(hex: String) {
        let digits = hex.hasPrefix("#") ? hex.dropFirst() : Substring(hex)
        guard digits.count == 6, let value = UInt32(digits, radix: 16) else { return nil }
        self.init(
            srgbRed: CGFloat((value >> 16) & 0xff) / 255,
            green: CGFloat((value >> 8) & 0xff) / 255,
            blue: CGFloat(value & 0xff) / 255,
            alpha: 1)
    }
}
