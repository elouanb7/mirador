import SwiftUI

/// Buttons of the notch, radius 8 like the window's (`.mi-go`, `.mi-notch-fill`,
/// `.mi-notch-link`): primary (the one filled button of a card, Autoriser: signal, or light ink
/// with « Bouton Autoriser : Encre »), secondary, deny (Refuser) and quiet (a text link,
/// « Ouvrir dans Cursor »). Their colors are the charter's `notch-*`, which follow « Thème de
/// l’encoche ».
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
    /// Shows a toggled option of a multiple-choice question: filled with the ink. Same size as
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
        case .primary: ThemeState.shared.inkButtons ? Palette.notchBg : Palette.onNotchSignal
        case .secondary: isSelected ? Palette.notchBg : Palette.notchInk
        case .deny: Palette.notchDanger
        case .quiet: isHovered && isEnabled ? Palette.notchInk : Palette.notchInk2
        }
    }

    private var background: Color {
        let hovered = isHovered && isEnabled
        switch variant {
        case .primary:
            return ThemeState.shared.inkButtons ? Palette.ink : Palette.notchSignal
        case .secondary:
            if isSelected { return Palette.notchInk }
            return hovered ? Palette.notchFillHover : Palette.notchFill
        case .deny:
            return hovered ? Palette.notchFillHover : Palette.notchFill
        case .quiet:
            return hovered ? Palette.notchHover : .clear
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
            .settlesSmallText()
            .frame(height: 24)
            .background(shape.fill(isHovered ? Palette.notchHover : .clear))
            .contentShape(shape)
            .opacity(configuration.isPressed ? 0.7 : 1)
            .onHover { isHovered = $0 }
    }
}
