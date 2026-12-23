import AppKit
import MiradorCore
import Observation
import SwiftUI

// « Agents et tâches » (core `session_tasks`): what a session runs besides its own turn, the
// agents it started and what it left running in the background. Read only: nothing here stops,
// sends or answers anything.

/// The panel of one place the chat shows in (`ChatState`): the list of a conversation's agents and
/// tasks, or one of them opened. Apart from the chat's own state: a read every 3 s draws the panel
/// again, never the thread beside it.
@MainActor
@Observable
final class ChatTasks {
    private(set) var isOpen = false
    /// The conversation shown.
    private(set) var sessionId: String?
    /// The agent or the task opened; nil: the list.
    private(set) var openedId: String?
    /// Counts the moves between the list and one of them made with a click: these are animated,
    /// not the return to the list with another conversation.
    private(set) var turns = 0

    /// As last read; nil until then.
    private(set) var list: SessionTasksView?
    /// Why it could not be read, while none was.
    private(set) var listError: String?
    /// The conversations known to have some, ended ones included: their button shows.
    private var known: Set<String> = []

    /// The one opened, as last read.
    private(set) var task: SessionTaskView?
    private(set) var isAtWork = false
    /// It has a conversation, rather than an output.
    private(set) var isAgent = false
    /// The whole command; nil for an agent.
    private(set) var command: String?
    /// An agent's conversation, oldest first.
    private(set) var messages: [ChatMessageView] = []
    /// The end of what a command printed, with the lines read before it.
    private(set) var output = ""
    private(set) var outputNote: String?
    private(set) var contentError: String?
    /// Its content was read at least once.
    private(set) var hasContent = false

    /// Where the list was scrolled to when one was opened: it comes back there.
    @ObservationIgnored var listOffset: CGFloat = 0

    // MARK: The messages of an agent, by pages

    private(set) var messageLimit = ChatState.messagePage
    private var readLimit = ChatState.messagePage
    var isLoadingOlder: Bool { messageLimit > readLimit }
    /// The core gave as many messages as asked: older ones may be left.
    var canLoadOlder: Bool { messages.count >= readLimit && !isLoadingOlder }

    func loadOlder() {
        if canLoadOlder { messageLimit += ChatState.messagePage }
    }

    // MARK: Clicks

    /// The conversation has at least one, at work or ended.
    var hasSome: Bool { sessionId.map(known.contains) ?? false }

    func toggle() {
        if isOpen { close() } else { isOpen = true }
    }

    func close() {
        if isOpen { isOpen = false }
        leaveContent()
    }

    func open(_ task: SessionTaskView) {
        leaveContent()
        openedId = task.id
        self.task = task
        isAtWork = task.state == .atWork
        isAgent = task.kind == .agent
        turns += 1
    }

    func backToList() {
        leaveContent()
        turns += 1
    }

    /// Another conversation: its list, whatever was opened in the one before.
    func show(session id: String?) {
        guard id != sessionId else { return }
        leaveContent()
        sessionId = id
        list = nil
        listError = nil
        listOffset = 0
    }

    private func leaveContent() {
        guard openedId != nil else { return }
        openedId = nil
        task = nil
        isAtWork = false
        isAgent = false
        command = nil
        messages = []
        output = ""
        outputNote = nil
        contentError = nil
        hasContent = false
        messageLimit = ChatState.messagePage
        readLimit = ChatState.messagePage
    }

    // MARK: Reading

    /// Between two reads while the panel is seen.
    static let interval: Duration = .seconds(3)

    /// The read under way. One at a time: the next one waits for its end.
    @ObservationIgnored private var reading: Task<Void, Never>?

    /// Reads what the panel shows, again and again until cancelled; for one that ended, a last
    /// time. Folded, once: whether the conversation has any, for the button.
    func follow(with model: any ChatModel) async {
        guard let sessionId else { return }
        guard isOpen else {
            if !hasSome { await readList(of: sessionId, with: model) }
            return
        }
        // What it wrote as it ended comes after the read that saw it at work.
        var isLastRead = !isAtWork
        while !Task.isCancelled {
            if let openedId {
                await readContent(of: openedId, in: sessionId, with: model)
                if !isAtWork, isLastRead { return }
                isLastRead = !isAtWork
            } else {
                await readList(of: sessionId, with: model)
            }
            try? await Task.sleep(for: Self.interval)
        }
    }

    private func readList(of sessionId: String, with model: any ChatModel) async {
        await alone { [weak self] in
            let read = await model.sessionTasks(sessionId)
            self?.receive(read, for: sessionId)
        }
    }

    private func readContent(of id: String, in sessionId: String, with model: any ChatModel) async {
        let limit = messageLimit
        await alone { [weak self] in
            let read = await model.sessionTaskContent(sessionId, taskId: id, limit: UInt32(clamping: limit))
            self?.receive(read, of: id, in: sessionId, limit: limit)
        }
    }

    /// Leaves a read that nobody waits for any more to its end, and starts none before it.
    private func alone(_ read: @escaping @MainActor () async -> Void) async {
        await reading?.value
        guard !Task.isCancelled else { return }
        let task = Task { await read() }
        reading = task
        await task.value
    }

    /// Only what changed is set. An answer for another conversation is dropped.
    func receive(_ read: Result<SessionTasksView, ChatComposeError>, for id: String) {
        guard id == sessionId else { return }
        switch read {
        case .success(let view):
            if list != view { list = view }
            if listError != nil { listError = nil }
            if !view.items.isEmpty, !known.contains(id) { known.insert(id) }
        case .failure(let error):
            // The last list stays.
            if list == nil, listError != error.message { listError = error.message }
        }
    }

    /// An answer for another one, or for the same one closed since, is dropped.
    func receive(
        _ read: Result<SessionTaskContentView, ChatComposeError>, of id: String, in session: String,
        limit: Int = ChatState.messagePage
    ) {
        guard session == sessionId, id == openedId else { return }
        switch read {
        case .success(let view):
            if task != view.task { task = view.task }
            let atWork = view.task.state == .atWork
            if isAtWork != atWork { isAtWork = atWork }
            if command != view.command { command = view.command }
            // Fewer messages than asked for since would take the older page back.
            if limit == messageLimit {
                if readLimit != limit { readLimit = limit }
                if messages != view.messages { messages = view.messages }
            }
            let end = TaskOutputEnd.joined(output, view.output)
            if output != end { output = end }
            if outputNote != view.outputNote { outputNote = view.outputNote }
            if contentError != nil { contentError = nil }
            if !hasContent { hasContent = true }
        case .failure(let error):
            // What was read stays.
            if !hasContent, contentError != error.message { contentError = error.message }
        }
    }
}

/// The core gives the last lines of an output. Those read before stay above them: the text does not
/// slide under the eyes of who scrolled up in it.
enum TaskOutputEnd {
    /// Beyond, the oldest lines go.
    static let kept = 1_000

    static func joined(_ shown: String, _ read: String) -> String {
        if shown.isEmpty || read.hasPrefix(shown) { return read }
        let old = shown.split(separator: "\n", omittingEmptySubsequences: false)
        let new = read.split(separator: "\n", omittingEmptySubsequences: false)
        // The last line shown may have been written further since.
        guard let first = new.first, let last = old.last,
              let start = old.indices.first(where: { index in
                  let common = old.count - 1 - index
                  return old[index] == first && common > 0 && common < new.count && new[common].hasPrefix(last)
                      && old[index..<(old.count - 1)].elementsEqual(new[..<common])
              })
        else { return read }
        return (old[..<start] + new).suffix(kept).joined(separator: "\n")
    }
}

// MARK: - The reader

extension EnvironmentValues {
    /// The checks' windows, which AppKit counts as hidden: whether they are seen. Nil in the app:
    /// AppKit says it.
    @Entry var chatIsSeen: Bool? = nil
}

/// Reads for the panel while it is on screen, off the views that draw it: nothing while the window
/// is hidden, at once when what is at work changes. Draws nothing.
struct ChatTasksReader: View {
    let tasks: ChatTasks
    let model: any ChatModel
    /// The chat is open.
    let isShown: Bool
    let atWork: TasksAtWorkView?

    @Environment(\.chatIsSeen) private var saidSeen
    @State private var isWindowSeen = true

    private struct Key: Equatable {
        let tasks: ObjectIdentifier
        let isRead: Bool
        let sessionId: String?
        let isOpen: Bool
        let openedId: String?
        let limit: Int
        let atWork: TasksAtWorkView?
        let language: String
    }

    var body: some View {
        let isRead = isShown && (saidSeen ?? isWindowSeen)
        WindowSight { isWindowSeen = $0 }
            .frame(width: 0, height: 0)
            .accessibilityHidden(true)
            .task(id: Key(
                tasks: ObjectIdentifier(tasks), isRead: isRead, sessionId: tasks.sessionId, isOpen: tasks.isOpen,
                openedId: tasks.openedId, limit: tasks.messageLimit, atWork: atWork,
                language: "\(Localizer.shared.language)")
            ) {
                if isRead { await tasks.follow(with: model) }
            }
    }
}

/// Says whether its window can be seen: not behind the others, in the Dock or on another desktop.
private struct WindowSight: NSViewRepresentable {
    let onChange: (Bool) -> Void

    func makeNSView(context: Context) -> SightView { SightView() }
    func updateNSView(_ view: SightView, context: Context) { view.onChange = onChange }

    final class SightView: NSView {
        var onChange: (Bool) -> Void = { _ in }
        private var observer: (any NSObjectProtocol)?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            observer.map(NotificationCenter.default.removeObserver)
            observer = nil
            guard let window else { return }
            observer = NotificationCenter.default.addObserver(
                forName: NSWindow.didChangeOcclusionStateNotification, object: window, queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated { self?.tell() }
            }
            // A window counts as hidden until it is ordered in: heard then.
            if window.isVisible { tell() }
        }

        /// Not at once: the view may be moving to its window as SwiftUI updates it.
        private func tell() {
            Task { @MainActor [weak self] in
                guard let self, let window else { return }
                onChange(window.occlusionState.contains(.visible))
            }
        }
    }
}
