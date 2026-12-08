import SwiftUI

/// Buttons of the notch, radius 8 like the window's (`.mi-go`, `.mi-notch-fill`,
/// `.mi-notch-link`): primary (the one filled button of a card, Autoriser: signal, or light ink
/// with « Bouton Autoriser : Encre »), secondary, deny (Refuser) and quiet (a text link,
/// « Ouvrir dans Cursor »).
struct NotchButtonStyle: ButtonStyle {
    enum Variant {
        case primary
        case secondary
        case deny
        case quiet
    }

    enum Size {
        /// 26 pt high, 12 pt text.
        case sm
        /// 30 pt high, 13 pt text: the actions of a request card.
        case md
    }

    var variant: Variant
    var size: Size = .sm
    /// Shows a toggled option of a multiple-choice question: light fill, dark text. Same size as
    /// when off, so toggling never moves the other options.
    var isSelected = false

    func makeBody(configuration: Configuration) -> some View {
        NotchButton(configuration: configuration, variant: variant, size: size, isSelected: isSelected)
    }
}

extension ButtonStyle where Self == NotchButtonStyle {
    static func notch(_ variant: NotchButtonStyle.Variant, size: NotchButtonStyle.Size = .sm, isSelected: Bool = false) -> NotchButtonStyle {
        NotchButtonStyle(variant: variant, size: size, isSelected: isSelected)
    }
}

/// Fills and inks of the notch buttons. They do not follow the theme: the notch stays black.
enum NotchButtonColors {
    /// `rgba(255,255,255,.1)`: secondary and deny buttons.
    static let fill = Color.white.opacity(0.1)
    /// `rgba(255,255,255,.16)`: secondary and deny buttons, hovered.
    static let fillHover = Color.white.opacity(0.16)
    /// `rgba(255,255,255,.08)`: the options of a question, and links, hovered.
    static let quietHover = Color.white.opacity(0.08)
    /// `#0b0b0d`: the code of a request, sunk in its card.
    static let codeFill = Color(red: 0x0b / 255, green: 0x0b / 255, blue: 0x0d / 255)
    /// `#ff8a84` (`danger`, dark): the text of Refuser in the notch.
    static let deny = Color(red: 1, green: 0x8a / 255, blue: 0x84 / 255)
    /// `#f5f5f7` on `#000`: Autoriser in ink (`.is-ink-buttons .mi-req--notch .mi-btn--primary`).
    static let inkFill = Color(red: 0xf5 / 255, green: 0xf5 / 255, blue: 0xf7 / 255)
    static let onInkFill = Color.black
}

private struct NotchButton: View {
    let configuration: ButtonStyleConfiguration
    let variant: NotchButtonStyle.Variant
    let size: NotchButtonStyle.Size
    let isSelected: Bool

    @Environment(\.isEnabled) private var isEnabled
    @State private var isHovered = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: variant == .quiet ? 6 : 8, style: .continuous)
        return configuration.label
            .lineLimit(1)
            .font(.system(size: fontSize, weight: variant == .quiet ? .regular : .medium))
            .foregroundStyle(foreground)
            .padding(.horizontal, horizontalPadding)
            .frame(height: height)
            .background(shape.fill(background))
            .brightness(variant == .primary && isHovered && isEnabled ? 0.04 : 0)
            .contentShape(shape)
            .opacity(isEnabled ? 1 : 0.4)
            .scaleEffect(configuration.isPressed && isEnabled ? 0.98 : 1)
            .animation(.easeOut(duration: 0.12), value: isHovered)
            .onHover { isHovered = $0 }
    }

    private var height: CGFloat {
        if variant == .quiet { return 24 }
        return size == .sm ? 26 : 30
    }

    private var fontSize: CGFloat {
        if variant == .quiet { return 12 }
        return size == .sm ? 12 : 13
    }

    private var horizontalPadding: CGFloat {
        if variant == .quiet { return 6 }
        if variant == .primary { return size == .sm ? 12 : 14 }
        return size == .sm ? 10 : 12
    }

    private var foreground: Color {
        switch variant {
        case .primary: ThemeState.shared.inkButtons ? NotchButtonColors.onInkFill : Palette.onNotchSignal
        case .secondary: isSelected ? Palette.notchBg : Palette.notchInk
        case .deny: NotchButtonColors.deny
        case .quiet: isHovered && isEnabled ? Palette.notchInk : Palette.notchInk2
        }
    }

    private var background: Color {
        let hovered = isHovered && isEnabled
        switch variant {
        case .primary:
            return ThemeState.shared.inkButtons ? NotchButtonColors.inkFill : Palette.notchSignal
        case .secondary:
            if isSelected { return Palette.notchInk }
            return hovered ? NotchButtonColors.fillHover : NotchButtonColors.fill
        case .deny:
            return hovered ? NotchButtonColors.fillHover : NotchButtonColors.fill
        case .quiet:
            return hovered ? NotchButtonColors.quietHover : .clear
        }
    }
}

/// A text link of the notch (`.mi-notch-link`): « Réduire », « Ouvrir Mirador ».
struct NotchLinkButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        NotchLink(configuration: configuration)
    }
}

extension ButtonStyle where Self == NotchLinkButtonStyle {
    static var notchLink: NotchLinkButtonStyle { NotchLinkButtonStyle() }
}

private struct NotchLink: View {
    let configuration: ButtonStyleConfiguration
    @State private var isHovered = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 6, style: .continuous)
        return configuration.label
            .font(.system(size: 12))
            .lineLimit(1)
            .foregroundStyle(isHovered ? Palette.notchInk : Palette.notchInk2)
            .padding(.horizontal, 8)
            .frame(height: 24)
            .background(shape.fill(isHovered ? NotchButtonColors.quietHover : .clear))
            .contentShape(shape)
            .opacity(configuration.isPressed ? 0.7 : 1)
            .onHover { isHovered = $0 }
    }
}
