import SwiftUI

/// The symbol, « L'objectif » (component `Mark` of the charter): a thin ring on a 64-unit grid
/// (radius 25, 5 units thick), a round lens in the middle (radius 12) and a glint at the top left
/// (radius 3.5 at 27.4, 27.4).
struct Mark: View {
    enum Tone {
        /// Orange lens, ink ring, white glint: app icon and brand files, on a light background.
        case brand
        /// Orange lens, light ring, white glint: brand files on a dark background.
        case brandReverse
        /// One ink, hollow glint: in the app, on a light or system background.
        case mono
        /// One light ink (#f5f5f7), hollow glint: in the notch and on dark backgrounds.
        case monoReverse
    }

    var size: CGFloat = 32
    var tone: Tone = .monoReverse
    /// Spoken by VoiceOver; without it the symbol is decorative.
    var label: String? = nil

    var body: some View {
        let unit = size / 64
        ZStack {
            MarkRing()
                .stroke(ringColor, lineWidth: 5 * unit)
            if isMono {
                // The glint is cut out of the lens, so the background shows through.
                MarkLens(cutsGlint: true)
                    .fill(lensColor, style: FillStyle(eoFill: true))
            } else {
                MarkLens(cutsGlint: false)
                    .fill(lensColor)
                MarkGlint()
                    .fill(Color.white)
            }
        }
        .frame(width: size, height: size)
        .accessibilityElement()
        .accessibilityHidden(label == nil)
        .accessibilityLabel(label ?? "")
        .accessibilityAddTraits(.isImage)
    }

    private var isMono: Bool { tone == .mono || tone == .monoReverse }

    private var ringColor: Color {
        switch tone {
        case .brand, .mono: Palette.ink
        case .brandReverse, .monoReverse: Mark.reverseInk
        }
    }

    private var lensColor: Color {
        switch tone {
        case .brand, .brandReverse: Palette.brandVermillon
        case .mono: Palette.ink
        case .monoReverse: Mark.reverseInk
        }
    }

    /// The light ink of the reverse versions (`.mi-mark.is-reverse`), in both appearances.
    private static let reverseInk = Color(red: 0xf5 / 255, green: 0xf5 / 255, blue: 0xf7 / 255)
}

/// Draws a circle given in the 64-unit grid of the symbol, scaled to the frame.
private func gridCircle(in rect: CGRect, x: CGFloat, y: CGFloat, radius: CGFloat) -> CGRect {
    let unit = min(rect.width, rect.height) / 64
    let origin = CGPoint(x: rect.midX - 32 * unit, y: rect.midY - 32 * unit)
    return CGRect(
        x: origin.x + (x - radius) * unit,
        y: origin.y + (y - radius) * unit,
        width: 2 * radius * unit,
        height: 2 * radius * unit
    )
}

private struct MarkRing: Shape {
    func path(in rect: CGRect) -> Path {
        Path(ellipseIn: gridCircle(in: rect, x: 32, y: 32, radius: 25))
    }
}

private struct MarkLens: Shape {
    var cutsGlint: Bool

    func path(in rect: CGRect) -> Path {
        var path = Path(ellipseIn: gridCircle(in: rect, x: 32, y: 32, radius: 12))
        if cutsGlint {
            path.addEllipse(in: gridCircle(in: rect, x: 27.4, y: 27.4, radius: 3.5))
        }
        return path
    }
}

private struct MarkGlint: Shape {
    func path(in rect: CGRect) -> Path {
        Path(ellipseIn: gridCircle(in: rect, x: 27.4, y: 27.4, radius: 3.5))
    }
}

// MARK: - Small sizes

/// The symbol at the size of a state's shape (`StateGlyph`, « En attente »): one ink, the glint
/// cut out. Next to 11 pt text the charter's 5-unit ring would be under a point thick, so it keeps
/// 1.25 pt at least; the glint goes when it would cover less than two pixels (12 pt on a 1x
/// screen), where it only blurs the lens.
struct MarkGlyph: View {
    var size: CGFloat
    var ink: Color = Palette.signal

    @Environment(\.displayScale) private var displayScale

    var body: some View {
        ZStack {
            MarkRing()
                .stroke(ink, lineWidth: Self.ringWidth(size: size))
            MarkLens(cutsGlint: Self.showsGlint(size: size, scale: displayScale))
                .fill(ink, style: FillStyle(eoFill: true))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    /// The ring's thickness: the charter's 5 units, never under 1.25 pt.
    static func ringWidth(size: CGFloat) -> CGFloat {
        max(5 * size / 64, 1.25)
    }

    /// The glint (7 units across) is drawn when it covers two pixels at least.
    static func showsGlint(size: CGFloat, scale: CGFloat) -> Bool {
        7 * size / 64 * scale >= 2
    }

    /// The lens, with its glint cut out or not (even-odd fill), in a `size` square.
    static func lensPath(size: CGFloat, glint: Bool) -> Path {
        MarkLens(cutsGlint: glint).path(in: CGRect(x: 0, y: 0, width: size, height: size))
    }

    /// The ring as « En cours » draws it, with one gap, here facing the glint (top left, y
    /// down): the light comes in where the ring opens. `gap` in degrees.
    static func openRingPath(size: CGFloat, gap: Double = 100) -> Path {
        let rect = CGRect(x: 0, y: 0, width: size, height: size)
        let circle = gridCircle(in: rect, x: 32, y: 32, radius: 25)
        let facing = -135.0
        var path = Path()
        path.addArc(
            center: CGPoint(x: circle.midX, y: circle.midY),
            radius: circle.width / 2,
            startAngle: .degrees(facing + gap / 2),
            endAngle: .degrees(facing - gap / 2 + 360),
            clockwise: false
        )
        return path
    }
}
