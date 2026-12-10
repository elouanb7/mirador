import SwiftUI

/// What waits for the user, in the notch: Mirador's symbol in the signal color, the one the window
/// shows for « En attente » (`StateGlyph`). A halo leaves its ring, grows to 6 pt and fades, every
/// 1.6 s (ease-out over the first 70 %): the only thing that moves on its own in the notch. With
/// Reduce Motion it stays still.
struct PulsingMark: View {
    var color: Color = Palette.notchSignal
    var size: CGFloat = Theme.Size.notchMark

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// One pulse, in seconds.
    static let period: Double = 1.6
    /// Widest halo, in points.
    static let haloSpread: CGFloat = 6

    var body: some View {
        MarkGlyph(size: size, ink: color)
            .background {
                if !reduceMotion {
                    TimelineView(.animation(minimumInterval: 1 / 30)) { context in
                        halo(progress: Self.progress(at: context.date))
                    }
                }
            }
            .accessibilityHidden(true)
    }

    /// A band around the ring, drawn outside the frame: the symbol stays open in its middle.
    private func halo(progress: Double) -> some View {
        let spread = Self.haloSpread * progress
        // The ring's outer edge, a little inside the symbol's square (25 + 2.5 of 32 units).
        let edge = size * 27.5 / 32
        return Circle()
            .stroke(color.opacity(1 - progress), lineWidth: spread)
            .frame(width: edge + spread, height: edge + spread)
            .fixedSize()
    }

    /// Eased progress of the halo (0 → 1) at `date`; `1` (invisible) for the last 30 % of a pulse.
    static func progress(at date: Date) -> Double {
        let phase = date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: period) / period
        guard phase < 0.7 else { return 1 }
        let linear = phase / 0.7
        // CSS ease-out: cubic-bezier(0, 0, 0.58, 1), close to a quadratic ease-out.
        return 1 - (1 - linear) * (1 - linear)
    }
}

/// The rest ring of the notch (`.mi-notch-ring`): an 8 pt circle, 1.5 pt stroke in `notch-ink-2`.
struct RestRing: View {
    var color: Color = Palette.notchInk2
    var size: CGFloat = Theme.Size.notchDot

    var body: some View {
        Circle()
            .strokeBorder(color, lineWidth: 1.5)
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }
}
