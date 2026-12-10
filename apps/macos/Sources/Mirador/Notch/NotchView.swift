import MiradorCore
import SwiftUI

/// Where the notch sits: the hardware notch of the screen, in points.
struct NotchGeometry: Equatable, Sendable {
    /// Width of the hardware notch; `0` on a Mac without notch.
    var hardwareNotchWidth: CGFloat
    /// Height of the hardware notch (the menu bar height on a Mac without notch).
    var notchHeight: CGFloat

    var hasHardwareNotch: Bool { hardwareNotchWidth > 0 }
}

/// What the user asked for in the notch. Mirador never answers a request without one of these.
enum NotchAction: Equatable, Sendable {
    case expand
    case collapse
    case allow(Int64)
    /// Adds `request.rules[rule]`, then allows.
    case always(Int64, rule: UInt32)
    case deny(Int64)
    /// Question text → chosen label (several labels joined with ", ").
    case answer(Int64, [String: String])
    case open(Int64)
    /// A button of a terminal's screen (`RequestKind.terminal`): the request card's id and the
    /// button's index. Its key goes to the session's terminal.
    case terminal(Int64, action: Int)
    /// « Ouvrir Mirador »: the window, in front.
    case openWindow
}

/// The notch (`Encoche`): collapsed around the hardware notch (nothing at rest, the waiting
/// square and the count while something waits), or expanded below it with the requests as strips
/// (« Cartes affichées », 1 to 5), then a session at work and the way to the window. It sizes
/// itself (fixed width per state, height of its content when expanded) and draws nothing outside
/// its shape but the shadow. Its colors follow « Thème de l’encoche » (`scheme`).
///
/// It never grows past `availableHeight`: when the strips no longer fit one under the other, they
/// become a queue (« file »), with one request open (the oldest, or the one picked) and the others
/// folded to a row; a click on a row opens it and folds the other. A request taller than the room
/// left scrolls inside its card, between its head and its actions.
struct NotchView: View {
    let pendingLabel: String
    let requests: [RequestView]
    let runningCount: UInt32
    let geometry: NotchGeometry
    let isExpanded: Bool
    /// The sessions, most recent first: the footer names the latest one at work.
    var sessions: [SessionView] = []
    /// A fixed « now » for the previews; the live clock otherwise.
    var fixedNow: Int64?
    /// The most the open notch may measure on its screen (top to Dock); nil: no limit.
    var availableHeight: CGFloat?
    let onAction: (NotchAction) -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.colorScheme) private var colorScheme
    /// The request opened from the queue; the oldest when none (or it has left).
    @State private var pickedId: Int64?
    /// The strips one under the other, measured out of sight: whether they fit decides the queue.
    /// Unknown (infinite) until measured: a queue rather than a notch past the screen.
    @State private var stackedHeight: CGFloat = .infinity
    @State private var footerHeight: CGFloat = 24

    /// Room the expanded shadow (`shadow-notch`: 0 18 48) needs around the view, so the panel
    /// that hosts it does not clip it.
    static let shadowInsets = EdgeInsets(top: 0, leading: 64, bottom: 88, trailing: 64)

    /// Requests shown in the expanded notch by default; the others are counted below them.
    static let maxCards = 3

    /// Requests shown in the expanded notch: « Cartes affichées » in Réglages.
    private var cardLimit: Int { ThemeState.shared.notchCards }

    var body: some View {
        Group {
            if reduceMotion {
                // Reduce Motion: the two states cross-fade, nothing grows.
                surface
                    .id(isExpanded)
                    .transition(.opacity)
            } else {
                surface
            }
        }
        .animation(
            reduceMotion ? .easeInOut(duration: 0.2) : .spring(response: 0.35, dampingFraction: 0.8),
            value: isExpanded
        )
        // Requests that came while the notch was closed were not measured.
        .onChange(of: shownRequests.map(\.id)) {
            if !isExpanded { stackedHeight = .infinity }
        }
    }

    // MARK: - Shape

    private var surface: some View {
        let shape = UnevenRoundedRectangle(
            bottomLeadingRadius: bottomRadius,
            bottomTrailingRadius: bottomRadius,
            style: .continuous
        )
        let shadow = Theme.Shadow.notch(colorScheme)
        return ZStack(alignment: .top) {
            if isExpanded {
                expandedContent
                    .transition(contentTransition)
            } else {
                collapsedContent
                    .transition(.opacity)
            }
        }
        .frame(width: width, height: isExpanded ? nil : collapsedHeight, alignment: .top)
        .clipShape(shape)
        // The shadow is the background's own: one for the whole notch, not one per card, and
        // what moves inside (the ring of a session at work, a text) does not make the screen
        // compute it again. As the group's shadow it was, and it sometimes showed cut straight.
        .background(shape.fill(Palette.notchBg.shadow(.drop(
            color: shadow.color.opacity(isExpanded ? 1 : 0), radius: shadow.radius, x: 0, y: shadow.y))))
        .environment(\.colorScheme, scheme)
    }

    /// « Thème de l’encoche ». Folded around the hardware notch it stays black whatever the
    /// theme: its wings prolong the screen's own black.
    private var scheme: ColorScheme {
        if !isExpanded, geometry.hasHardwareNotch { return .dark }
        return ThemeState.shared.notchScheme(app: colorScheme)
    }

    private var contentTransition: AnyTransition {
        if reduceMotion { return .opacity }
        // `.mi-notch-open` drops from the notch: scale(.7, .4) and fade, anchored at the top.
        return .opacity.combined(with: .scale(scale: 0.85, anchor: .top))
    }

    private var bottomRadius: CGFloat {
        if isExpanded { return Theme.Radius.notch }
        return geometry.hasHardwareNotch ? Theme.Radius.notchCollapsed : 12
    }

    private var width: CGFloat {
        if isExpanded {
            // The widest the charter allows: room for the strip's tab and the three actions.
            return Theme.Size.notchWidthMax
        }
        if geometry.hasHardwareNotch {
            return geometry.hardwareNotchWidth + 2 * wingWidth
        }
        return Self.capsuleWidth
    }

    private var collapsedHeight: CGFloat {
        geometry.hasHardwareNotch ? geometry.notchHeight : Self.capsuleHeight
    }

    /// Each wing of the collapsed notch, beside the hardware one. At rest there is none: the
    /// notch keeps the hardware's exact size, invisible, and hides nothing of the menu bar. Wings
    /// only appear while something waits, as narrow as the count and the dot allow.
    private var wingWidth: CGFloat { requests.isEmpty ? 0 : Self.signalWingWidth }
    private static let signalWingWidth: CGFloat = 34
    /// The reference capsule of a Mac without notch (`.mi-notch`).
    private static let capsuleWidth: CGFloat = 220
    private static let capsuleHeight: CGFloat = 30

    // MARK: - Collapsed

    private var collapsedContent: some View {
        Button {
            onAction(.expand)
        } label: {
            Group {
                if geometry.hasHardwareNotch {
                    wings
                } else {
                    capsule
                }
            }
            .frame(width: width, height: collapsedHeight)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(tr("Ouvrir l’encoche Mirador, \(pendingLabel)"))
    }

    /// At rest, nothing beside the hardware notch. While something waits: the waiting square
    /// (pulsing) on the left wing, the count in the signal color on the right one.
    @ViewBuilder
    private var wings: some View {
        if requests.isEmpty {
            Color.clear
        } else {
            HStack(spacing: 0) {
                PulsingDot(isSquare: true)
                    .frame(width: wingWidth)
                    .padding(.leading, 2)
                Spacer(minLength: geometry.hardwareNotchWidth - 4)
                count
                    .frame(width: wingWidth)
                    .padding(.trailing, 2)
            }
        }
    }

    /// The waiting count, « 9+ » past nine.
    private var count: some View {
        Text(requests.count > 9 ? "9+" : "\(requests.count)")
            .font(.system(size: 12, weight: .medium, design: .monospaced))
            .foregroundStyle(Palette.notchSignalText)
            .fixedSize()
    }

    /// On a Mac without notch: the state's shape at the left (waiting square, running ring, rest
    /// ring), the count at the right: requests in the signal color, sessions at work in grey.
    private var capsule: some View {
        HStack(spacing: 0) {
            if !requests.isEmpty {
                PulsingDot(isSquare: true)
                Spacer(minLength: 12)
                count
            } else if runningCount > 0 {
                StateGlyph(state: .running, size: 11)
                Spacer(minLength: 12)
                Text("\(runningCount)")
                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                    .foregroundStyle(Palette.notchInk2)
            } else {
                RestRing()
                Spacer(minLength: 0)
            }
        }
        .padding(.horizontal, 12)
    }

    // MARK: - Expanded

    private var expandedContent: some View {
        // « il y a 4 min » stays true while the notch is open, without redrawing every frame.
        TimelineView(.periodic(from: .now, by: 30)) { context in
            let now = fixedNow ?? Int64(context.date.timeIntervalSince1970 * 1000)
            VStack(alignment: .leading, spacing: 0) {
                header
                    .padding(.horizontal, 4)

                // Nothing waits: the header says so, the footer shows what works.
                if !requests.isEmpty {
                    requestList(now: now)
                        .padding(.top, Theme.Space.s3)
                }

                footer
                    .padding(.top, Theme.Space.s3)
                    .padding(.horizontal, 4)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { footerHeight = $0 }
            }
        }
        .padding(.top, topInset)
        .padding(.horizontal, Theme.Space.s4)
        .padding(.bottom, Theme.Space.s4)
        .frame(width: width, alignment: .topLeading)
        // A handled request leaves in a fade (.2 s), the others take its place.
        .animation(.easeInOut(duration: 0.2), value: requests.map(\.id))
    }

    /// The content starts below the hardware notch, where nothing can be seen.
    private var topInset: CGFloat {
        geometry.hasHardwareNotch ? geometry.notchHeight + 8 : 12
    }

    /// « ■ 2 demandes · 3 en cours », and « Réduire ».
    private var header: some View {
        HStack(spacing: Theme.Space.s2) {
            if !requests.isEmpty {
                RoundedRectangle(cornerRadius: 2, style: .continuous)
                    .fill(Palette.notchSignal)
                    .frame(width: 8, height: 8)
                    .accessibilityHidden(true)
            }
            (Text(pendingLabel).fontWeight(.medium).foregroundStyle(Palette.notchInk)
                + Text(runningCount > 0 ? " · " + stateCountLabel(state: .running, count: runningCount) : "")
                .foregroundStyle(Palette.notchInk2))
                .font(.system(size: 13))
                .monospacedDigit()
                .lineLimit(1)
            Spacer(minLength: 0)
            Button(tr("Réduire")) { onAction(.collapse) }
                .buttonStyle(.notchLink)
        }
        .frame(height: 24)
    }

    /// What did not fit, the latest session at work, and the way to the window.
    private var footer: some View {
        HStack(spacing: Theme.Space.s3) {
            if requests.count > cardLimit {
                Text(tr("+ \(requests.count - cardLimit) dans Mirador"))
                    .foregroundStyle(Palette.notchInk)
                    .fixedSize()
            }
            if let session = sessions.first(where: { $0.state == .running }) {
                HStack(spacing: 6) {
                    StateGlyph(state: .running, size: 11)
                    Text(Self.footerLine(of: session))
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
                .accessibilityElement(children: .combine)
            }
            Spacer(minLength: 0)
            Button(tr("Ouvrir Mirador")) { onAction(.openWindow) }
                .buttonStyle(.notchLink)
                .fixedSize()
                .padding(.trailing, -8)
        }
        .font(.system(size: 12))
        .foregroundStyle(Palette.notchInk2)
    }

    /// « MIR·APP · Diff des outils dans le chat »: the callsign, then the session's title (its
    /// label without the workspace's name).
    static func footerLine(of session: SessionView) -> String {
        let title = session.label.split(separator: " · ", maxSplits: 1).last.map(String.init) ?? session.label
        return session.callsign.isEmpty ? session.label : session.callsign + " · " + title
    }

    // MARK: - Requests

    /// The requests shown; the others are counted in the footer.
    private var shownRequests: [RequestView] { Array(requests.prefix(cardLimit)) }

    /// Room for the requests, under the header and above the footer; nil: no limit.
    private var listMaxHeight: CGFloat? {
        guard let availableHeight else { return nil }
        let chrome = topInset + 24 + Theme.Space.s3 + Theme.Space.s3 + footerHeight + Theme.Space.s4
        return max(availableHeight - chrome, QueueRow.height * 3)
    }

    /// The strips no longer fit one under the other: a queue.
    private var isQueued: Bool {
        guard let listMaxHeight, shownRequests.count > 0 else { return false }
        return stackedHeight > listMaxHeight + 0.5
    }

    /// The request open in the queue: the one picked, else the oldest shown.
    private var openId: Int64? {
        if let pickedId, shownRequests.contains(where: { $0.id == pickedId }) { return pickedId }
        return shownRequests.min { $0.receivedAt < $1.receivedAt }?.id
    }

    /// The open request's room in the queue: what the folded rows leave.
    private var openCardMaxHeight: CGFloat? {
        guard isQueued, let listMaxHeight else { return nil }
        let rows = CGFloat(shownRequests.count - 1)
        return listMaxHeight - rows * (QueueRow.height + Theme.Space.s2)
    }

    /// The strips, one under the other, or the queue; in a scroll that only moves if what is
    /// open grows past the room (a preview, the context).
    private func requestList(now: Int64) -> some View {
        CappedStack(maxHeight: listMaxHeight) {
            CappedScroll(spacing: Theme.Space.s2) {
                ForEach(shownRequests, id: \.id) { request in
                    if isQueued && request.id != openId {
                        QueueRow(request: request, now: now) { pickedId = request.id }
                            .transition(.opacity)
                    } else {
                        card(for: request, now: now, maxHeight: openCardMaxHeight)
                            // The strip in hand stays open if the others have to fold.
                            .onHover { if $0 && !isQueued { pickedId = request.id } }
                    }
                }
            }
        }
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: openId)
        .animation(reduceMotion ? nil : .easeInOut(duration: 0.2), value: isQueued)
        .background(alignment: .top) {
            if availableHeight != nil {
                stackedCards(now: now)
            }
        }
    }

    /// Every strip one under the other, as they would show without a queue: never seen nor
    /// reachable, only measured.
    private func stackedCards(now: Int64) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            ForEach(shownRequests, id: \.id) { request in
                card(for: request, now: now, maxHeight: nil)
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .hidden()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { stackedHeight = $0 }
    }

    private func card(for request: RequestView, now: Int64, maxHeight: CGFloat?) -> some View {
        let id = request.id
        return RequestCard(
            request: request,
            now: now,
            onAllow: { onAction(.allow(id)) },
            onAlways: { rule in onAction(.always(id, rule: rule)) },
            onDeny: { onAction(.deny(id)) },
            onAnswer: { answers in onAction(.answer(id, answers)) },
            onOpen: { onAction(.open(id)) },
            onTerminal: { index in onAction(.terminal(id, action: index)) },
            maxHeight: maxHeight
        )
        .transition(.opacity)
    }
}

/// A request folded in the queue: its workspace's callsign on the signal tab, the session's
/// title, what it is and since when. A click opens it.
private struct QueueRow: View {
    let request: RequestView
    let now: Int64
    let onOpen: () -> Void

    static let height: CGFloat = 36

    var body: some View {
        Button(action: onOpen) {
            HStack(spacing: 0) {
                Text(request.callsign.isEmpty ? request.project.uppercased() : request.callsign)
                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                    .tracking(0.24)
                    .foregroundStyle(Palette.onNotchSignal)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .padding(.horizontal, Theme.Space.s3)
                    .frame(width: RequestCard.tabWidth, alignment: .leading)
                    .frame(maxHeight: .infinity)
                    .background(Palette.notchSignal)
                HStack(spacing: Theme.Space.s3) {
                    Text(RequestCard.title(of: request))
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(Palette.notchInk)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    Spacer(minLength: 0)
                    Text(detail)
                        .font(.system(size: 12))
                        .monospacedDigit()
                        .foregroundStyle(Palette.notchInk2)
                        .lineLimit(1)
                        .fixedSize()
                    Image(systemName: "chevron.down")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(Palette.notchInk2)
                        .accessibilityHidden(true)
                }
                .padding(.horizontal, 14)
            }
            .frame(height: Self.height)
            .contentShape(Rectangle())
        }
        .buttonStyle(QueueRowStyle())
        .accessibilityLabel("\(RequestCard.kindWord(of: request)), \(request.label), \(timeAgo(nowMs: now, atMs: request.receivedAt))")
        .accessibilityHint(tr("Afficher cette demande"))
    }

    /// « Question · il y a 4 min ».
    private var detail: String {
        "\(RequestCard.kindWord(of: request)) · \(timeAgo(nowMs: now, atMs: request.receivedAt))"
    }
}

/// The folded strip: the card's surface and line, a step lighter under the pointer.
private struct QueueRowStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Row(configuration: configuration)
    }

    private struct Row: View {
        let configuration: ButtonStyleConfiguration
        @State private var isHovered = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
            configuration.label
                .background(Palette.notchSurface)
                .overlay { if isHovered { Rectangle().fill(Palette.notchHover).allowsHitTesting(false) } }
                .clipShape(shape)
                .overlay(shape.strokeBorder(Palette.notchLine, lineWidth: 1))
                .opacity(configuration.isPressed ? 0.85 : 1)
                .onHover { isHovered = $0 }
        }
    }
}
