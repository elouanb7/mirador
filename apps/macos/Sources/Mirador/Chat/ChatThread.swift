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

    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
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
    @State private var hold = ChatThreadHold()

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
            }
            .scrollPosition($position)
            .defaultScrollAnchor(.bottom, for: .initialOffset)
            .modifier(ThreadProbe(sessionId: sessionId))
            .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, offset in
                hold.offset = offset
            }
            .onAppear {
                hold.keep = { [position = $position] offset in
                    // At an edge or a message (set here): at the point it stands, which stays.
                    guard !position.wrappedValue.isPositionedByUser else { return false }
                    position.wrappedValue.scrollTo(y: offset)
                    return true
                }
            }
            .onScrollGeometryChange(for: Bool.self) { geometry in
                geometry.contentOffset.y + geometry.containerSize.height >= geometry.contentSize.height - 48
            } action: { _, near in
                isNearBottom = near
            }
            .onScrollGeometryChange(for: Bool.self) { geometry in
                // A screen ahead: the page is read before the top is reached.
                geometry.contentOffset.y < max(160, geometry.containerSize.height)
            } action: { _, nearTop in
                // Near the top: the previous page, once at a time.
                guard nearTop, canLoadOlder, loadingAnchor == nil, pendingScroll == nil else { return }
                loadingAnchor = messages.first?.id
                onLoadOlder()
            }
            .onChange(of: messages.first?.id) {
                if scrollToPending() { return }
                // The older page arrived: the message that was on top stays there.
                guard let anchor = loadingAnchor else { return }
                loadingAnchor = nil
                guard let item = ChatThreadItem.items(messages).first(where: { $0.contains(anchor) }) else { return }
                position.scrollTo(id: item.id, anchor: .top)
            }
            .onChange(of: canLoadOlder) { _, can in
                // Nothing older: the busy line goes. Not while the page is read (it was always
                // the case: the place to keep was dropped before the page came).
                if !can, !isLoadingOlder { loadingAnchor = nil }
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
                scrollToPending()
            }
            .onChange(of: sessionId) {
                loadingAnchor = nil
                pendingScroll = nil
                highlighted = nil
                scrollToBottom(animated: false)
            }
            .overlay(alignment: .bottom) {
                // Only the button fades: the thread itself never animates with it.
                ZStack {
                    if !isNearBottom {
                        ScrollToBottomButton { scrollToBottom(animated: !reduceMotion) }
                            .padding(.bottom, Theme.Space.s3)
                            .transition(.opacity.combined(with: .scale(scale: 0.9)))
                    }
                }
                .animation(reduceMotion ? nil : .easeOut(duration: 0.15), value: isNearBottom)
            }
        }
    }

    /// Lazy while scrolling; a plain stack for the previews (drawn whole, then cut).
    @ViewBuilder
    private var content: some View {
        if isStatic {
            VStack(alignment: .leading, spacing: Theme.Space.s4) { rows }
                .modifier(ThreadColumn())
        } else {
            LazyVStack(alignment: .leading, spacing: Theme.Space.s4) {
                // The space above the first message, in the stack of scroll targets: outside
                // (a padding, a margin), the place a tool keeps as it opens was off by as much.
                Color.clear.frame(height: 0)
                rows
            }
            .scrollTargetLayout()
            .modifier(ThreadColumn(top: 0))
        }
    }

    @ViewBuilder
    private var rows: some View {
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
        ForEach(ChatThreadItem.items(messages)) { item in
            switch item {
            case .message(let message) where message.role == .user:
                UserBubble(message: message, isHighlighted: highlighted == message.id)
            case .message(let message):
                AssistantText(message: message, isHighlighted: highlighted == message.id)
            case .tools(let tools):
                ToolRun(tools: tools, highlighted: highlighted)
            }
        }
        if let runningLine {
            // The turn started with the user's last message, when it is among those read.
            ChatWorkingLine(text: runningLine, since: messages.last { $0.role == .user }?.at)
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
        if reduceMotion {
            position.scrollTo(id: item.id, anchor: .center)
        } else {
            withAnimation(.easeOut(duration: 0.25)) { position.scrollTo(id: item.id, anchor: .center) }
        }
        Task {
            try? await Task.sleep(for: .seconds(2))
            if highlighted == id { highlighted = nil }
        }
        return true
    }

    private func scrollToBottom(animated: Bool) {
        if animated {
            withAnimation(.easeOut(duration: 0.2)) { position.scrollTo(edge: .bottom) }
        } else {
            position.scrollTo(edge: .bottom)
        }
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

    func body(content: Content) -> some View {
        content
            .padding(.horizontal, Theme.Space.s8)
            .padding(.top, top)
            .padding(.bottom, Theme.Space.s6)
            .frame(maxWidth: ChatThread.maxWidth + 2 * Theme.Space.s8)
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

    func contains(_ messageId: String) -> Bool {
        switch self {
        case .message(let message): message.id == messageId
        case .tools(let tools): tools.contains { $0.id == messageId }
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

/// The user's message: on the right, at most 80 % wide, `fill`, radius 14; its images first,
/// as chips (a click shows the image).
private struct UserBubble: View {
    let message: ChatMessageView
    var isHighlighted = false

    var body: some View {
        HStack(spacing: 0) {
            Spacer(minLength: 120)
            VStack(alignment: .leading, spacing: 8) {
                if !message.images.isEmpty {
                    FlowLayout(spacing: 6, lineSpacing: 6) {
                        ForEach(Array(message.images.enumerated()), id: \.offset) { _, image in
                            ChatImageChip(path: image.path, name: image.name, sizeLabel: image.sizeLabel)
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
        .accessibilityElement(children: .contain)
        .accessibilityLabel(accessibilityText)
    }

    private var accessibilityText: String {
        let images = message.images.count
        guard images > 0 else { return tr("Demande : \(message.text)") }
        return tr(images, one: "Demande : \(message.text), \(images) image jointe", other: "Demande : \(message.text), \(images) images jointes")
    }
}

/// Claude's message: plain text, the width of the thread.
private struct AssistantText: View {
    let message: ChatMessageView
    var isHighlighted = false

    var body: some View {
        ChatMarkdownText(text: message.text, messageId: message.id)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(HighlightBackground(isOn: isHighlighted))
            .accessibilityElement(children: .combine)
            .accessibilityLabel(tr("Claude : \(message.text)"))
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
    /// Previews: the tools with a result are drawn open.
    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.chatThreadHold) private var hold

    @State private var isUnfolded = false
    @State private var expanded: Set<String> = []

    /// Above this many tools, the run is folded.
    private static let foldAbove = 4
    private static let shownWhenFolded = 3

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if isFolded {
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
                    isExpanded: expanded.contains(tool.id) || (isStatic && tool.output != nil),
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
        .onChange(of: highlighted) { _, id in
            if let id, tools.contains(where: { $0.id == id }) { isUnfolded = true }
        }
    }

    private var isFolded: Bool {
        !isUnfolded && tools.count > Self.foldAbove
    }

    /// The thread stays where it stands as the run opens or closes (no thread: the previews).
    private func keepPlace(then change: @escaping () -> Void) {
        if let hold { hold.keepPlace(then: change) } else { change() }
    }

    private var shown: [ChatMessageView] {
        isFolded ? Array(tools.suffix(Self.shownWhenFolded)) : tools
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
        guard let detail = tool.detail, !detail.isEmpty, detail != tool.text, detail != tool.toolTarget else { return nil }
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
                if let target = tool.toolTarget, !target.isEmpty {
                    Text(target)
                        .font(.code)
                        .foregroundStyle(Palette.ink2)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
            } else {
                Text(tool.text)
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
private struct DiffCounts: View {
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

/// An edit: each line with its number, removed in red, added in green, the lines around in
/// grey, each hunk under its `@@` header. Its first lines, the rest at the foot.
private struct DiffBlock: View {
    let lines: [DiffLineView]

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var showsAll = false
    private static let shownLines = 40

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(shown.enumerated()), id: \.offset) { _, line in
                    row(line)
                }
            }
            .font(.code)
            .textSelection(.enabled)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
            if !showsAll, lines.count > Self.shownLines {
                let more = lines.count - Self.shownLines
                CardFooter(text: tr(more, one: "\(more) ligne de plus dans la modification", other: "\(more) lignes de plus dans la modification")) {
                    withAnimation(ToolMotion.unfold(reduceMotion: reduceMotion)) { showsAll = true }
                }
                .transition(.opacity)
            }
        }
    }

    private var shown: [DiffLineView] {
        showsAll ? lines : Array(lines.prefix(Self.shownLines))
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

// MARK: - Markdown

/// A message's Markdown: paragraphs and lists with their inline styles (bold, italic, links,
/// `code` in SF Mono), headings in semibold, code blocks and tables in a `sunken` mono block.
struct ChatMarkdownText: View {
    let text: String
    /// The message's id: its Markdown is read once (`ChatMarkdown.rendered`), not at every
    /// update of the thread.
    var messageId: String? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            ForEach(Array(ChatMarkdown.rendered(text, messageId: messageId).enumerated()), id: \.offset) { _, block in
                switch block {
                case .paragraph(let source):
                    Text(source)
                        .font(.bodyText)
                        .lineSpacing(Theme.LineSpacing.body)
                        .foregroundStyle(Palette.ink)
                        .fixedSize(horizontal: false, vertical: true)
                case .heading(let source):
                    Text(source)
                        .font(.bodyStrong)
                        .foregroundStyle(Palette.ink)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.top, 2)
                case .code(let code):
                    Text(code)
                        .font(.code)
                        .lineSpacing(2)
                        .foregroundStyle(Palette.ink)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 8)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.sunken))
                }
            }
        }
        .textSelection(.enabled)
    }
}

/// Splits a message's Markdown into blocks SwiftUI can draw (Text draws inline styles only).
enum ChatMarkdown {
    enum Block: Hashable {
        /// Lines of text, list items included (« • »), inline Markdown kept.
        case paragraph(String)
        case heading(String)
        /// A fenced code block, or a table laid out in columns.
        case code(String)
    }

    /// A block as it is drawn: its inline styles read.
    enum Rendered: Sendable {
        case paragraph(AttributedString)
        case heading(AttributedString)
        case code(String)
    }

    /// The blocks of a message, read once: by its id and length (a message written further is
    /// read again). Without an id, read each time.
    static func rendered(_ text: String, messageId: String?) -> [Rendered] {
        guard let messageId else { return render(text) }
        return RenderedCache.shared.blocks(for: "\(messageId)#\(text.utf8.count)") { render(text) }
    }

    /// Reads the Markdown of these messages off the main thread, for when they are shown.
    static func prepare(_ messages: [ChatMessageView]) {
        let texts = messages.filter { $0.role != .tool && !$0.text.isEmpty }.map { ($0.id, $0.text) }
        guard !texts.isEmpty else { return }
        Task.detached(priority: .utility) {
            for (id, text) in texts { _ = rendered(text, messageId: id) }
        }
    }

    static func render(_ text: String) -> [Rendered] {
        blocks(text).map { block in
            switch block {
            case .paragraph(let source): .paragraph(inline(source))
            case .heading(let source): .heading(inline(source))
            case .code(let code): .code(code)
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
            if !table.isEmpty { blocks.append(.code(layOutTable(table))) }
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

    /// A Markdown table in columns, for a mono block. The separator row goes.
    private static func layOutTable(_ lines: [String]) -> String {
        let rows: [[String]] = lines.compactMap { line in
            var cells = line.split(separator: "|", omittingEmptySubsequences: false)
                .map { $0.trimmingCharacters(in: .whitespaces) }
            if cells.first == "" { cells.removeFirst() }
            if cells.last == "" { cells.removeLast() }
            let isSeparator = cells.allSatisfy { cell in
                !cell.isEmpty && cell.allSatisfy { $0 == "-" || $0 == ":" }
            }
            guard !isSeparator else { return nil }
            return cells.map { $0.replacingOccurrences(of: "**", with: "").replacingOccurrences(of: "`", with: "") }
        }
        let columns = rows.map(\.count).max() ?? 0
        let widths = (0..<columns).map { column in
            rows.map { column < $0.count ? $0[column].count : 0 }.max() ?? 0
        }
        return rows.map { row in
            (0..<columns).map { column in
                let cell = column < row.count ? row[column] : ""
                return cell.padding(toLength: widths[column], withPad: " ", startingAt: 0)
            }
            .joined(separator: "  ")
            .trimmingCharacters(in: .whitespaces)
        }
        .joined(separator: "\n")
    }
}
