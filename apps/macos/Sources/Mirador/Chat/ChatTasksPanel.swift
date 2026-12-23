import MiradorCore
import SwiftUI

/// « Agents et tâches », at the right of the thread: the agents the session started and what it
/// left running, those at work first. A click opens one in the same place: an agent's conversation
/// in the chat's own thread, or a command and the end of what it printed. Read only.
struct ChatTasksPanel: View {
    let tasks: ChatTasks
    var width = ChatPanelSize.linksWidth
    /// Milliseconds since 1970, for the thread's days.
    var now: Int64 = currentTimeMs()
    let onClose: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack(alignment: .topLeading) {
            if let id = tasks.openedId {
                TaskContent(tasks: tasks, now: now, onClose: onClose)
                    .id(id)
                    .transition(arrival)
            } else {
                TaskList(tasks: tasks, onClose: onClose)
                    // Another conversation's starts from its top.
                    .id(tasks.sessionId)
                    .transition(arrival)
            }
        }
        // At its width from the start: only the panel's edge moves, no line wraps on the way.
        .frame(width: width)
        .animation(nil, value: tasks.turns)
        .frame(width: width, alignment: .leading)
        .clipped()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Agents et tâches"))
    }

    /// In over the panel, which stays; the one before goes at once (their texts would overlap).
    private var arrival: AnyTransition {
        guard !reduceMotion else { return .identity }
        return .asymmetric(insertion: .opacity.animation(.easeOut(duration: 0.15)), removal: .identity)
    }
}

// MARK: - The list

private struct TaskList: View {
    let tasks: ChatTasks
    let onClose: () -> Void

    @Environment(\.chatStaticRendering) private var isStatic
    @State private var position: ScrollPosition

    init(tasks: ChatTasks, onClose: @escaping () -> Void) {
        self.tasks = tasks
        self.onClose = onClose
        // Back from one of them: where it was left.
        _position = State(initialValue: ScrollPosition(y: tasks.listOffset))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Text(tr("Agents et tâches"))
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                ChatIconButton(label: tr("Replier le panneau"), systemImage: "xmark", size: 24, action: onClose)
            }
            .padding(.horizontal, 16)
            .padding(.top, 14)
            .padding(.bottom, 6)

            content
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
    }

    @ViewBuilder
    private var content: some View {
        if let list = tasks.list {
            if list.items.isEmpty {
                PanelSentence(text: tr("Aucun agent ni tâche dans cette conversation."))
            } else if isStatic {
                Color.clear
                    .overlay(alignment: .top) { rows(list).fixedSize(horizontal: false, vertical: true) }
                    .clipped()
            } else {
                ScrollView { rows(list) }
                    .scrollPosition($position)
                    .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, offset in
                        tasks.listOffset = offset
                    }
            }
        } else if let error = tasks.listError {
            PanelSentence(text: error)
        } else {
            PanelReading()
        }
    }

    private func rows(_ list: SessionTasksView) -> some View {
        let atWork = list.items.filter { $0.state == .atWork }
        let ended = list.items.filter { $0.state != .atWork }
        return LazyVStack(alignment: .leading, spacing: 0) {
            if !atWork.isEmpty {
                group(tr("En cours"), isFirst: true)
                ForEach(atWork, id: \.id) { task in TaskRow(task: task) { tasks.open(task) } }
            }
            if !ended.isEmpty {
                group(tr("Terminés"), isFirst: atWork.isEmpty)
                ForEach(ended, id: \.id) { task in TaskRow(task: task) { tasks.open(task) } }
            }
            if let older = list.olderLabel {
                Text(older)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .padding(.horizontal, 8)
                    .padding(.top, 8)
            }
        }
        .padding(.horizontal, 8)
        .padding(.bottom, 12)
    }

    private func group(_ title: String, isFirst: Bool) -> some View {
        Text(title)
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(Palette.ink3)
            .padding(.horizontal, 8)
            .padding(.top, isFirst ? 6 : 16)
            .padding(.bottom, 4)
            .accessibilityAddTraits(.isHeader)
    }
}

/// An agent or a task: what kind it is, what it is for, what it does (or how it ended), who
/// started it; how long at the right, and the shape of its state.
private struct TaskRow: View {
    let task: SessionTaskView
    let onOpen: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: onOpen) {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: task.kind.symbol)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
                    .frame(width: 28, height: 28)
                    .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous)))
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 6) {
                        Text(task.title)
                            .font(task.isTitledByCommand ? .code : .system(size: 13))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                            .truncationMode(.tail)
                        Spacer(minLength: 4)
                        if let duration = task.durationLabel {
                            Text(duration)
                                .font(.system(size: 11))
                                .monospacedDigit()
                                .foregroundStyle(Palette.ink3)
                                .lineLimit(1)
                                .fixedSize()
                        }
                        TaskStateGlyph(state: task.state)
                    }
                    .frame(height: 16)
                    line
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    if let parent = task.parentLabel {
                        HStack(spacing: 4) {
                            Image(systemName: "arrow.turn.down.right")
                                .font(.system(size: 8, weight: .medium))
                            Text(parent)
                                .font(.system(size: 11))
                                .lineLimit(1)
                                .truncationMode(.tail)
                        }
                        .foregroundStyle(Palette.ink3)
                    }
                }
            }
            .padding(8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(isHovered ? Palette.hover : .clear)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help([task.title, task.timeLabel, task.tokensLabel].compactMap { $0 }.joined(separator: "\n"))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spokenLabel)
        .accessibilityAddTraits(.isButton)
    }

    /// At work, what it does now. Ended, how when it did not go to its end, then what it was.
    private var line: Text {
        let detail = task.isTitledByCommand ? nil : task.detail
        switch task.state {
        case .atWork: return Text(task.activity ?? detail ?? task.stateLabel)
        case .done: return Text(detail ?? task.stateLabel)
        case .failed, .stopped, .lost:
            let state = Text(task.stateLabel).foregroundStyle(task.state == .failed ? Palette.danger : Palette.ink2)
            return detail.map { Text("\(state) · \($0)") } ?? state
        }
    }

    private var spokenLabel: String {
        let state = task.state == .failed ? "\(task.stateLabel), \(task.timeLabel)" : task.timeLabel
        return [task.kind.name, task.title, state, task.activity ?? task.detail, task.tokensLabel, task.parentLabel]
            .compactMap { $0 }.joined(separator: ", ")
    }
}

/// The shape of a state, which tells it without its color: the open ring of what runs, a check, a
/// cross; barred when stopped; a question when nothing tells how far it went.
private struct TaskStateGlyph: View {
    let state: SessionTaskState

    var body: some View {
        Group {
            switch state {
            case .atWork: StateGlyph(state: .running, size: 11)
            case .done: symbol("checkmark", Palette.done, weight: .bold)
            case .failed: symbol("xmark", Palette.danger, weight: .bold)
            case .stopped: symbol("slash.circle", Palette.ink3, size: 11)
            case .lost: symbol("questionmark.circle", Palette.ink3, size: 11)
            }
        }
        .frame(width: 12, height: 12)
        .accessibilityHidden(true)
    }

    private func symbol(_ name: String, _ color: Color, size: CGFloat = 10, weight: Font.Weight = .medium) -> some View {
        Image(systemName: name)
            .font(.system(size: size, weight: weight))
            .foregroundStyle(color)
    }
}

extension SessionTaskKind {
    fileprivate var symbol: String {
        switch self {
        case .agent: "bubble.left"
        case .command: "terminal"
        case .monitor: "eye"
        case .other: "square.stack"
        }
    }

    fileprivate var name: String {
        switch self {
        case .agent: tr("Agent")
        case .command: tr("Commande")
        case .monitor: tr("Surveillance")
        case .other: tr("Tâche")
        }
    }
}

extension SessionTaskView {
    /// Nobody said what the command is for: it is its own title.
    fileprivate var isTitledByCommand: Bool { kind != .agent && detail == title }
}

// MARK: - One of them

private struct TaskContent: View {
    let tasks: ChatTasks
    let now: Int64
    let onClose: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            TaskHeader(tasks: tasks, onClose: onClose)
            Rectangle().fill(Palette.line).frame(height: 1)
            content
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        }
    }

    @ViewBuilder
    private var content: some View {
        if !tasks.hasContent {
            if let error = tasks.contentError {
                PanelSentence(text: error).padding(.top, 4)
            } else {
                PanelReading().padding(.top, 4)
            }
        } else if tasks.isAgent {
            AgentThread(tasks: tasks, now: now)
        } else {
            CommandContent(tasks: tasks)
        }
    }
}

/// « ‹ », the title, then where it stands; what the agent is and who started it.
private struct TaskHeader: View {
    let tasks: ChatTasks
    let onClose: () -> Void

    var body: some View {
        HStack(alignment: .top, spacing: 4) {
            ChatIconButton(label: tr("Retour à la liste"), systemImage: "chevron.left", size: 24, action: tasks.backToList)
            if let task = tasks.task {
                VStack(alignment: .leading, spacing: 3) {
                    Text(task.title)
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(2)
                        .truncationMode(.tail)
                        .fixedSize(horizontal: false, vertical: true)
                        .help(task.title)
                        .accessibilityAddTraits(.isHeader)
                    FlowLayout(spacing: 10, lineSpacing: 2) {
                        HStack(spacing: 5) {
                            TaskStateGlyph(state: task.state)
                            Text(task.timeLabel)
                                .foregroundStyle(Palette.ink2)
                        }
                        if let tokens = task.tokensLabel {
                            Text(tokens)
                                .foregroundStyle(Palette.ink3)
                        }
                    }
                    .font(.system(size: 12))
                    .monospacedDigit()
                    .lineLimit(1)
                    if let origin = origin(of: task) {
                        Text(origin)
                            .font(.system(size: 11))
                            .foregroundStyle(Palette.ink3)
                            .lineLimit(2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                // The title level with the buttons.
                .padding(.top, 4)
            }
            Spacer(minLength: 0)
            ChatIconButton(label: tr("Replier le panneau"), systemImage: "xmark", size: 24, action: onClose)
        }
        .padding(.leading, 10)
        .padding(.trailing, 16)
        .padding(.top, 14)
        .padding(.bottom, 10)
    }

    /// « Explore · Opus 5.5 · Lancé par Revue du cœur »; a command's own words are under.
    private func origin(of task: SessionTaskView) -> String? {
        let parts = [task.kind == .agent ? task.detail : nil, task.parentLabel].compactMap { $0 }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }
}

/// An agent's conversation in the chat's thread, without what writes: no composer, no bookmark.
/// Read apart from the header: the time that passes does not draw the messages again.
private struct AgentThread: View {
    let tasks: ChatTasks
    let now: Int64

    @Environment(\.chatSpeaker) private var speaker

    var body: some View {
        if tasks.messages.isEmpty {
            PanelSentence(text: tr("Aucun message pour l’instant")).padding(.top, 4)
        } else {
            ChatThread(
                sessionId: tasks.openedId ?? "", messages: tasks.messages,
                canLoadOlder: tasks.canLoadOlder, isLoadingOlder: tasks.isLoadingOlder, onLoadOlder: tasks.loadOlder,
                runningLine: tasks.isAtWork ? tr("\(speaker) travaille…") : nil, now: now, pinsPrompt: false
            )
            .environment(\.chatGutter, Theme.Space.s4)
            .environment(\.chatBookmarks, nil)
            .environment(\.chatThreadProbe, nil)
        }
    }
}

/// The command, then the end of what it printed.
private struct CommandContent: View {
    let tasks: ChatTasks

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let command = tasks.command, !command.isEmpty {
                PartHeader(title: tr("Commande"), copyLabel: tr("Copier la commande")) { command }
                CommandBlock(command: command)
                    .padding(.horizontal, 16)
            }
            PartHeader(
                title: tr("Sortie"), failure: tasks.task.flatMap { $0.state == .failed ? $0.stateLabel : nil },
                copyLabel: tasks.output.isEmpty ? nil : tr("Copier la sortie")
            ) { tasks.output }
            if let note = tasks.outputNote {
                Text(note)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 16)
                    .padding(.bottom, 4)
            }
            if !tasks.output.isEmpty {
                OutputText(text: tasks.output)
            }
        }
        .padding(.top, 2)
    }
}

/// « Commande », « Sortie » and how it failed, « Copier » at the right.
private struct PartHeader: View {
    let title: String
    var failure: String? = nil
    let copyLabel: String?
    let text: () -> String

    var body: some View {
        HStack(spacing: 8) {
            Text(title)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Palette.ink3)
                .accessibilityAddTraits(.isHeader)
            if let failure {
                HStack(spacing: 5) {
                    TaskStateGlyph(state: .failed)
                    Text(failure)
                }
                .font(.system(size: 12))
                .foregroundStyle(Palette.danger)
                .lineLimit(1)
            }
            Spacer(minLength: 0)
            if let copyLabel {
                ChatCopyButton(label: copyLabel, text: text, size: 24)
            }
        }
        .frame(height: 24)
        .padding(.leading, 16)
        .padding(.trailing, 16)
        .padding(.top, 8)
        .padding(.bottom, 4)
    }
}

/// The whole command on `sunken`: its first lines, the others on a click.
private struct CommandBlock: View {
    let command: String

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var isUnfolded = false
    /// Its height whole, and as shown while folded.
    @State private var wholeHeight: CGFloat = 0
    @State private var foldedHeight: CGFloat = 0

    private static let shownLines = 4
    /// Unfolded, it leaves room for its output and scrolls.
    private static let maxHeight: CGFloat = 260

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if isUnfolded {
                ScrollView { text }
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(height: min(wholeHeight, Self.maxHeight))
            } else {
                text
                    .lineLimit(Self.shownLines)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { foldedHeight = $0 }
            }
            if isUnfolded || wholeHeight > foldedHeight + 1 {
                Button {
                    withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) { isUnfolded.toggle() }
                } label: {
                    Text(isUnfolded ? tr("Replier") : tr("Afficher toute la commande"))
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink2)
                        .padding(.horizontal, 10)
                        .frame(maxWidth: .infinity, minHeight: 28, alignment: .leading)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .overlay(alignment: .top) { Rectangle().fill(Palette.line).frame(height: 1) }
            }
        }
        .background(alignment: .top) {
            text
                .fixedSize(horizontal: false, vertical: true)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { wholeHeight = $0 }
                .hidden()
        }
        .background(Palette.sunken)
        .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous))
    }

    private var text: some View {
        Text(command)
            .font(.code)
            .lineSpacing(2)
            .foregroundStyle(Palette.ink)
            .textSelection(.enabled)
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// What the command printed, opened at its end, where it stays as lines come unless the user
/// scrolled up to read.
private struct OutputText: View {
    let text: String

    @Environment(\.chatStaticRendering) private var isStatic
    @State private var position = ScrollPosition(edge: .bottom)
    @State private var isAtEnd = true

    var body: some View {
        if isStatic {
            // From its top when it fits, as in the scroll view.
            ViewThatFits(in: .vertical) {
                lines
                Color.clear
                    .overlay(alignment: .bottom) { lines }
                    .clipped()
            }
        } else {
            ScrollView { lines }
                .scrollPosition($position)
                .defaultScrollAnchor(.bottom, for: .initialOffset)
                .onScrollGeometryChange(for: Bool.self) { geometry in
                    geometry.contentOffset.y + geometry.containerSize.height >= geometry.contentSize.height - 24
                } action: { _, atEnd in
                    isAtEnd = atEnd
                }
                .onChange(of: text) {
                    if isAtEnd { position.scrollTo(edge: .bottom) }
                }
        }
    }

    private var lines: some View {
        Text(text)
            .font(.code)
            .lineSpacing(3)
            .foregroundStyle(Palette.ink2)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 16)
            .padding(.top, 4)
            .padding(.bottom, 16)
            .frame(maxWidth: .infinity, alignment: .topLeading)
    }
}

// MARK: - Small pieces

/// Why there is nothing to show, in a sentence.
private struct PanelSentence: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 12))
            .lineSpacing(Theme.LineSpacing.small)
            .foregroundStyle(Palette.ink3)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// « Lecture… », only when the reading lasts: a quick one shows nothing rather than a flash.
private struct PanelReading: View {
    @State private var isShown = false

    var body: some View {
        HStack(spacing: 8) {
            if isShown {
                BusyIndicator()
                Text(tr("Lecture…"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .task {
            try? await Task.sleep(for: .milliseconds(300))
            isShown = !Task.isCancelled
        }
    }
}
