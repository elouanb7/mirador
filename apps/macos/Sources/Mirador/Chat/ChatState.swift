import Foundation
import MiradorCore
import Observation

/// The state of one place the chat shows in: over the main window, or a tab of a detached one
/// (each owned by its `WindowState`). Open or not, the conversation shown, its messages, what is
/// open around them. What the places share is in `store`.
@MainActor
@Observable
final class ChatState {
    let store: ChatStore
    /// A tab of a detached window (ChatWindows) rather than the chat over the main window.
    let isDetached: Bool
    /// This place's new conversation, among the drafts of `store`.
    let newDraftKey: String

    init(store: ChatStore = ChatStore(), isDetached: Bool = false) {
        self.store = store
        self.isDetached = isDetached
        newDraftKey = isDetached ? "new-\(UUID().uuidString)" : "new"
    }

    /// On screen: over the main window, or the tab shown by a window that is.
    var isOpen = false
    private(set) var selection: ChatSelection = .new

    // MARK: Its window

    /// The detached windows; nil in the previews.
    @ObservationIgnored weak var windows: ChatWindows?
    /// The detached window showing this tab has the keyboard.
    var isWindowKey = false
    /// The conversations, in a menu under the title of a narrow window.
    var isListShown = false
    /// « Images et liens » in its window: over the thread when narrow, so closed at first.
    private(set) var isWindowLinksPanelOpen = false

    /// Over the main window, which lets go of the pointer meanwhile.
    var isOverWindow: Bool { isOpen && !isDetached }

    // MARK: The list of conversations

    /// « Rechercher une conversation ».
    var listQuery = ""
    /// What it found, for `listSearched`.
    private(set) var listMatches: [ConversationMatch] = []
    private(set) var listSearched = ""
    /// « Signets » in place of the conversations.
    var showsBookmarks = false
    /// The bookmarks of the conversation shown, for the buttons under its answers.
    @ObservationIgnored private(set) lazy var bookmarks = ChatBookmarks(chat: self)
    /// Bumped by ⇧⌘F: the list's field takes the keyboard.
    private(set) var listFocusRequest = 0

    var trimmedListQuery: String { listQuery.trimmingCharacters(in: .whitespacesAndNewlines) }

    func receive(matches: [ConversationMatch], for words: String) {
        listMatches = matches
        listSearched = words
    }

    /// ⇧⌘F: the conversations (in their menu when the window is narrow), their field ready.
    func openListSearch() {
        if isDetached { isListShown = true }
        showsBookmarks = false
        listFocusRequest += 1
    }

    // MARK: Messages

    /// The messages of `messagesSession`, oldest first.
    private(set) var messages: [ChatMessageView] = []
    private(set) var messagesSession: String?
    /// How many of the conversation's latest messages are read: a page at first, one more each
    /// time the thread is scrolled to its top.
    private(set) var messageLimit = ChatState.messagePage
    /// The limit of the last read received for the selected conversation.
    private(set) var readLimit = ChatState.messagePage
    /// The core gave as many messages as asked: older ones may be left.
    var canLoadOlder: Bool { messages.count >= readLimit && !isLoadingOlder }
    /// A page asked for is being read. Not « nothing older »: the thread keeps its place for it.
    var isLoadingOlder: Bool { messageLimit > readLimit }
    nonisolated static let messagePage = 60

    /// The next page of older messages, read at the next round.
    func loadOlder() {
        guard canLoadOlder else { return }
        messageLimit += Self.messagePage
    }

    var launched: LaunchedRequest?

    /// Bumped to move the keyboard focus to the composer.
    private(set) var focusRequest = 0
    /// A read is under way (reads are not stacked).
    @ObservationIgnored var isReading = false

    /// The selected conversation, from the last list; kept when it leaves the list.
    private(set) var selectedConversation: ConversationView?

    /// « Dictée » in the composer: one at a time; it stops when the chat closes or another
    /// conversation shows, its text going to the draft it was for.
    let dictation = DictationController()

    // MARK: Around the thread

    var linkFilter: ChatLinkFilter = .all
    /// The message the thread scrolls to (a link's), once it is read.
    private(set) var scrollRequest: ChatScrollRequest?
    /// « Modifications » is open, in the place of « Images et liens »; closed with the
    /// conversation.
    private(set) var isChangesPanelOpen = false
    /// « Agents et tâches », in the same place too; open or not from one conversation to another.
    @ObservationIgnored let tasks = ChatTasks()
    /// « Rechercher dans la conversation », while its bar is open.
    var find: ChatFind?
    /// The user's message above or below, asked with ⌥⌘↑ or ⌥⌘↓.
    private(set) var promptStep: ChatPromptStep?

    func goToPrompt(_ delta: Int) {
        promptStep = ChatPromptStep(delta: delta, serial: (promptStep?.serial ?? 0) + 1)
    }

    func toggleChangesPanel() {
        tasks.close()
        isChangesPanelOpen.toggle()
    }

    func toggleTasksPanel() {
        isChangesPanelOpen = false
        tasks.toggle()
    }

    /// ⌘F: opens the bar; already open, its field takes the keyboard again.
    func openFind() {
        guard selection.sessionId != nil else { return }
        if find == nil { find = ChatFind() } else { find?.focusRequest += 1 }
    }

    func closeFind() {
        find = nil
        focusComposer()
    }

    // MARK: Composer

    /// The list open above the composer, if any.
    var popup: ChatPopup?

    /// The draft the composer shows: the session's, or the new conversation's.
    var draftKey: String { selection.sessionId ?? newDraftKey }

    func focusComposer() {
        focusRequest = store.nextFocusRequest()
    }

    func attach(_ items: [ChatAttachment], to key: String) {
        var list = store.attachments[key] ?? []
        for item in items where !list.contains(where: { $0.path == item.path }) {
            list.append(item)
        }
        store.attachments[key] = list
    }

    func removeAttachment(_ id: UUID, from key: String) {
        store.attachments[key]?.removeAll { $0.id == id }
    }

    // MARK: Opening and selecting

    /// Opens the chat on a session's conversation (the overview's rows, the notch).
    func openConversation(_ sessionId: String) {
        open(.session(sessionId))
    }

    /// Over the main window, whatever is detached: « Nouvelle tâche », ⌘K and the sessions of its
    /// pages stay in it. A conversation already open in a detached window shows there instead of
    /// twice. What is asked from elsewhere (the notch, the shortcut): `ChatWindows.openFromOutside`.
    func open(_ selection: ChatSelection? = nil) {
        if !isDetached, let windows {
            if let id = selection?.sessionId, windows.showTab(ofSession: id) { return }
            // The one left here is in a detached window since: a new one takes its place.
            if selection == nil, let id = self.selection.sessionId, windows.hasTab(ofSession: id) { select(.new) }
        }
        if let selection { select(selection) }
        isOpen = true
        focusComposer()
    }

    func close() {
        guard !isDetached else {
            windows?.close(self)
            return
        }
        hide()
        isOpen = false
    }

    /// Off the screen: what it listens to and what it opened over the thread go.
    func hide() {
        dictation.detach()
        find = nil
        popup = nil
        isListShown = false
    }

    /// Behind « Modifications » or « Agents et tâches », it comes back in front rather than closing.
    func toggleLinksPanel() {
        let opens = isChangesPanelOpen || tasks.isOpen || !showsLinksPanel
        isChangesPanelOpen = false
        tasks.close()
        if isDetached { isWindowLinksPanelOpen = opens } else { store.isLinksPanelOpen = opens }
    }

    var showsLinksPanel: Bool { isDetached ? isWindowLinksPanelOpen : store.isLinksPanelOpen }

    /// A link or a change was picked in a panel that covers the thread: it goes.
    func closeSidePanels() {
        isChangesPanelOpen = false
        tasks.close()
        if isDetached { isWindowLinksPanelOpen = false } else { store.isLinksPanelOpen = false }
    }

    /// Scrolls the thread to a message (the one a link was sent in, a change, a search's),
    /// reading older pages first when it is further up than those read.
    func jump(to messageId: String, messagesFromEnd: UInt64, opensTool: Bool = false) {
        let needed = Int(clamping: messagesFromEnd)
        if needed > messageLimit {
            // Whole pages, and one more above for its context.
            messageLimit = (needed / Self.messagePage + 1) * Self.messagePage
        }
        scrollRequest = ChatScrollRequest(
            messageId: messageId, opensTool: opensTool, serial: (scrollRequest?.serial ?? 0) + 1)
    }

    /// `conversation`: the selected one when the list may not hold it (older than its 7 days:
    /// found by a search, a bookmark's).
    func select(_ selection: ChatSelection, conversation: ConversationView? = nil) {
        if selection != self.selection {
            messageLimit = Self.messagePage
            readLimit = Self.messagePage
            popup = nil
            find = nil
            isChangesPanelOpen = false
            dictation.detach()
        }
        isListShown = false
        let previous = self.selection
        self.selection = selection
        tasks.show(session: selection.sessionId)
        selectedConversation = selection.sessionId.flatMap { id in
            store.conversation(id) ?? conversation ?? (selectedConversation?.sessionId == id ? selectedConversation : nil)
        }
        // Read before: shown at once, the next read brings what changed since.
        if let id = selection.sessionId, id != messagesSession, let cached = store.cachedMessages(id) {
            messages = cached
            messagesSession = id
            store.applyDetails(of: id)
        } else if selection.sessionId != nil, previous.sessionId == nil, messagesSession != selection.sessionId {
            // From a new conversation: « Lecture… » rather than a conversation shown long ago.
            messages = []
            messagesSession = nil
        }
        if selection == .new {
            // « Nouvelle conversation » again: the launched request is left to Cursor.
            launched = nil
        }
        windows?.tabsChanged()
        focusComposer()
    }

    /// The messages to show: those of the selected conversation once read; until then, those
    /// of the conversation shown before (`messagesSession`), so the thread does not go blank.
    var shownMessages: [ChatMessageView] {
        guard selection.sessionId != nil, messagesSession != nil else { return [] }
        return messages
    }

    /// The selected conversation's messages are being read for the first time.
    var isLoadingMessages: Bool {
        guard let id = selection.sessionId else { return false }
        return id != messagesSession
    }

    // MARK: Receiving

    /// Only what changed is set: an equal list read every 2 s redraws nothing.
    func receive(conversations list: [ConversationView], now: Int64) {
        store.receive(conversations: list)
        if let id = selection.sessionId, let current = list.first(where: { $0.sessionId == id }) {
            receive(selected: current)
        }
        adoptLaunchedSession(from: list, now: now)
    }

    /// The selected conversation read alone: it is older than the list.
    func receive(selected conversation: ConversationView) {
        guard conversation.sessionId == selection.sessionId, selectedConversation != conversation else { return }
        selectedConversation = conversation
    }

    func receive(messages list: [ChatMessageView], for sessionId: String, limit: Int) {
        store.cache(messages: list, for: sessionId)
        guard selection.sessionId == sessionId else { return }
        if readLimit != limit { readLimit = limit }
        if messagesSession != sessionId || messages != list {
            messages = list
            messagesSession = sessionId
        }
    }

    /// Stand-in until the core links a launch to its session (see docs/decisions.md, « Chat
    /// ⌘K »): the first conversation that was not there at launch, active since then, in the
    /// launch's workspace (or its scratch folder) or titled after its request, is the launched
    /// one. One that another tab's request became is not.
    private func adoptLaunchedSession(from list: [ConversationView], now: Int64) {
        // A request waiting for its copy has no session yet: the launch tells it when it goes.
        guard let launched, launched.copy == nil else { return }
        if now - launched.at > LaunchedRequest.expiry {
            self.launched = nil
            if selection == .launched { select(.new) }
            return
        }
        let prefix = String(launched.text.prefix(24)).lowercased()
        let found = list.first { conversation in
            !launched.knownSessions.contains(conversation.sessionId)
                && !store.adoptedSessions.contains(conversation.sessionId)
                // Mirador launches Claude Code: another tool's session is not the launched one.
                && conversation.agentLabel == nil
                && conversation.lastActivityAt >= launched.at - 5_000
                && ((launched.workspaceId != nil && conversation.workspaceId == launched.workspaceId
                        && !store.launchedCopies.contains(conversation.folder))
                    || (launched.folder != nil && conversation.folder == launched.folder)
                    || conversation.title.lowercased().hasPrefix(prefix))
        }
        guard let found else { return }
        store.adoptedSessions.insert(found.sessionId)
        self.launched = nil
        if selection == .launched {
            select(.session(found.sessionId))
        }
    }
}

// What the views read and write through their own state, kept once in `store`.
extension ChatState {
    var conversations: [ConversationView] { store.conversations }
    var hasLoadedConversations: Bool { store.hasLoadedConversations }
    var usage: UsageView? { store.usage }
    var usageMissing: String? { store.usageMissing }
    var models: [String: String] { store.models }
    var links: [String: ConversationLinksView] { store.links }
    var changes: [String: ConversationChangesView] { store.changes }
    var composerInfo: [ChatTarget: ChatComposerInfo] { store.composerInfo }
    var hosted: [String: HostedSessionView] { store.hosted }
    var replySuggestions: [String: String] { store.replySuggestions }

    var isFocusView: Bool {
        get { store.isFocusView }
        set { store.isFocusView = newValue }
    }

    func uncached(_ sessionIds: [String]) -> [String] { store.uncached(sessionIds) }
}
