import SwiftUI

/// Buttons of the window (component `Button`), corners of 8 pt: primary (Autoriser, the one filled
/// signal button of a card, or ink with « Style du bouton Autoriser : Encre »), accent (the main
/// action of a screen without a request), secondary, deny (Refuser) and quiet (Ouvrir dans
/// Cursor, links).
struct WindowButtonStyle: ButtonStyle {
    enum Variant {
        case primary
        case accent
        case secondary
        case deny
        case quiet
        /// Ink fill (`.mi-go`): the main action of a screen that must not borrow the one color,
        /// « Lancer avec Claude », « Terminer et connecter Claude Code ».
        case ink
    }

    enum Size {
        /// `control-sm`: 22 pt high, 12 pt text. Rows of a list, compact cards.
        case sm
        /// `control-md`: 28 pt high, 13 pt text.
        case md
    }

    var variant: Variant
    var size: Size = .md
    /// A toggled option of a multiple-choice question: accent fill, same size as when off.
    var isSelected = false

    func makeBody(configuration: Configuration) -> some View {
        WindowButton(configuration: configuration, variant: variant, size: size, isSelected: isSelected)
    }
}

extension ButtonStyle where Self == WindowButtonStyle {
    static func window(
        _ variant: WindowButtonStyle.Variant,
        size: WindowButtonStyle.Size = .md,
        isSelected: Bool = false
    ) -> WindowButtonStyle {
        WindowButtonStyle(variant: variant, size: size, isSelected: isSelected)
    }
}

private struct WindowButton: View {
    let configuration: ButtonStyleConfiguration
    let variant: WindowButtonStyle.Variant
    let size: WindowButtonStyle.Size
    let isSelected: Bool

    @Environment(\.isEnabled) private var isEnabled
    @State private var isHovered = false

    var body: some View {
        configuration.label
            .labelStyle(WindowButtonLabelStyle())
            .lineLimit(1)
            .font(.system(size: size == .sm ? 12 : 13, weight: isFilled ? .medium : .regular))
            .foregroundStyle(foreground)
            .padding(.horizontal, horizontalPadding)
            .settlesSmallText(size == .sm)
            .frame(height: size == .sm ? Theme.Size.controlMd : 30)
            .background(shape.fill(background))
            .brightness(isFilled && isHovered && isEnabled ? 0.04 : 0)
            .contentShape(shape)
            .opacity(isEnabled ? 1 : 0.4)
            .scaleEffect(configuration.isPressed && isEnabled ? 0.98 : 1)
            .animation(.easeOut(duration: 0.12), value: isHovered)
            .onHover { isHovered = $0 }
    }

    private var shape: RoundedRectangle {
        RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
    }

    private var isFilled: Bool {
        variant == .primary || variant == .accent || variant == .ink || isSelected
    }

    private var horizontalPadding: CGFloat {
        if variant == .quiet { return 6 }
        return size == .sm ? 11 : 14
    }

    private var foreground: Color {
        if isSelected { return Palette.onRun }
        switch variant {
        case .primary: return ThemeState.shared.inkButtons ? Palette.paper : Palette.onSignal
        case .accent: return Palette.onRun
        case .secondary: return Palette.ink
        case .deny: return Palette.danger
        // Links stay quiet: the one color is for what waits and what runs.
        case .quiet: return isHovered && isEnabled ? Palette.ink : Palette.ink2
        case .ink: return Palette.paper
        }
    }

    private var background: Color {
        if isSelected { return Palette.run }
        let hovered = isHovered && isEnabled
        switch variant {
        // `.is-ink-buttons .mi-btn--primary { background: var(--ink); color: var(--paper) }`.
        case .primary: return ThemeState.shared.inkButtons ? Palette.ink : Palette.signal
        case .accent: return Palette.run
        case .secondary: return hovered ? Palette.controlFillHover : Palette.controlFill
        case .deny: return hovered ? Palette.dangerSoft : Palette.controlFill
        case .quiet: return .clear
        case .ink: return Palette.ink
        }
    }
}

/// Icon then title, 6 pt apart, icon at the size of the text.
private struct WindowButtonLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 6) {
            configuration.icon
                .symbolRenderingMode(.hierarchical)
                .imageScale(.small)
            configuration.title
        }
    }
}

/// A project pill of the command bar (`.mi-chip`): 24 pt capsule, accent when chosen. With only
/// an icon: a disc of the same height.
struct ChipButtonStyle: ButtonStyle {
    var isOn: Bool
    var isIcon = false

    func makeBody(configuration: Configuration) -> some View {
        Chip(configuration: configuration, isOn: isOn, isIcon: isIcon)
    }

    private struct Chip: View {
        let configuration: ButtonStyleConfiguration
        let isOn: Bool
        let isIcon: Bool
        @State private var isHovered = false

        var body: some View {
            configuration.label
                .font(.system(size: 12, weight: .medium))
                .lineLimit(1)
                .foregroundStyle(isOn ? Palette.onRun : Palette.ink)
                .padding(.horizontal, isIcon ? 0 : 10)
                .settlesSmallText(!isIcon)
                .frame(width: isIcon ? 24 : nil, height: 24)
                .background(
                    Capsule().fill(isOn ? Palette.run : (isHovered ? Palette.controlFillHover : Palette.controlFill))
                )
                .contentShape(Capsule())
                .scaleEffect(configuration.isPressed ? 0.98 : 1)
                .onHover { isHovered = $0 }
                .accessibilityAddTraits(isOn ? .isSelected : [])
        }
    }
}
