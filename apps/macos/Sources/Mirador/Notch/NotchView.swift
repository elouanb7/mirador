import MiradorCore
import SwiftUI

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
    /// « Détacher » : the small floating window, beside the notch, opened; or closed when it is
    /// open (« Rattacher »).
    case toggleFloatingWindow
    /// The open notch pulled by its head: the floating window under the pointer, at each of its
    /// moves, then dropped there.
    case pullOut
    case dropOut
}

/// The notch (`Encoche`): collapsed around the hardware notch (nothing at rest,
/// Mirador's symbol and the count while something waits), or expanded below it with the requests as strips
/// (« Cartes affichées », 1 to 5), then a session at work and the way to the window. It sizes
/// itself (fixed width per state, height of its content when expanded) and draws nothing outside
/// its shape but the shadow. Its colors follow « Thème de l’encoche » (`scheme`).
///
/// Around an island (`NotchGeometry.isIsland`) it is a capsule floating where macOS's own is,
/// hidden under it at rest, and opens into a card rounded on every side.
///
/// It never grows past `availableHeight`: when the strips no longer fit one under the other, they
/// become a queue (« file »), with one request open (the oldest, or the one picked) and the others
/// folded to a row; a click on a row opens it and folds the other. A request taller than the room
/// left scrolls inside its card, between its head and its actions.
///
/// The same in the small floating window (`isFloating`, NotchWindowController): rounded on every
/// side, moved by dragging it, and folded to a capsule with its words.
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
    /// In the small floating window rather than on the screen's edge.
    var isFloating = false
    /// The floating window is open: the notch's button closes it.
    var hasFloatingWindow = false
    let onAction: (NotchAction) -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.colorScheme) private var colorScheme
    /// The request opened from the queue; the oldest when none (or it has left).
    @State private var pickedId: Int64?
    /// The strips one under the other, measured out of sight: whether they fit decides the queue.
    /// Unknown (infinite) until measured: a queue rather than a notch past the screen.
    @State private var stackedHeight: CGFloat = .infinity
    @State private var footerHeight: CGFloat = 24
    /// The head was pulled far enough: the floating window follows the pointer.
    @State private var isPulledOut = false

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
            // The floating window takes its new size at once: its frame would run after a spring.
            isFloating ? nil : reduceMotion ? .easeInOut(duration: 0.2) : .spring(response: 0.35, dampingFraction: 0.8),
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
            topLeadingRadius: topRadius,
            bottomLeadingRadius: bottomRadius,
            bottomTrailingRadius: bottomRadius,
            topTrailingRadius: topRadius,
            style: .continuous
        )
        return ZStack(alignment: .top) {
            if isExpanded {
                expandedContent
                    .transition(contentTransition)
            } else if isFloating {
                foldedWindow
                    .transition(.opacity)
            } else {
                collapsedContent
                    .transition(.opacity)
            }
        }
        .frame(width: isFloating && !isExpanded ? nil : width, height: isExpanded ? nil : collapsedHeight, alignment: .top)
        .clipShape(shape)
        .background(shape.fill(Palette.notchBg))
        .background {
            // The floating window has the system's shadow.
            if !isFloating {
                NotchShadow(
                    isExpanded: isExpanded, radius: Theme.Radius.notch, shadow: Theme.Shadow.notch(colorScheme),
                    top: geometry.islandTop
                )
                .opacity(isExpanded ? 1 : 0)
            }
        }
        .overlay {
            // Over a window as dark as it: its edge.
            if isFloating { shape.strokeBorder(Palette.notchLine, lineWidth: 1).allowsHitTesting(false) }
        }
        .gesture(WindowDragGesture(), isEnabled: isFloating)
        .allowsWindowActivationEvents(isFloating)
        .padding(islandInsets)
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

    /// Around an island: the room left above the shape, and all around it at rest.
    private var islandInsets: EdgeInsets {
        guard geometry.isIsland else { return EdgeInsets() }
        let inset = isHiddenUnderIsland ? NotchGeometry.islandRestInset : 0
        return EdgeInsets(top: geometry.islandTop + inset, leading: inset, bottom: inset, trailing: inset)
    }

    private var isHiddenUnderIsland: Bool { geometry.isIsland && !isExpanded && requests.isEmpty }

    /// A notch hangs from the screen's edge; around an island, and in its window, the shape floats.
    private var topRadius: CGFloat { geometry.isIsland || isFloating ? bottomRadius : 0 }

    private var bottomRadius: CGFloat {
        if isExpanded { return Theme.Radius.notch }
        if geometry.isIsland || isFloating { return collapsedHeight / 2 }
        return geometry.hasHardwareNotch ? Theme.Radius.notchCollapsed : 12
    }

    private var width: CGFloat {
        if isExpanded {
            // The widest the charter allows: room for the strip's tab and the three actions.
            return Theme.Size.notchWidthMax
        }
        if isHiddenUnderIsland { return geometry.hardwareNotchWidth - 2 * NotchGeometry.islandRestInset }
        if geometry.hasHardwareNotch { return geometry.clearWidth + 2 * wingWidth }
        return Self.capsuleWidth
    }

    private var collapsedHeight: CGFloat {
        if isFloating { return Self.foldedWindowHeight }
        guard geometry.hasHardwareNotch else { return Self.capsuleHeight }
        return geometry.notchHeight - geometry.islandTop - (isHiddenUnderIsland ? 2 * NotchGeometry.islandRestInset : 0)
    }

    /// Each wing of the collapsed notch, beside the hardware one. At rest there is none: the
    /// notch keeps the hardware's exact size, invisible, and hides nothing of the menu bar. Wings
    /// only appear while something waits, as narrow as the count and the dot allow.
    private var wingWidth: CGFloat { requests.isEmpty ? 0 : Self.signalWingWidth }
    private static let signalWingWidth: CGFloat = 34
    /// The reference capsule of a Mac without notch (`.mi-notch`).
    private static let capsuleWidth: CGFloat = 220
    private static let capsuleHeight: CGFloat = 30
    private static let foldedWindowHeight: CGFloat = 34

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

    /// At rest, nothing beside the hardware notch. While something waits: Mirador's symbol
    /// (pulsing) on the left wing, the count in the signal color on the right one.
    @ViewBuilder
    private var wings: some View {
        if requests.isEmpty {
            Color.clear
        } else {
            HStack(spacing: 0) {
                PulsingMark()
                    .frame(width: wingWidth)
                    .padding(.leading, 2)
                Spacer(minLength: geometry.clearWidth - 4)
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

    /// On a Mac without notch: the state's shape at the left (Mirador's symbol, running ring, rest
    /// ring), the count at the right: requests in the signal color, sessions at work in grey.
    private var capsule: some View {
        HStack(spacing: 0) {
            if !requests.isEmpty {
                PulsingMark()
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

    /// The floating window folded: what waits and what works, in words (nothing around it says
    /// what it is). A click opens it; it moves as it is dragged, which a button would not let.
    private var foldedWindow: some View {
        HStack(spacing: Theme.Space.s2) {
            if !requests.isEmpty {
                PulsingMark()
            } else if runningCount > 0 {
                StateGlyph(state: .running, size: 11)
            } else {
                RestRing()
            }
            summary
        }
        .padding(.leading, 13)
        .padding(.trailing, 15)
        .frame(height: collapsedHeight)
        .fixedSize()
        .contentShape(Rectangle())
        .onTapGesture { onAction(.expand) }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
        .accessibilityAction { onAction(.expand) }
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

    /// The content starts below the camera, where nothing can be seen.
    private var topInset: CGFloat {
        geometry.hasHardwareNotch ? geometry.notchHeight - geometry.islandTop + 8 : 12
    }

    /// Mirador's symbol, « 2 demandes · 3 en cours », and « Réduire ».
    private var header: some View {
        HStack(spacing: Theme.Space.s2) {
            if !requests.isEmpty {
                MarkGlyph(size: 12, ink: Palette.notchSignal)
            }
            summary
            Spacer(minLength: 0)
            if !isFloating {
                floatingWindowButton
            }
            Button(tr("Réduire")) { onAction(.collapse) }
                .buttonStyle(.notchLink)
            if isFloating {
                floatingWindowButton
            }
        }
        .frame(height: 24)
        .contentShape(Rectangle())
        .gesture(pull, isEnabled: !isFloating)
    }

    /// How far the head is pulled before the window leaves the notch.
    private static let pullDistance: CGFloat = 36

    private var pull: some Gesture {
        DragGesture(minimumDistance: 6, coordinateSpace: .global)
            .onChanged { value in
                guard isPulledOut || hypot(value.translation.width, value.translation.height) > Self.pullDistance else { return }
                isPulledOut = true
                onAction(.pullOut)
            }
            .onEnded { _ in
                guard isPulledOut else { return }
                isPulledOut = false
                onAction(.dropOut)
            }
    }

    /// « 2 demandes · 3 en cours ».
    private var summary: some View {
        (Text(pendingLabel).fontWeight(.medium).foregroundStyle(Palette.notchInk)
            + Text(runningCount > 0 ? " · " + stateCountLabel(state: .running, count: runningCount) : "")
            .foregroundStyle(Palette.notchInk2))
            .font(.system(size: 13))
            .monospacedDigit()
            .lineLimit(1)
    }

    /// In the notch, « Détacher » : its content in a small window too, to put anywhere. In that
    /// window: its ✕.
    private var floatingWindowButton: some View {
        let isOpen = hasFloatingWindow || isFloating
        let label = isOpen ? tr("Rattacher l’encoche") : tr("Détacher l’encoche (ou la tirer vers le bas)")
        return Button {
            onAction(.toggleFloatingWindow)
        } label: {
            if isFloating {
                Image(systemName: "xmark")
                    .font(.system(size: 11, weight: .medium))
            } else {
                Text(isOpen ? tr("Rattacher") : tr("Détacher"))
            }
        }
        .buttonStyle(.notchLink)
        .help(label)
        .accessibilityLabel(label)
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
        let chrome = geometry.islandTop + topInset + 24 + Theme.Space.s3 + Theme.Space.s3 + footerHeight + Theme.Space.s4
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
                    if request.fullAccess { FullAccessMark(inNotch: true) }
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

/// The open notch's shadow, one for the whole notch, as a picture that holds all of it
/// (`shadowInsets`). Left to `.shadow`, the screen sometimes cut it in a rectangle a few points
/// around the notch, while a screenshot showed it whole: macOS forgot it in the part of the
/// panel to draw. A picture is content like any other.
private struct NotchShadow: View {
    let isExpanded: Bool
    let radius: CGFloat
    let shadow: Theme.Shadow
    /// Room between the screen's edge and the notch, when it floats around an island.
    let top: CGFloat

    var body: some View {
        let insets = NotchView.shadowInsets
        GeometryReader { proxy in
            // Of the size the notch is going to: the picture stretches with it on the way. Closing,
            // the open notch's picture shrinks and fades; a new one would jump.
            let pictures = NotchShadowPicture.shared
            if let picture = isExpanded
                ? pictures.picture(size: proxy.size, radius: radius, shadow: shadow, top: top)
                : pictures.latest(radius: radius, shadow: shadow, top: top) {
                Image(decorative: picture, scale: 1)
                    .resizable()
                    .interpolation(.high)
                    .padding(EdgeInsets(top: -top, leading: -insets.leading, bottom: -insets.bottom, trailing: -insets.trailing))
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// Draws the shadow's picture, at one pixel per point (it is all blur), and keeps the last ones:
/// the notch goes back and forth between a few heights.
@MainActor
private final class NotchShadowPicture {
    static let shared = NotchShadowPicture()

    private struct Key: Hashable {
        var width: Int
        var height: Int
        var color: Color
        var top: CGFloat
    }

    private var pictures: [Key: CGImage] = [:]
    private var latest: (picture: CGImage, top: CGFloat)?

    /// The last picture drawn; one of an open notch before the first.
    func latest(radius: CGFloat, shadow: Theme.Shadow, top: CGFloat) -> CGImage? {
        if let latest, latest.top == top { return latest.picture }
        return picture(
            size: CGSize(width: Theme.Size.notchWidthMax, height: 120), radius: radius, shadow: shadow, top: top)
    }

    /// `top`: the room above the notch; with none, it hangs from the edge, square at the top.
    func picture(size: CGSize, radius: CGFloat, shadow: Theme.Shadow, top: CGFloat) -> CGImage? {
        let key = Key(
            width: Int(size.width.rounded()), height: Int(size.height.rounded()), color: shadow.color, top: top)
        guard key.width > 0, key.height > 0 else { return nil }
        if let known = pictures[key] {
            latest = (known, top)
            return known
        }
        if pictures.count >= 24 { pictures.removeAll() }
        let insets = NotchView.shadowInsets
        let canvas = CGSize(
            width: CGFloat(key.width) + insets.leading + insets.trailing,
            height: CGFloat(key.height) + top + insets.bottom)
        guard let context = CGContext(
            data: nil, width: Int(canvas.width), height: Int(canvas.height), bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        else { return nil }
        // The notch itself is drawn out of the picture, its shadow brought back in: only the
        // shadow stays. Core Graphics counts up from the bottom, and blurs by twice the radius.
        let away = canvas.width * 2
        context.setShadow(
            offset: CGSize(width: away, height: -shadow.y), blur: shadow.radius * 2, color: NSColor(shadow.color).cgColor)
        let notch = CGRect(
            x: insets.leading - away, y: insets.bottom, width: CGFloat(key.width), height: CGFloat(key.height))
        let corner = min(radius, notch.width / 2, notch.height)
        let upper = top > 0 ? corner : 0
        context.addPath(UnevenRoundedRectangle(
            topLeadingRadius: corner, bottomLeadingRadius: upper, bottomTrailingRadius: upper,
            topTrailingRadius: corner, style: .continuous)
            .path(in: notch).cgPath)
        context.setFillColor(.black)
        context.fillPath()
        guard let picture = context.makeImage() else { return nil }
        pictures[key] = picture
        latest = (picture, top)
        return picture
    }
}
