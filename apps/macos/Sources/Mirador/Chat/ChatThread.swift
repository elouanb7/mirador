import MiradorCore
import SwiftUI

/// The previews draw the chat with ImageRenderer, which cannot draw AppKit views (scroll views,
/// text views): with this on, the chat lays them out as plain stacks and texts.
private struct ChatStaticRenderingKey: EnvironmentKey {
    static let defaultValue = false
}

extension EnvironmentValues {
    var chatStaticRendering: Bool {
        get { self[ChatStaticRenderingKey.self] }
        set { self[ChatStaticRenderingKey.self] = newValue }
    }

    /// The switch bench (`--bench-chat-switch`) hears where the thread's scroll stands. Nil in
    /// the app.
    @Entry var chatThreadProbe: ChatThreadProbe? = nil

    /// Around the thread and the composer: less in a narrow window.
    @Entry var chatGutter: CGFloat = Theme.Space.s8
    /// The chat in a narrow window of its own: rows under the composer stack, buttons shorten.
    @Entry var chatIsNarrow = false

    /// The thread's, for its tools: they keep it in place as they open.
    @Entry var chatThreadHold: ChatThreadHold? = nil
}

/// Keeps the thread where it stands as a tool opens or closes, what is under the row moving
/// alone, as in an editor. Left at its bottom (as it opens, as a new message brings it back),
/// the scroll view stayed there as it grew: the clicked row went up by its card, to the top of
/// the view or out of it. Where the user scrolled to, it holds already.
@MainActor
final class ChatThreadHold {
    /// Followed as the thread scrolls, without redrawing anything.
    fileprivate var offset: CGFloat = 0
    /// The height of the view the thread scrolls in.
    fileprivate var height: CGFloat = 0
    /// Sets the thread at this point when it is not where the user scrolled; true then.
    fileprivate var keep: (CGFloat) -> Bool = { _ in false }

    /// Makes the change with the thread held where it stands: at once where the user scrolled,
    /// after the scroll view let its bottom go otherwise (in the same update, it still went
    /// there).
    func keepPlace(then change: @escaping () -> Void) {
        guard keep(offset) else { return change() }
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(1))
            change()
        }
    }
}

/// What the switch bench hears from the thread, at each change: the conversation shown and the
/// points between the end of its content and the bottom of the view (0 at the bottom, more when
/// scrolled up, less when the view goes past the end).
@MainActor
final class ChatThreadProbe {
    let report: (_ sessionId: String, _ gapToBottom: CGFloat) -> Void
    /// The unfold bench: each tool row that opens (and « + N actions »), its frame in the window
    /// as it moves (`.null` once it leaves the lazy stack); the thread's view and its offset.
    /// Only heard with `watchesRows` (the switch bench times the thread without them).
    var watchesRows = false
    var row: (_ id: String, _ opens: Bool, _ frame: CGRect) -> Void = { _, _, _ in }
    var viewport: (_ frame: CGRect, _ offset: CGFloat) -> Void = { _, _ in }
    /// The motion bench: the frames of the chat's parts (`chatProbeFrame`).
    var frame: ((_ name: String, _ frame: CGRect) -> Void)?

    init(report: @escaping (_ sessionId: String, _ gapToBottom: CGFloat) -> Void) {
        self.report = report
    }
}

// MARK: - Thread

/// A conversation's messages (`Chat.tpl`): the user's on the right on `fill`, Claude's as
/// plain text, the tools in between as quiet mono rows that open into a card (the diff with
/// its line numbers, the command's output). Stays at the bottom as messages arrive, unless the
/// user scrolled up to read; scrolls to a message when « Images et liens » asks.
struct ChatThread: View {
    let sessionId: String
    let messages: [ChatMessageView]
    /// Older messages may be left: scrolling to the top asks for them (`onLoadOlder`).
    var canLoadOlder = false
    /// The page asked for is being read: `canLoadOlder` is false meanwhile, the place is kept.
    var isLoadingOlder = false
    var onLoadOlder: () -> Void = {}
    /// How many messages are older than those shown, when the core knows.
    var olderCount: Int? = nil
    /// « Claude travaille », under the last message while the session runs.
    var runningLine: String? = nil
    /// Scroll to this message once it is read (a link's).
    var scrollRequest: ChatScrollRequest? = nil
    /// Go to the user's message above or below (⌥⌘↑, ⌥⌘↓).
    var promptStep: ChatPromptStep? = nil
    /// The search bar is over the top of the thread: the request is not pinned under it.
    var isFinding = false
    /// Milliseconds since 1970: « Aujourd’hui », « Hier » between two days.
    var now: Int64 = currentTimeMs()
    /// The request stays in sight while its answer scrolls. Not an agent's, asked once.
    var pinsPrompt = true

    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.chatGutter) private var gutter
    @State private var position = ScrollPosition(edge: .bottom)
    @State private var isNearBottom = true
    /// The first message when older messages were asked for, until they arrive (the busy line
    /// shows meanwhile). A message, not its item: a run of tools at the top takes a new id when
    /// the older page ends with tools too (the two runs merge into one).
    @State private var loadingAnchor: String?
    /// A link's message, waiting for its page to be read.
    @State private var pendingScroll: String?
    /// The message scrolled to, tinted a moment.
    @State private var highlighted: String?
    /// The tool scrolled to from « Modifications »: its card opens.
    @State private var opened: String?
    @State private var hold = ChatThreadHold()
    @State private var place = ChatThreadPlace()
    /// Where the words searched stand in the messages drawn.
    @State private var marks = ChatFindMarks()

    static let maxWidth: CGFloat = 720

    var body: some View {
        if isStatic {
            // The latest messages at the bottom, the older ones cut off above.
            Color.clear
                .overlay(alignment: .bottom) {
                    content.fixedSize(horizontal: false, vertical: true)
                }
                .clipped()
        } else {
            ScrollView {
                content
                    .environment(\.chatThreadHold, hold)
                    .environment(\.chatFindMarks, marks)
            }
            .scrollPosition($position)
            .defaultScrollAnchor(.bottom, for: .initialOffset)
            .modifier(ThreadProbe(sessionId: sessionId))
            .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, offset in
                hold.offset = offset
            }
            .onScrollGeometryChange(for: CGFloat.self) { $0.containerSize.height } action: { _, height in
                hold.height = height
            }
            .onScrollGeometryChange(for: CGFloat.self) { $0.containerSize.width } action: { old, new in
                // The rows above take another height with the width: left at its old offset, the
                // thread stood past its end for a moment before it came back to the row.
                // Told as it appears too, at the same width: held then, it was laid out without end.
                if old != new { place.steadyHeight = nil }
                if old == new || position.isPositionedByUser { return }
                if let id = position.viewID(type: String.self) {
                    position.scrollTo(id: id, anchor: place.anchor)
                } else if position.edge == .bottom {
                    position.scrollTo(edge: .bottom)
                }
            }
            .onAppear {
                hold.keep = { offset in
                    // At an edge or a message (set here): at the point it stands, which stays.
                    guard !position.isPositionedByUser else { return false }
                    if place.latestTop <= 0, hold.height > 0 {
                        // From the top of the latest rows, whose heights are known: those of the
                        // lazy ones above are a guess, made again as the position changes.
                        place.steadyHeight = place.olderHeight
                        holdLatest()
                    } else {
                        position.scrollTo(y: offset)
                    }
                    return true
                }
            }
            .onScrollGeometryChange(for: Bool.self) { geometry in
                geometry.contentOffset.y + geometry.containerSize.height >= geometry.contentSize.height - 48
            } action: { _, near in
                isNearBottom = near
            }
            .onScrollGeometryChange(for: ThreadTop.self) { geometry in
                let height = geometry.containerSize.height
                return ThreadTop(
                    // A screen ahead: the page is read before the top is reached.
                    isNear: geometry.contentOffset.y < max(160, height),
                    isShort: height > 0 && geometry.contentSize.height < height * 2
                )
            } action: { _, top in
                place.edge = top
                askForOlder()
            }
            .onChange(of: messages.first?.id) {
                place.steadyHeight = nil
                place.update(in: ChatThreadItem.items(messages))
                if scrollToPending() { return }
                // The older page arrived: the message that was on top stays there.
                guard let anchor = loadingAnchor else { return }
                loadingAnchor = nil
                // Never scrolled up (a short thread, filled as it opens): its end stays in view.
                if position.edge == .bottom { return scrollToBottom(animated: false) }
                keepInView(anchor)
            }
            .onChange(of: canLoadOlder) { _, can in
                // Nothing older: the busy line goes. Not while the page is read (it was always
                // the case: the place to keep was dropped before the page came).
                if !can, !isLoadingOlder { loadingAnchor = nil }
                // A page of tools folded into one row adds no height: nothing moves, the next
                // page is asked for here, once the thread is laid out.
                if can, place.edge.isShort {
                    Task { @MainActor in
                        try? await Task.sleep(for: .milliseconds(100))
                        askForOlder()
                    }
                }
            }
            .onChange(of: isLoadingOlder) { _, loading in
                // Read, and no older message came: nothing to keep in view.
                if !loading, let anchor = loadingAnchor, messages.first?.id == anchor { loadingAnchor = nil }
            }
            .onChange(of: messages.last?.id) {
                if scrollToPending() { return }
                if isNearBottom { scrollToBottom(animated: !reduceMotion) }
            }
            .onChange(of: scrollRequest) { _, request in
                guard let request else { return }
                pendingScroll = request.messageId
                opened = request.opensTool ? request.messageId : nil
                scrollToPending()
            }
            .onChange(of: promptStep) { _, step in
                if let step { goToPrompt(step.delta) }
            }
            .onScrollTargetVisibilityChange(idType: String.self, threshold: 0.001) { ids in
                place.update(visible: ids, in: ChatThreadItem.items(messages))
            }
            .onScrollPhaseChange { _, phase in
                // The guess again, once the fingers are off and the thread still: held by the latest
                // rows meanwhile, it does not show.
                guard phase == .idle, place.steadyHeight != nil, position.isPositionedByUser else { return }
                place.steadyHeight = nil
                holdLatest()
            }
            .onChange(of: sessionId) {
                place.steadyHeight = nil
                loadingAnchor = nil
                pendingScroll = nil
                highlighted = nil
                opened = nil
                scrollToBottom(animated: false)
            }
            .overlay(alignment: .top) { pinnedPrompt }
            .overlay(alignment: .bottom) {
                BackToBottom(position: $position, isNearBottom: isNearBottom) {
                    scrollToBottom(animated: !reduceMotion)
                }
            }
        }
    }

    /// Keeps the latest rows where they stand in the view, whatever comes above them.
    private func holdLatest() {
        guard hold.height > 0 else { return }
        place.anchor = UnitPoint(x: 0.5, y: place.latestTop / hold.height)
        position.scrollTo(id: ChatThreadPlace.latestMark, anchor: place.anchor)
    }

    /// The older page is in, above: the row in view stays where it was, to the point. The page is
    /// asked for a screen ahead: the message that was first is not the one being read.
    private func keepInView(_ anchor: String) {
        let items = ChatThreadItem.items(messages)
        if let (id, frame) = place.kept(in: items, but: anchor), hold.height > 0 {
            // `scrollTo` lines up the same point of the row and of the view: the one for which
            // the row's top comes where it stood.
            scroll(to: id, at: UnitPoint(x: 0.5, y: frame.minY / (hold.height - frame.height)))
        } else if let item = items.first(where: { $0.contains(anchor) }) {
            scroll(to: item.id, at: .top)
        }
    }

    /// Near the top: the previous page, once at a time. A thread left at its end only asks when
    /// it is short: as it opens, it stands at its top for a moment before it goes to its end.
    private func askForOlder() {
        guard place.edge.isNear, canLoadOlder, loadingAnchor == nil, pendingScroll == nil else { return }
        guard position.edge != .bottom || place.edge.isShort else { return }
        loadingAnchor = messages.first?.id
        onLoadOlder()
    }

    /// The user's message the answer in view is for, once it has scrolled out of view.
    private var pinnedPrompt: some View {
        ZStack {
            if pinsPrompt, let prompt = place.pinned, !isFinding {
                ChatPinnedPrompt(message: prompt, onStep: goToPrompt)
                    .frame(maxWidth: Self.maxWidth)
                    .padding(.horizontal, gutter)
                    .padding(.top, Theme.Space.s2)
                    .transition(.opacity)
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.15), value: place.pinned == nil || isFinding)
    }

    /// The user's message above or below what is in view, at the top; past the last one, the
    /// bottom; before the first one read, the top, where the older messages load.
    private func goToPrompt(_ delta: Int) {
        let id = place.prompt(delta, in: ChatThreadItem.items(messages))
        guard let id else {
            if delta > 0 { scrollToBottom(animated: !reduceMotion) } else { position.scrollTo(edge: .top) }
            return
        }
        scroll(to: id, at: .top)
    }

    /// At once: gliding there, the lazy stack guessed the height of the rows on the way, went far
    /// past the row, through a blank, then came back.
    private func scroll(to id: String, at anchor: UnitPoint) {
        place.steadyHeight = nil
        place.anchor = anchor
        position.scrollTo(id: id, anchor: anchor)
    }

    /// Lazy while scrolling, but for the latest rows; a plain stack for the previews (drawn whole,
    /// then cut).
    @ViewBuilder
    private var content: some View {
        let items = ChatThreadItem.items(messages)
        if isStatic {
            VStack(alignment: .leading, spacing: Theme.Space.s4) {
                olderLine
                rows(items[...], of: items)
                workingLine
            }
            .modifier(ThreadColumn())
        } else {
            let split = place.latest(in: items)
            VStack(alignment: .leading, spacing: 0) {
                LazyVStack(alignment: .leading, spacing: Theme.Space.s4) {
                    // The space above the first message, in the stack of scroll targets: outside
                    // (a padding, a margin), the place a tool keeps as it opens was off by as much.
                    Color.clear.frame(height: 0)
                    olderLine
                    rows(items[..<split], of: items)
                }
                .scrollTargetLayout()
                .modifier(OlderRowsHeight(place: place))
                // Held at its end and changing width (a panel beside it), a lazy stack lost all its
                // rows, for a moment or until the next scroll: a blank conversation. These stay.
                VStack(alignment: .leading, spacing: Theme.Space.s4) {
                    Color.clear.frame(height: 0)
                        .onGeometryChange(for: CGFloat.self) {
                            $0.frame(in: .scrollView(axis: .vertical)).minY
                        } action: { place.latestTop = $0 }
                        .id(ChatThreadPlace.latestMark)
                    rows(items[split...], of: items)
                    workingLine
                }
                .scrollTargetLayout()
            }
            .modifier(ThreadColumn(top: 0))
        }
    }

    @ViewBuilder
    private var olderLine: some View {
        if loadingAnchor != nil {
            HStack(spacing: Theme.Space.s2) {
                BusyIndicator()
                Text(tr("Messages précédents…"))
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
            }
            .frame(maxWidth: .infinity)
        } else if canLoadOlder {
            OlderDivider(count: olderCount)
        }
    }

    @ViewBuilder
    private var workingLine: some View {
        if let runningLine {
            // The turn started with the user's last message, when it is among those read.
            ChatWorkingLine(text: runningLine, since: messages.last { $0.role == .user }?.at)
        }
    }

    /// `shown`, among all the `items` of the thread.
    @ViewBuilder
    private func rows(_ shown: ArraySlice<ChatThreadItem>, of items: [ChatThreadItem]) -> some View {
        let days = ChatThreadItem.days(items, now: now)
        let answers = ChatThreadItem.answers(items, isRunning: runningLine != nil)
        ForEach(shown) { item in
            // One view per row, the day's line with the message that starts the day: a row
            // scrolled to comes with it.
            VStack(alignment: .leading, spacing: Theme.Space.s4) {
                if let day = days[item.id] {
                    DayDivider(label: day)
                }
                switch item {
                case .message(let message) where message.role == .user:
                    UserBubble(message: message, isHighlighted: highlighted == message.id)
                case .message(let message):
                    AssistantText(
                        message: message, isHighlighted: highlighted == message.id,
                        foot: answers.latest == message.id ? .shown : answers.all.contains(message.id) ? .onHover : .none
                    )
                case .tools(let tools):
                    ToolRun(tools: tools, highlighted: highlighted, opened: opened)
                }
            }
            // Only while an older page is read: nothing to follow as the thread scrolls.
            .onGeometryChange(for: CGRect?.self) { [follows = loadingAnchor != nil] geometry in
                follows ? geometry.frame(in: .scrollView(axis: .vertical)) : nil
            } action: { frame in
                place.frames[item.id] = frame
            }
            .onDisappear { place.frames[item.id] = nil }
        }
    }

    /// Scrolls to the link's message when it is among those read; true when it did.
    @discardableResult
    private func scrollToPending() -> Bool {
        guard let id = pendingScroll,
              let item = ChatThreadItem.items(messages).first(where: { $0.contains(id) })
        else { return false }
        pendingScroll = nil
        loadingAnchor = nil
        highlighted = id
        scroll(to: item.id, at: .center)
        Task {
            if isFinding {
                // Once there, the message drawn: where its words stand is known.
                try? await Task.sleep(for: .milliseconds(reduceMotion ? 50 : 320))
                showWords(of: id)
            }
            try? await Task.sleep(for: .seconds(2))
            if highlighted == id { highlighted = nil }
        }
        return true
    }

    /// A message taller than the view is there by its middle: down or up to the words searched
    /// when they are out of sight (or under the search bar).
    private func showWords(of id: String) {
        guard highlighted == id, let y = marks.first(in: id), hold.height > 0 else { return }
        guard y < 64 || y > hold.height - 48 else { return }
        let target = max(0, hold.offset + y - hold.height * 0.4)
        if reduceMotion {
            position.scrollTo(y: target)
        } else {
            withAnimation(.easeOut(duration: 0.2)) { position.scrollTo(y: target) }
        }
    }

    private func scrollToBottom(animated: Bool) {
        if animated {
            withAnimation(.easeOut(duration: 0.2)) { position.scrollTo(edge: .bottom) }
        } else {
            position.scrollTo(edge: .bottom)
        }
    }
}

/// The height of the older rows is a guess of their lazy stack, made again now and then: the thread
/// jumped by hundreds of points as a tool opened under them. It stays as it was from there on
/// (`steadyHeight`), until the user scrolled.
private struct OlderRowsHeight: ViewModifier {
    let place: ChatThreadPlace

    func body(content: Content) -> some View {
        Steady(place: place) { content }
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { place.olderHeight = $0 }
    }

    private struct Steady: Layout {
        let place: ChatThreadPlace

        func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
            let size = subviews.first?.sizeThatFits(proposal) ?? .zero
            return MainActor.assumeIsolated { CGSize(width: size.width, height: place.steadyHeight ?? size.height) }
        }

        func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
            // By its end, next to the latest rows.
            subviews.first?.place(
                at: CGPoint(x: bounds.minX, y: bounds.maxY), anchor: .bottomLeading,
                proposal: ProposedViewSize(width: bounds.width, height: nil))
        }
    }
}

/// The button back to the latest message, once the user scrolled up. Still held at its end, the
/// thread is there whatever its geometry last said: narrowed by a panel, its lazy stack guesses
/// its height again and again, and the last word heard may be an old one. Apart from the thread,
/// which does not draw again as the position changes.
private struct BackToBottom: View {
    @Binding var position: ScrollPosition
    let isNearBottom: Bool
    let action: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let isShown = !isNearBottom && position.edge != .bottom
        // Only the button fades: the thread itself never animates with it.
        ZStack {
            if isShown {
                ScrollToBottomButton(action: action)
                    .padding(.bottom, Theme.Space.s3)
                    .transition(.opacity.combined(with: .scale(scale: 0.9)))
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.15), value: isShown)
    }
}

/// Tells the bench where the scroll stands; nothing in the app (no probe).
private struct ThreadProbe: ViewModifier {
    let sessionId: String
    @Environment(\.chatThreadProbe) private var probe

    /// With the conversation: another one shown is heard even at the same place.
    private struct Reading: Equatable {
        let sessionId: String
        let gap: CGFloat
    }

    func body(content: Content) -> some View {
        if let probe {
            content.onScrollGeometryChange(for: Reading.self) { geometry in
                Reading(sessionId: sessionId, gap: geometry.contentSize.height - geometry.visibleRect.maxY)
            } action: { _, reading in
                probe.report(reading.sessionId, reading.gap)
            }
            .modifier(ViewportProbe(probe: probe))
        } else {
            content
        }
    }
}

/// Tells the unfold bench where the thread's view stands and how far it is scrolled.
private struct ViewportProbe: ViewModifier {
    let probe: ChatThreadProbe

    func body(content: Content) -> some View {
        if probe.watchesRows {
            content
                .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, offset in
                    probe.viewport(.null, offset)
                }
                .background(FrameProbe { probe.viewport($0, .nan) })
        } else {
            content
        }
    }
}

/// Tells the unfold bench where a tool row stands in the window; nothing in the app.
private struct RowProbe: ViewModifier {
    let id: String
    var opens = true
    @Environment(\.chatThreadProbe) private var probe

    func body(content: Content) -> some View {
        if let probe, probe.watchesRows {
            content
                .background(FrameProbe { probe.row(id, opens, $0) })
                .onDisappear { probe.row(id, opens, .null) }
        } else {
            content
        }
    }
}

extension View {
    /// The motion bench hears this view's frame in the window; nothing in the app.
    func chatProbeFrame(_ name: String) -> some View {
        modifier(NamedFrameProbe(name: name))
    }
}

private struct NamedFrameProbe: ViewModifier {
    let name: String
    @Environment(\.chatThreadProbe) private var probe

    func body(content: Content) -> some View {
        if let report = probe?.frame {
            content.background(FrameProbe { report(name, $0) })
        } else {
            content
        }
    }
}

/// A view's frame in the window, as it appears and at each change.
private struct FrameProbe: View {
    let report: (CGRect) -> Void

    var body: some View {
        GeometryReader { proxy in
            let frame = proxy.frame(in: .global)
            Color.clear
                .onAppear { report(frame) }
                .onChange(of: frame) { report(frame) }
        }
    }
}

/// Back to the latest message, when the user scrolled up: a round button above the composer.
struct ScrollToBottomButton: View {
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: "arrow.down")
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(isHovered ? Palette.ink : Palette.ink2)
                .frame(width: 32, height: 32)
                .background(Circle().fill(Palette.panel))
                .overlay(Circle().strokeBorder(Palette.line, lineWidth: 1))
                .shadow(color: .black.opacity(0.12), radius: 4, y: 1)
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(tr("Revenir au dernier message"))
        .accessibilityLabel(tr("Revenir au dernier message"))
    }
}

/// The thread's column: 720 pt at most, centered, 16 · 32 · 24 around.
private struct ThreadColumn: ViewModifier {
    /// Above the first message; the scrolling thread has it in its stack.
    var top = Theme.Space.s4
    @Environment(\.chatGutter) private var gutter

    func body(content: Content) -> some View {
        content
            .padding(.horizontal, gutter)
            .padding(.top, top)
            .padding(.bottom, Theme.Space.s6)
            .frame(maxWidth: ChatThread.maxWidth + 2 * gutter)
            .frame(maxWidth: .infinity)
    }
}

/// « 12 messages plus anciens, chargés en remontant », between two rules.
private struct OlderDivider: View {
    let count: Int?

    var body: some View {
        HStack(spacing: 12) {
            Rectangle().fill(Palette.line).frame(height: 1)
            Text(label)
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .fixedSize()
            Rectangle().fill(Palette.line).frame(height: 1)
        }
        .accessibilityElement(children: .combine)
    }

    private var label: String {
        guard let count, count > 0 else { return tr("Messages plus anciens, chargés en remontant") }
        return tr(count, one: "\(count) message plus ancien, chargé en remontant", other: "\(count) messages plus anciens, chargés en remontant")
    }
}

/// « Hier », « lundi 7 décembre », between the messages of two days.
private struct DayDivider: View {
    let label: String

    var body: some View {
        HStack(spacing: 12) {
            Rectangle().fill(Palette.line).frame(height: 1)
            Text(label)
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .fixedSize()
            Rectangle().fill(Palette.line).frame(height: 1)
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// A message, or tools used in a row (folded together).
enum ChatThreadItem: Identifiable {
    case message(ChatMessageView)
    case tools([ChatMessageView])

    var id: String {
        switch self {
        case .message(let message): message.id
        case .tools(let tools): "tools-" + (tools.first?.id ?? "")
        }
    }

    /// The user's message, when the row is one.
    var prompt: ChatMessageView? {
        if case .message(let message) = self, message.role == .user { return message }
        return nil
    }

    /// When it was written; 0 when the transcript does not tell.
    private var at: Int64 {
        switch self {
        case .message(let message): message.at
        case .tools(let tools): tools.first?.at ?? 0
        }
    }

    /// The rows that start another day, with its words. The first row only when its day is not
    /// today: a conversation of the day has no line.
    static func days(_ items: [ChatThreadItem], now: Int64) -> [String: String] {
        let zone = TimeZone.current
        func number(_ at: Int64) -> Int64 {
            let seconds = at / 1000
            return (seconds + Int64(zone.secondsFromGMT(for: Date(timeIntervalSince1970: TimeInterval(seconds))))) / 86_400
        }
        var current = number(now)
        var days: [String: String] = [:]
        for item in items where item.at > 0 {
            let day = number(item.at)
            if day != current {
                days[item.id] = threadDayLabel(nowMs: now, atMs: item.at)
            }
            current = day
        }
        return days
    }

    /// Claude's answers: the last message of each turn (the one the user's next message
    /// follows), the latest only once the turn is over. Those between two tools are not.
    static func answers(_ items: [ChatThreadItem], isRunning: Bool) -> (latest: String?, all: Set<String>) {
        var all: Set<String> = []
        for (index, item) in items.enumerated() {
            guard case .message(let message) = item, message.role == .assistant else { continue }
            if index + 1 < items.count {
                if items[index + 1].prompt != nil { all.insert(message.id) }
            } else if !isRunning {
                all.insert(message.id)
                return (message.id, all)
            }
        }
        return (nil, all)
    }

    func contains(_ messageId: String) -> Bool {
        switch self {
        case .message(let message): message.id == messageId
        case .tools(let tools): tools.contains { $0.id == messageId }
        }
    }

    /// The height of its row, or less: its text at the widest, its tools folded.
    var leastHeight: CGFloat {
        switch self {
        case .message(let message):
            let lines = message.text.utf8.split(separator: UInt8(ascii: "\n"), omittingEmptySubsequences: false)
            return lines.reduce(Theme.Space.s4) { $0 + CGFloat($1.count / 120 + 1) * ($1.isEmpty ? 6 : 16) }
        case .tools(let tools):
            return Theme.Space.s4 + CGFloat(min(tools.count, 3)) * 24
        }
    }

    static func items(_ messages: [ChatMessageView]) -> [ChatThreadItem] {
        var items: [ChatThreadItem] = []
        for message in messages {
            if message.role == .tool {
                if case .tools(var run) = items.last {
                    run.append(message)
                    items[items.count - 1] = .tools(run)
                } else {
                    items.append(.tools([message]))
                }
            } else {
                items.append(.message(message))
            }
        }
        return items
    }
}

/// A message scrolled to from « Images et liens »: tinted a moment.
private struct HighlightBackground: View {
    let isOn: Bool
    var radius: CGFloat = 10

    var body: some View {
        RoundedRectangle(cornerRadius: radius, style: .continuous)
            .fill(Palette.runSoft)
            .padding(-6)
            .opacity(isOn ? 1 : 0)
            .animation(.easeOut(duration: 0.4), value: isOn)
    }
}

/// The user's message: on the right, at most 80 % wide, `fill`, radius 14; its images and files
/// first, as chips (a click shows the image, opens the file).
private struct UserBubble: View {
    let message: ChatMessageView
    var isHighlighted = false

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 8) {
            Spacer(minLength: 24)
            // In the room left of the bubble, while the pointer is on the row.
            HStack(spacing: 2) {
                MessageTime(at: message.at)
                ChatCopyButton(label: tr("Copier le message")) { message.text }
            }
            .frame(width: 80, alignment: .trailing)
            .opacity(isHovered ? 1 : 0)
            .accessibilityHidden(!isHovered)
            VStack(alignment: .leading, spacing: 8) {
                if !message.images.isEmpty || !message.files.isEmpty {
                    FlowLayout(spacing: 6, lineSpacing: 6) {
                        ForEach(Array(message.images.enumerated()), id: \.offset) { _, image in
                            ChatImageChip(path: image.path, name: image.name, sizeLabel: image.sizeLabel)
                        }
                        ForEach(Array(message.files.enumerated()), id: \.offset) { _, file in
                            ChatFileChip(path: file.path, name: file.name)
                        }
                    }
                }
                if !message.text.isEmpty {
                    ChatMarkdownText(text: message.text, messageId: message.id)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .background(
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .fill(isHighlighted ? Palette.runSoft : Palette.controlFill)
            )
            .animation(.easeOut(duration: 0.4), value: isHighlighted)
        }
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(accessibilityText)
    }

    private var accessibilityText: String {
        let images = message.images.count
        guard images > 0 else { return tr("Demande : \(message.text)") }
        return tr(images, one: "Demande : \(message.text), \(images) image jointe", other: "Demande : \(message.text), \(images) images jointes")
    }
}

/// « 17:52 », when a message was written; its day in the help.
private struct MessageTime: View {
    let at: Int64

    var body: some View {
        if at > 0 {
            Text(clockLabel(atMs: at))
                .font(.system(size: 11))
                .monospacedDigit()
                .foregroundStyle(Palette.ink3)
                .help("\(dayLabel(atMs: at)), \(clockLabel(atMs: at))")
        }
    }
}

/// Claude's message: plain text, the width of the thread. The one that ends a turn has a foot
/// (« Copier », its time): the latest one's shows, the others' when the pointer is on them. The
/// others have « Copier » in their menu.
private struct AssistantText: View {
    enum Foot { case none, onHover, shown }

    let message: ChatMessageView
    var isHighlighted = false
    var foot = Foot.none

    @Environment(\.chatSpeaker) private var speaker
    @State private var isHovered = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ChatMarkdownText(text: message.text, messageId: message.id)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(HighlightBackground(isOn: isHighlighted))
                .accessibilityElement(children: .combine)
                .accessibilityLabel(tr("\(speaker) : \(message.text)"))
            if foot != .none {
                // Its room is kept: showing it moves nothing.
                let isShown = foot == .shown || isHovered
                HStack(spacing: 4) {
                    ChatCopyButton(label: tr("Copier la réponse")) { message.text }
                        .opacity(isShown ? 1 : 0)
                    ChatBookmarkButton(messageId: message.id, isShown: isShown)
                    MessageTime(at: message.at)
                        .opacity(isShown ? 1 : 0)
                }
                .padding(.leading, -5)
            }
        }
        .contentShape(Rectangle())
        .onHover { if foot == .onHover { isHovered = $0 } }
        .contextMenu {
            Button(tr("Copier le message"), systemImage: "doc.on.doc") { ChatPasteboard.copy(message.text) }
            ChatAnswerBookmarkMenuItem(messageId: message.id)
        }
    }
}

/// How the tools open and close: short, without bounce; at once with « Réduire les
/// animations ».
private enum ToolMotion {
    static func unfold(reduceMotion: Bool) -> Animation? {
        reduceMotion ? nil : .easeOut(duration: 0.2)
    }
}

/// Tools used in a row: one quiet row each (« Read  src/slots.ts   182 lignes »), opened into a
/// card on click. A long run shows its last rows and « + N actions » for the others.
private struct ToolRun: View {
    let tools: [ChatMessageView]
    /// A message scrolled to: its run unfolds, its row is tinted.
    var highlighted: String? = nil
    /// A change scrolled to from « Modifications »: its card opens.
    var opened: String? = nil
    /// Previews: the tools with a result are drawn open.
    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.chatThreadHold) private var hold
    /// « Vue concentrée »: one line for the run, its rows on a click.
    @Environment(\.chatFocusView) private var isFocusView

    @State private var isUnfolded = false
    @State private var expanded: Set<String> = []

    /// Above this many tools, the run is folded.
    private static let foldAbove = 4
    private static let shownWhenFolded = 3

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if isFocusView {
                ToolSummary(tools: tools, isOpen: isUnfolded) {
                    keepPlace {
                        withAnimation(ToolMotion.unfold(reduceMotion: reduceMotion)) { isUnfolded.toggle() }
                    }
                }
            } else if isFolded {
                FoldedTools(count: tools.count - Self.shownWhenFolded) {
                    keepPlace {
                        withAnimation(ToolMotion.unfold(reduceMotion: reduceMotion)) { isUnfolded = true }
                    }
                }
                .modifier(RowProbe(id: "more-" + (tools.first?.id ?? "")))
                .transition(.opacity)
            }
            ForEach(shown, id: \.id) { tool in
                ToolLine(
                    tool: tool,
                    isExpanded: expanded.contains(tool.id) || (isStatic && !isFocusView && tool.output != nil),
                    isHighlighted: highlighted == tool.id
                ) {
                    keepPlace {
                        withAnimation(ToolMotion.unfold(reduceMotion: reduceMotion)) {
                            if expanded.contains(tool.id) { expanded.remove(tool.id) } else { expanded.insert(tool.id) }
                        }
                    }
                }
                // The folded tools fade in while those below slide down.
                .transition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        // From the start too: a run far up is only made as the thread gets to it.
        .onChange(of: highlighted, initial: true) { _, id in
            if let id, tools.contains(where: { $0.id == id }) { isUnfolded = true }
        }
        .onChange(of: opened, initial: true) { _, id in
            if let id, tools.contains(where: { $0.id == id }) { expanded.insert(id) }
        }
        .onChange(of: isFocusView) { isUnfolded = false }
    }

    private var isFolded: Bool {
        !isUnfolded && tools.count > Self.foldAbove
    }

    /// The thread stays where it stands as the run opens or closes (no thread: the previews).
    private func keepPlace(then change: @escaping () -> Void) {
        if let hold { hold.keepPlace(then: change) } else { change() }
    }

    private var shown: [ChatMessageView] {
        if isFocusView { return isUnfolded ? tools : [] }
        return isFolded ? Array(tools.suffix(Self.shownWhenFolded)) : tools
    }
}

/// « Vue concentrée »: a run of tools in a line, « 12 actions · 3 fichiers modifiés +42 −9 ».
private struct ToolSummary: View {
    let tools: [ChatMessageView]
    let isOpen: Bool
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: "chevron.right")
                    .font(.system(size: 9, weight: .semibold))
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: 12)
                Text(text)
                    .font(.system(size: 12))
                    .monospacedDigit()
                if added > 0 || removed > 0 {
                    DiffCounts(added: added, removed: removed)
                }
                if failures > 0 {
                    Text(tr(failures, one: "\(failures) échec", other: "\(failures) échecs"))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.danger)
                }
            }
            .foregroundStyle(isHovered ? Palette.ink2 : Palette.ink3)
            .settlesSmallText()
            .frame(height: 24)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .accessibilityHint(isOpen ? tr("Masquer le détail") : tr("Afficher le détail"))
    }

    private var added: UInt32 { tools.reduce(0) { $0 + $1.added } }
    private var removed: UInt32 { tools.reduce(0) { $0 + $1.removed } }
    private var failures: Int { tools.count(where: \.outputIsError) }

    private var text: String {
        let count = tools.count
        let actions = tr(count, one: "\(count) action", other: "\(count) actions")
        let files = Set(tools.filter { !$0.diff.isEmpty }.compactMap(\.detail)).count
        guard files > 0 else { return actions }
        return "\(actions) · \(tr(files, one: "\(files) fichier modifié", other: "\(files) fichiers modifiés"))"
    }
}

/// « + 5 actions », the folded tools of a long run.
private struct FoldedTools: View {
    let count: Int
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: "ellipsis")
                    .font(.system(size: 10, weight: .semibold))
                    .frame(width: 12)
                Text(tr(count, one: "+ \(count) action", other: "+ \(count) actions"))
                    .font(.system(size: 12))
                    .monospacedDigit()
            }
            .foregroundStyle(isHovered ? Palette.ink2 : Palette.ink3)
            .settlesSmallText()
            .frame(height: 24)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(tr("Afficher toutes les actions"))
        .accessibilityLabel(tr("Afficher toutes les actions"))
    }
}

/// A tool: its row (name and target in mono, what came of it at the right), or its card once
/// opened (the row as header, the full command, the diff or the output). One view for both: the
/// row grows into the card, its height followed, what is under it sliding down.
private struct ToolLine: View {
    let tool: ChatMessageView
    let isExpanded: Bool
    var isHighlighted = false
    let onToggle: () -> Void

    @State private var isHovered = false

    var body: some View {
        let isOpen = isExpanded && hasDetail
        let shape = RoundedRectangle(cornerRadius: isOpen ? 10 : 6, style: .continuous)
        VStack(alignment: .leading, spacing: 0) {
            Button(action: onToggle) {
                ToolHeader(tool: tool, isExpanded: isOpen, showsChevron: hasDetail)
                    .padding(.horizontal, isOpen ? 12 : 6)
                    .frame(height: isOpen ? 36 : 28)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .disabled(!hasDetail)
            .onHover { isHovered = $0 }
            .help(tool.detail ?? tool.text)
            .accessibilityLabel(tr("Outil : \(tool.text)"))
            .accessibilityHint(hasDetail ? (isOpen ? tr("Masquer le détail") : tr("Afficher le détail")) : "")
            if isOpen {
                detail
                    .transition(.opacity)
            }
        }
        .background(shape.fill(isHovered && hasDetail && !isOpen ? Palette.hover : .clear))
        // The detail shows as the card grows, inside the panel's edge.
        .clipShape(shape.inset(by: isOpen ? 1 : 0))
        // The card's panel (its shadow outside), coming in as the row opens. Only then: a
        // closed row costs no more than a row.
        .background {
            if isOpen {
                Color.clear
                    .controlPanel(radius: 10)
                    .transition(.opacity)
            }
        }
        // The row: its hover reaches 6 pt past the column, its text on the column's edge.
        .padding(.horizontal, isOpen ? 0 : -6)
        .background(HighlightBackground(isOn: isHighlighted))
        .modifier(RowProbe(id: tool.id, opens: hasDetail))
        .contextMenu {
            if let detail = tool.detail, !detail.isEmpty {
                Button(tool.toolName == "Bash" ? tr("Copier la commande") : tr("Copier")) { ChatPasteboard.copy(detail) }
            }
            if let output = tool.output, !output.isEmpty {
                Button(tr("Copier la sortie")) { ChatPasteboard.copy(output) }
            }
        }
    }

    /// Under the header once opened: the full command, then the diff or the output.
    private var detail: some View {
        VStack(alignment: .leading, spacing: 0) {
            Rectangle().fill(Palette.line).frame(height: 1)
            if let command = fullCommand {
                Text(tool.toolName == "Bash" ? "$ " + command : command)
                    .font(.code)
                    .lineSpacing(3)
                    .foregroundStyle(Palette.ink2)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if !tool.diff.isEmpty || !(tool.output ?? "").isEmpty {
                    Rectangle().fill(Palette.line).frame(height: 1)
                }
            }
            if !tool.diff.isEmpty {
                DiffBlock(lines: tool.diff)
            } else if let output = tool.output, !output.isEmpty {
                OutputBlock(text: output, isError: tool.outputIsError)
            }
        }
    }

    /// The whole command or path, when the row cuts it.
    private var fullCommand: String? {
        guard let detail = tool.detail, !detail.isEmpty else { return nil }
        // The row says what the command does: the command itself is in the card.
        if tool.toolDescription != nil { return detail }
        guard detail != tool.text, detail != tool.toolTarget else { return nil }
        // A path the row already names in short.
        if let target = tool.toolTarget, detail.hasSuffix("/" + target) { return nil }
        return detail
    }

    private var hasDetail: Bool {
        fullCommand != nil || !(tool.output ?? "").isEmpty || !tool.diff.isEmpty
    }
}

/// The row of a tool: chevron, name (`ink`), target (`ink-2`), and at the right the diff's
/// counts, a green check for a command that worked, « code 1 » in red, or « 182 lignes ».
private struct ToolHeader: View {
    let tool: ChatMessageView
    let isExpanded: Bool
    let showsChevron: Bool

    @Environment(\.chatFindQuery) private var findQuery

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "chevron.right")
                .font(.system(size: 9, weight: .semibold))
                .foregroundStyle(Palette.ink2)
                // Turns as the card opens, rather than another symbol.
                .rotationEffect(.degrees(isExpanded ? 90 : 0))
                .frame(width: 12)
                .opacity(showsChevron ? 1 : 0)
            if let name = tool.toolName {
                Text(name)
                    .font(.code)
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .fixedSize()
                if let description = tool.toolDescription {
                    Text(marked(description))
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink2)
                        .lineLimit(1)
                        .truncationMode(.tail)
                } else if let target = tool.toolTarget, !target.isEmpty {
                    Text(marked(target))
                        .font(.code)
                        .foregroundStyle(Palette.ink2)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            } else {
                Text(marked(tool.text))
                    .font(.code)
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
            Spacer(minLength: 8)
            meta
        }
        .font(.system(size: 12))
    }

    private func marked(_ text: String) -> AttributedString {
        ChatFind.marked(AttributedString(text), words: findQuery)
    }

    @ViewBuilder
    private var meta: some View {
        if tool.added > 0 || tool.removed > 0 {
            DiffCounts(added: tool.added, removed: tool.removed)
        } else if let meta = tool.toolMeta {
            if tool.toolName == "Bash" || tool.outputIsError {
                // A command that worked: the check alone (« code 0 » on every row said nothing).
                // One that failed: its code, in red.
                HStack(spacing: 6) {
                    Image(systemName: tool.outputIsError ? "xmark" : "checkmark")
                        .font(.system(size: 10, weight: .bold))
                    if tool.outputIsError {
                        Text(meta)
                    }
                }
                .foregroundStyle(tool.outputIsError ? Palette.danger : Palette.done)
                .fixedSize()
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(tool.outputIsError ? meta : tr("Réussie, \(meta)"))
            } else {
                Text(meta)
                    .monospacedDigit()
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .fixedSize()
            }
        } else if tool.outputIsError {
            Image(systemName: "exclamationmark.circle.fill")
                .font(.system(size: 11))
                .foregroundStyle(Palette.danger)
                .accessibilityLabel(tr("Erreur"))
        }
    }
}

/// « +42 −9 »: the lines an edit adds and removes.
struct DiffCounts: View {
    let added: UInt32
    let removed: UInt32

    var body: some View {
        HStack(spacing: 6) {
            if added > 0 {
                Text("+\(added)").foregroundStyle(Palette.done)
            }
            if removed > 0 {
                Text("−\(removed)").foregroundStyle(Palette.danger)
            }
        }
        .font(.system(size: 12, design: .monospaced))
        .fixedSize()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("\(added) lignes ajoutées, \(removed) supprimées"))
    }
}

/// « 31 lignes de plus dans la modification », at the foot of a card: shows them.
private struct CardFooter: View {
    let text: String
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        VStack(spacing: 0) {
            Rectangle().fill(Palette.line).frame(height: 1)
            Button(action: action) {
                Text(text)
                    .font(.system(size: 11))
                    .foregroundStyle(isHovered ? Palette.ink2 : Palette.ink3)
                    .padding(.horizontal, 12)
                    .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { isHovered = $0 }
            .accessibilityHint(tr("Afficher les lignes"))
        }
    }
}

/// What a tool printed, on `sunken`: its first lines, the rest at the foot. In red when it
/// failed.
private struct OutputBlock: View {
    let text: String
    let isError: Bool

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var showsAll = false
    private static let shownLines = 24

    var body: some View {
        let lines = text.components(separatedBy: "\n")
        VStack(alignment: .leading, spacing: 0) {
            Text(showsAll ? text : lines.prefix(Self.shownLines).joined(separator: "\n"))
                .font(.code)
                .lineSpacing(7)
                .foregroundStyle(isError ? Palette.danger : Palette.ink2)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.horizontal, 12)
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background {
                    if isError { Palette.dangerSoft } else { SunkenFill() }
                }
            if !showsAll, lines.count > Self.shownLines {
                let more = lines.count - Self.shownLines
                CardFooter(text: tr(more, one: "\(more) ligne de plus", other: "\(more) lignes de plus")) {
                    withAnimation(ToolMotion.unfold(reduceMotion: reduceMotion)) { showsAll = true }
                }
                .transition(.opacity)
            }
        }
        .accessibilityLabel(isError ? tr("Erreur de l’outil") : tr("Sortie de l’outil"))
    }
}

/// What « À relire » adds to a diff: the comments under their line, and the button that starts
/// one on the line under the pointer.
struct DiffComments {
    let under: (DiffLineView) -> AnyView?
    let onComment: (DiffLineView) -> Void
    /// « Ouvrir dans Cursor », on the line; nil when the file no longer opens.
    var onOpen: ((DiffLineView) -> Void)?
    var editor: String?
}

/// An edit: each line with its number, removed in red, added in green, the lines around in
/// grey, each hunk under its `@@` header. Its first lines, the rest at the foot.
struct DiffBlock: View {
    let lines: [DiffLineView]
    /// nil in the thread.
    var comments: DiffComments?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var shownLines = Self.firstLines
    private static let firstLines = 40
    /// Added at each click: an edit of the thread is never longer, a whole file can be.
    private static let moreLines = 400

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(lines.prefix(shownLines).enumerated()), id: \.offset) { _, line in
                    if let comments, line.kind != .hunk {
                        CommentableLine(
                            onComment: { comments.onComment(line) },
                            onOpen: comments.onOpen.map { open in { open(line) } },
                            editor: comments.editor ?? ""
                        ) { row(line) }
                        comments.under(line)
                    } else {
                        row(line)
                    }
                }
            }
            .font(.code)
            .textSelection(.enabled)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            if lines.count > shownLines {
                let more = lines.count - shownLines
                CardFooter(text: tr(more, one: "\(more) ligne de plus dans la modification", other: "\(more) lignes de plus dans la modification")) {
                    withAnimation(ToolMotion.unfold(reduceMotion: reduceMotion)) { shownLines += Self.moreLines }
                }
                .transition(.opacity)
            }
        }
    }

    @ViewBuilder
    private func row(_ line: DiffLineView) -> some View {
        let (mark, ink, fill): (String, Color, Color) = switch line.kind {
        case .added: ("+", Palette.done, Palette.doneSoft)
        case .removed: ("−", Palette.danger, Palette.dangerSoft)
        case .context: ("", Palette.ink2, .clear)
        case .hunk: ("", Palette.ink3, .clear)
        }
        HStack(alignment: .firstTextBaseline, spacing: 0) {
            Text(line.number.map(String.init) ?? "")
                .foregroundStyle(Palette.ink3)
                .frame(width: 36, alignment: .trailing)
                .padding(.trailing, 12)
                .accessibilityHidden(true)
            Text(mark)
                .foregroundStyle(ink)
                .frame(width: 14, alignment: .leading)
            Text(line.text.isEmpty ? " " : line.text)
                .foregroundStyle(line.kind == .context ? Palette.ink2 : (line.kind == .hunk ? Palette.ink3 : Palette.ink))
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 2)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(fill)
    }
}

/// A line of a diff with its buttons, at the right while the pointer is on it: « Commenter »,
/// and the line in the editor.
private struct CommentableLine<Row: View>: View {
    let onComment: () -> Void
    let onOpen: (() -> Void)?
    let editor: String
    @ViewBuilder let row: Row

    @State private var isHovered = false

    var body: some View {
        row
            .overlay(alignment: .trailing) {
                if isHovered {
                    HStack(spacing: 0) {
                        button("text.bubble", label: tr("Commenter la ligne"), action: onComment)
                        if let onOpen {
                            button("arrow.up.forward.app", label: openLabel, action: onOpen)
                        }
                    }
                    .background(RoundedRectangle(cornerRadius: 5, style: .continuous).fill(Palette.overlay))
                    .padding(.trailing, 6)
                }
            }
            .onHover { isHovered = $0 }
            .accessibilityAction(named: tr("Commenter la ligne"), onComment)
            .accessibilityActions {
                if let onOpen { Button(openLabel, action: onOpen) }
            }
    }

    private var openLabel: String { tr("Ouvrir la ligne dans \(editor)") }

    private func button(_ symbol: String, label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(Palette.ink)
                .frame(width: 24, height: 20)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(label)
    }
}

// MARK: - Markdown

/// A message's Markdown: paragraphs and lists with their inline styles (bold, italic, links,
/// `code` in SF Mono), headings in semibold, code blocks and tables in a `sunken` mono block.
struct ChatMarkdownText: View {
    let text: String
    /// The message's id: its Markdown is read once (`ChatMarkdown.rendered`), not at every
    /// update of the thread.
    var messageId: String? = nil

    /// « Rechercher dans la conversation »: its words are marked.
    @Environment(\.chatFindQuery) private var findQuery

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            ForEach(Array(ChatMarkdown.rendered(text, messageId: messageId).enumerated()), id: \.offset) { index, block in
                Group {
                    switch block {
                    case .paragraph(let source):
                        Text(marked(source))
                            .font(.bodyText)
                            .lineSpacing(Theme.LineSpacing.body)
                            .foregroundStyle(Palette.ink)
                            .fixedSize(horizontal: false, vertical: true)
                    case .heading(let source):
                        Text(marked(source))
                            .font(.bodyStrong)
                            .foregroundStyle(Palette.ink)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.top, 2)
                    case .code(let code):
                        CodeBlock(code: code, shown: marked(AttributedString(code)))
                    case .table(let header, let rows):
                        ChatTable(header: header.map(marked), rows: rows.map { $0.map(marked) })
                    }
                }
                .background {
                    if let messageId, let share = ChatFind.share(of: findQuery, in: block) {
                        ChatFindMark(messageId: messageId, block: index, share: share)
                    }
                }
            }
        }
        .textSelection(.enabled)
    }

    private func marked(_ source: AttributedString) -> AttributedString {
        ChatFind.marked(source, words: findQuery)
    }
}

/// A fenced block of code, « Copier » at its top right while the pointer is on it.
private struct CodeBlock: View {
    let code: String
    let shown: AttributedString

    @State private var isHovered = false

    var body: some View {
        Text(shown)
            .font(.code)
            .lineSpacing(2)
            .foregroundStyle(Palette.ink)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.sunken))
            .overlay(alignment: .topTrailing) {
                ChatCopyButton(label: tr("Copier le code"), text: { code }, size: 24)
                    .background(RoundedRectangle(cornerRadius: 6, style: .continuous).fill(Palette.sunken))
                    .padding(4)
                    .opacity(isHovered ? 1 : 0)
            }
            .contentShape(Rectangle())
            .onHover { isHovered = $0 }
    }
}

/// Splits a message's Markdown into blocks SwiftUI can draw (Text draws inline styles only).
enum ChatMarkdown {
    enum Block: Hashable {
        /// Lines of text, list items included (« • »), inline Markdown kept.
        case paragraph(String)
        case heading(String)
        /// A fenced code block.
        case code(String)
        /// A table: its header, then its rows, inline Markdown kept.
        case table(header: [String], rows: [[String]])
    }

    /// A block as it is drawn: its inline styles read.
    enum Rendered: Sendable {
        case paragraph(AttributedString)
        case heading(AttributedString)
        case code(String)
        case table(header: [AttributedString], rows: [[AttributedString]])
    }

    /// The blocks of a message, read once: by its id and length (a message written further is
    /// read again). Without an id, read each time.
    static func rendered(_ text: String, messageId: String?) -> [Rendered] {
        guard let messageId else { return render(text) }
        return RenderedCache.shared.blocks(for: "\(messageId)#\(text.utf8.count)") { render(text) }
    }

    /// Reads the Markdown of these messages off the main thread, for when they are shown.
    static func prepare(_ messages: [ChatMessageView]) {
        guard !messages.isEmpty else { return }
        Task.detached(priority: .utility) { read(messages) }
    }

    /// The same, here and now.
    static func read(_ messages: [ChatMessageView]) {
        for message in messages where message.role != .tool && !message.text.isEmpty {
            _ = rendered(message.text, messageId: message.id)
        }
    }

    static func render(_ text: String) -> [Rendered] {
        blocks(text).map { block in
            switch block {
            case .paragraph(let source): .paragraph(inline(source))
            case .heading(let source): .heading(inline(source))
            case .code(let code): .code(code)
            case .table(let header, let rows): .table(header: header.map(inline), rows: rows.map { $0.map(inline) })
            }
        }
    }

    /// The messages' blocks lately drawn or read ahead; the oldest go beyond `capacity`.
    private final class RenderedCache: @unchecked Sendable {
        static let shared = RenderedCache()
        static let capacity = 4_000

        private let lock = NSLock()
        private var entries: [String: [Rendered]] = [:]
        private var order: [String] = []

        func blocks(for key: String, render: () -> [Rendered]) -> [Rendered] {
            if let hit = lock.withLock({ entries[key] }) { return hit }
            let blocks = render()
            lock.withLock {
                guard entries.updateValue(blocks, forKey: key) == nil else { return }
                order.append(key)
                if order.count > Self.capacity {
                    let dropped = order.prefix(Self.capacity / 4)
                    for key in dropped { entries[key] = nil }
                    order.removeFirst(dropped.count)
                }
            }
            return blocks
        }
    }

    static func blocks(_ text: String) -> [Block] {
        var blocks: [Block] = []
        var paragraph: [String] = []
        var table: [String] = []
        var fence: [String]?

        func flushParagraph() {
            if !paragraph.isEmpty { blocks.append(.paragraph(paragraph.joined(separator: "\n"))) }
            paragraph = []
        }
        func flushTable() {
            if !table.isEmpty { blocks.append(tableBlock(table)) }
            table = []
        }

        for rawLine in text.replacingOccurrences(of: "\r\n", with: "\n").components(separatedBy: "\n") {
            let trimmed = rawLine.trimmingCharacters(in: .whitespaces)
            if var lines = fence {
                if trimmed.hasPrefix("```") {
                    blocks.append(.code(lines.joined(separator: "\n")))
                    fence = nil
                } else {
                    lines.append(rawLine)
                    fence = lines
                }
                continue
            }
            if trimmed.hasPrefix("```") {
                flushParagraph()
                flushTable()
                fence = []
                continue
            }
            if trimmed.hasPrefix("|") {
                flushParagraph()
                table.append(trimmed)
                continue
            }
            flushTable()
            if trimmed.isEmpty {
                flushParagraph()
            } else if let heading = heading(trimmed) {
                flushParagraph()
                blocks.append(.heading(heading))
            } else if trimmed.allSatisfy({ $0 == "-" || $0 == "*" || $0 == "_" }) && trimmed.count >= 3 {
                flushParagraph()
            } else {
                paragraph.append(listItem(rawLine))
            }
        }
        if let lines = fence { blocks.append(.code(lines.joined(separator: "\n"))) }
        flushParagraph()
        flushTable()
        return blocks
    }

    /// Inline Markdown (bold, italic, links, code), whitespace kept; `code` in SF Mono on
    /// `sunken`.
    static func inline(_ source: String) -> AttributedString {
        var options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        options.failurePolicy = .returnPartiallyParsedIfPossible
        var result = (try? AttributedString(markdown: source, options: options)) ?? AttributedString(source)
        for run in result.runs where run.inlinePresentationIntent?.contains(.code) == true {
            let font: Font = .code
            result[run.range].font = font
            result[run.range].backgroundColor = Palette.sunken
        }
        return result
    }

    /// « ## Titre » → « Titre ».
    private static func heading(_ line: String) -> String? {
        let hashes = line.prefix { $0 == "#" }
        guard (1...6).contains(hashes.count), line.dropFirst(hashes.count).first == " " else { return nil }
        return line.dropFirst(hashes.count + 1).trimmingCharacters(in: .whitespaces)
    }

    /// « - item » and « * item » → « • item », indentation kept.
    private static func listItem(_ line: String) -> String {
        let indent = line.prefix { $0 == " " || $0 == "\t" }
        let rest = line.dropFirst(indent.count)
        for marker in ["- ", "* ", "+ "] where rest.hasPrefix(marker) {
            return indent + "• " + rest.dropFirst(marker.count)
        }
        return line
    }

    /// A Markdown table's cells. Without the separator row under its first line, it is no table:
    /// its lines as they are.
    private static func tableBlock(_ lines: [String]) -> Block {
        let rows = lines.map(cells)
        guard rows.count > 1, isSeparator(rows[1]) else { return .code(lines.joined(separator: "\n")) }
        return .table(header: rows[0], rows: rows.dropFirst(2).filter { !isSeparator($0) })
    }

    private static func isSeparator(_ cells: [String]) -> Bool {
        !cells.isEmpty && cells.allSatisfy { cell in
            !cell.isEmpty && cell.allSatisfy { $0 == "-" || $0 == ":" }
        }
    }

    /// « | a | `b \\| c` | » → « a », « `b | c` »: an escaped bar stays in its cell.
    private static func cells(_ line: String) -> [String] {
        var cells = [""]
        var isEscaped = false
        for character in line {
            if character == "|", !isEscaped {
                cells.append("")
                continue
            }
            if character == "|" { cells[cells.count - 1].removeLast() }
            isEscaped = character == "\\" && !isEscaped
            cells[cells.count - 1].append(character)
        }
        cells = cells.map { $0.trimmingCharacters(in: .whitespaces) }
        if cells.first == "" { cells.removeFirst() }
        if cells.last == "" { cells.removeLast() }
        return cells
    }
}
