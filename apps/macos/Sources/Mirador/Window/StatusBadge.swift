import MiradorCore
import SwiftUI

/// The shape of a state, drawn so the shape alone tells it (« tour de contrôle »): « En attente »
/// Mirador's symbol, « L'objectif », in the signal color (`MarkGlyph`: the lookout watches what
/// waits for the user; a deliberate exception to the charter's monochrome logo), « En cours » a
/// ring with one gap in the accent, « À relire » a check, « Au repos » a dash, « Erreur » a
/// triangle. Always next to its word in lists: the color never speaks alone. Nothing moves: the
/// notch's pulsing symbol is `PulsingMark`.
struct StateGlyph: View {
    let state: SessionState
    /// Point size of the text it goes with.
    var size: CGFloat = 11

    /// On a selected sidebar row (accent fill), the accent would vanish: white instead.
    @Environment(\.backgroundProminence) private var prominence

    private var ink: Color {
        prominence == .increased && state == .running ? Palette.onRun : StateColors.ink(state)
    }

    /// The glyph's box: 12 pt next to 11 pt text.
    private var box: CGFloat { Self.box(for: size) }

    /// The width the glyph takes next to text of `size`: what sits under its word starts after it.
    static func box(for size: CGFloat) -> CGFloat { (size * 1.1).rounded() }

    var body: some View {
        Group {
            switch state {
            case .waiting:
                MarkGlyph(size: box, ink: Palette.signal)
            case .running:
                let diameter = box * 0.75
                let circumference = .pi * diameter
                Circle()
                    .stroke(ink, style: StrokeStyle(lineWidth: 1.5, lineCap: .butt, dash: [circumference * 0.707, circumference * 0.293]))
                    .rotationEffect(.degrees(-90))
                    .frame(width: diameter, height: diameter)
            case .review:
                CheckShape()
                    .stroke(ink, style: StrokeStyle(lineWidth: max(1.5, box / 8), lineCap: .round, lineJoin: .round))
                    .frame(width: box, height: box)
            case .idle:
                Capsule()
                    .fill(ink)
                    .frame(width: box * 0.67, height: 1.5)
            case .error:
                Image(systemName: "exclamationmark.triangle")
                    .symbolRenderingMode(.hierarchical)
                    .font(.system(size: size, weight: .semibold))
                    .foregroundStyle(ink)
            }
        }
        .frame(width: box, height: box)
        .accessibilityHidden(true)
    }
}

/// `M3.5 8.5 l3 3 6-7` in a 16-point box.
private struct CheckShape: Shape {
    func path(in rect: CGRect) -> Path {
        let unit = rect.width / 16
        var path = Path()
        path.move(to: CGPoint(x: rect.minX + 3.5 * unit, y: rect.minY + 8.5 * unit))
        path.addLine(to: CGPoint(x: rect.minX + 6.5 * unit, y: rect.minY + 11.5 * unit))
        path.addLine(to: CGPoint(x: rect.minX + 12.5 * unit, y: rect.minY + 4.5 * unit))
        return path
    }
}

/// Colors of a state: its ink (word and shape) and the soft fill of its badge.
enum StateColors {
    static func ink(_ state: SessionState) -> Color {
        switch state {
        case .waiting: Palette.signalText
        // The system at work: the Mac's accent, apart from what rests in grey.
        case .running: Palette.run
        case .review: Palette.done
        case .idle: Palette.ink3
        case .error: Palette.danger
        }
    }

    static func fill(_ state: SessionState) -> Color {
        switch state {
        case .waiting: Palette.signalSoft
        case .running: Palette.runSoft
        case .idle: Palette.controlFill
        case .review: Palette.doneSoft
        case .error: Palette.dangerSoft
        }
    }
}

/// A state in a capsule (component `StatusBadge`): its shape and its word, « 2 en cours ».
struct StatusBadge: View {
    let state: SessionState
    /// The core's word, or a count with it (« 2 en cours »), or a kind (« Autorisation »).
    let label: String

    var body: some View {
        HStack(spacing: 5) {
            StateGlyph(state: state, size: 10)
            Text(label)
                .font(.captionText)
                .monospacedDigit()
                .foregroundStyle(state == .idle ? Palette.ink2 : StateColors.ink(state))
                .lineLimit(1)
        }
        .padding(.horizontal, 9)
        .frame(height: Theme.Size.controlSm)
        .background(Capsule().fill(StateColors.fill(state)))
        .fixedSize()
        .accessibilityElement(children: .combine)
    }
}

/// The count of what waits, in the sidebar: a figure in `signal-text`, no capsule. Only when
/// something waits.
struct SignalCount: View {
    let count: Int
    /// Charter: with ink buttons, the count is ink too.
    private var ink: Bool { ThemeState.shared.inkButtons }

    var body: some View {
        Text("\(count)")
            .font(.system(size: 12, weight: .medium, design: .monospaced))
            .foregroundStyle(ink ? Palette.ink : Palette.signalText)
            .fixedSize()
            .accessibilityLabel(tr(count, one: "\(count) demande", other: "\(count) demandes"))
    }
}
