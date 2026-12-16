import AppKit
import SwiftUI

// Colors that name a thing rather than a state, on the Linear page only: a label, a state, a
// team, a project. They come from Linear as `#rrggbb`; the orange of « En attente » keeps
// meaning « à toi ».

extension Color {
    /// `#rrggbb`, with or without the dash; gray when it cannot be read.
    init(tint hex: String) {
        self = NSColor(hex: hex).map { Color(nsColor: $0) } ?? Palette.ink3
    }

    /// White text would not read on it.
    var isPale: Bool {
        guard let color = NSColor(self).usingColorSpace(.sRGB) else { return false }
        return 0.299 * color.redComponent + 0.587 * color.greenComponent + 0.114 * color.blueComponent > 0.62
    }
}

/// A dot of the thing's color, ringed so that a color close to the panel's still shows.
struct TintDot: View {
    let color: Color
    var size: CGFloat = 8

    var body: some View {
        Circle()
            .fill(color)
            .overlay(Circle().strokeBorder(Palette.line, lineWidth: 0.5))
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}

/// A name with its color: the dot, then the words in ink on a light wash of the color (readable
/// whatever the color).
struct TintChip: View {
    enum Size {
        /// 18 pt high, 11 pt text: on a card, in a row.
        case small
        /// 22 pt high, 12 pt text: in a detail panel.
        case regular
    }

    let title: String
    let color: Color
    var size = Size.small

    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        HStack(spacing: size == .small ? 4 : 5) {
            TintDot(color: color, size: size == .small ? 7 : 8)
            Text(title)
                .font(.system(size: size == .small ? 11 : 12, weight: .medium))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.tail)
        }
        .padding(.leading, size == .small ? 6 : 7)
        .padding(.trailing, size == .small ? 7 : 9)
        .frame(height: size == .small ? 18 : 22)
        .background(Capsule().fill(color.opacity(colorScheme == .dark ? 0.2 : 0.13)))
        .accessibilityElement(children: .combine)
    }
}

/// A person, as a gray disc with their initials: Linear's colors for people say nothing.
struct InitialsBadge: View {
    let initials: String
    var size: CGFloat = 20

    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        Text(initials)
            .font(.system(size: size * 0.42, weight: .semibold))
            .foregroundStyle(Palette.ink)
            .lineLimit(1)
            .minimumScaleFactor(0.6)
            .frame(width: size, height: size)
            // Opaque: several overlap in a filter's button.
            .background(Circle().fill(Color(white: colorScheme == .dark ? 0.36 : 0.84)))
            .accessibilityHidden(true)
    }
}
