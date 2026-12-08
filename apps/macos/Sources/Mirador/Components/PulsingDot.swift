import SwiftUI

/// The signal dot of the notch (`.mi-notch-dot`): a full orange dot whose halo grows from 0 to
/// 6 pt and fades, every 1.6 s (ease-out over the first 70 %). With Reduce Motion it stays still.
/// Square, it is the notch's waiting shape (the window's lists show the symbol, `StateGlyph`),
/// pulsing: the only thing that moves on its own in the notch.
struct PulsingDot: View {
    var color: Color = Palette.notchSignal
    var size: CGFloat = Theme.Size.notchDot
    var isSquare = false

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// One pulse, in seconds.
    static let period: Double = 1.6
    /// Widest halo, in points.
    static let haloSpread: CGFloat = 6

    var body: some View {
        Group {
            if reduceMotion {
                dot(progress: nil)
            } else {
                TimelineView(.animation(minimumInterval: 1 / 30)) { context in
                    dot(progress: Self.progress(at: context.date))
                }
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    private func dot(progress: Double?) -> some View {
        RoundedRectangle(cornerRadius: corner(spread: 0), style: .continuous)
            .fill(color)
            .frame(width: size, height: size)
            .background {
                if let progress {
                    // The halo is drawn outside the frame, like a CSS box-shadow.
                    let spread = Self.haloSpread * progress
                    RoundedRectangle(cornerRadius: corner(spread: spread), style: .continuous)
                        .fill(color.opacity(1 - progress))
                        .frame(width: size + 2 * spread, height: size + 2 * spread)
                }
            }
    }

    /// A circle, or a square with 2 pt corners (8 pt) whose halo keeps the same rounding.
    private func corner(spread: CGFloat) -> CGFloat {
        isSquare ? size / 4 + spread : size / 2 + spread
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
