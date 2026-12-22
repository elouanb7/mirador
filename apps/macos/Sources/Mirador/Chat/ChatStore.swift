import Foundation
import MiradorCore
import Observation

/// What the chat over the main window and every tab of the detached windows share: what the
/// core read (a conversation opened in one is there at once in the others) and what the user
/// prepared for each conversation (its draft, its files, its model), whichever shows it.
@MainActor
@Observable
final class ChatStore {
    // MARK: Read from the core

    /// Most recent first, as the core gave them.
    private(set) var conversations: [ConversationView] = []
    /// The conversations were read at least once (empty list vs. not read yet).
    private(set) var hasLoadedConversations = false
    var usage: UsageView?
    /// Why `usage` is nil, in the core's words.
    var usageMissing: String?
    /// When `usage` was last asked for (ms), to ask less often than the messages.
    @ObservationIgnored var usageReadAt: Int64 = 0
    /// « Opus 5.5 · effort très élevé », by session.
    var models: [String: String] = [:]
    /// « Images et liens », by session, as last read.
    var links: [String: ConversationLinksView] = [:]
    /// « Modifications », by session, as last read.
    var changes: [String: ConversationChangesView] = [:]
    /// What the composer offers, by target (models, efforts, what cannot be carried).
    var composerInfo: [ChatTarget: ChatComposerInfo] = [:]
    /// Where each session Mirador started stands, as last read (core `hosted_session`).
    var hosted: [String: HostedSessionView] = [:]
    /// « API · DeepSeek » for those paid with a key, running or not.
    var accountLabels: [String: String] = [:]
    /// « Réponse proposée », by session: shown in place of an empty draft, Tab writes it.
    var replySuggestions: [String: String] = [:]
    /// The tokens of each conversation shown, as last read.
    var tokens: [String: SessionTokensView] = [:]
    /// « Signets », the latest set first.
    private(set) var bookmarks: [BookmarkView] = []
    /// When `bookmarks` were last asked for (ms).
    @ObservationIgnored var bookmarksReadAt: Int64 = 0

    /// An equal list read again redraws nothing.
    func receive(conversations list: [ConversationView]) {
        if conversations != list { conversations = list }
        if !hasLoadedConversations { hasLoadedConversations = true }
    }

    func receive(bookmarks list: [BookmarkView]) {
        if bookmarks != list { bookmarks = list }
    }

    func conversation(_ sessionId: String) -> ConversationView? {
        conversations.first { $0.sessionId == sessionId }
    }

    /// Those of a conversation's answers, by their transcript's line.
    func bookmarks(of sessionId: String) -> [String: BookmarkView] {
        Dictionary(bookmarks.filter { $0.sessionId == sessionId }.map { ($0.uuid, $0) }) { first, _ in first }
    }

    // MARK: Read ahead

    /// The latest page of each conversation read lately, most recent last: switching back to
    /// one shows it at once, while it is read again.
    @ObservationIgnored private var messageCache: [String: [ChatMessageView]] = [:]
    @ObservationIgnored private var cacheOrder: [String] = []
    static let cachedConversations = 16

    /// The model, the links and the composer's tools of a conversation read ahead: shown with
    /// its messages when it is opened, in the same frame (not one after the other as each is
    /// read). Not observed: reading ahead redraws nothing.
    struct Details {
        var model: String?
        var links: ConversationLinksView?
        var changes: ConversationChangesView?
        var composerInfo: ChatComposerInfo?
    }

    @ObservationIgnored private var aheadDetails: [String: Details] = [:]

    func cachedMessages(_ sessionId: String) -> [ChatMessageView]? { messageCache[sessionId] }

    /// Of these conversations (most recent first), those not read yet: read ahead between two
    /// rounds, so opening one does not wait.
    func uncached(_ sessionIds: [String]) -> [String] {
        sessionIds.filter { messageCache[$0] == nil }
    }

    /// A conversation's messages: kept for when it is opened, its Markdown made off the main
    /// thread meanwhile.
    func cache(messages list: [ChatMessageView], for sessionId: String) {
        let page = Array(list.suffix(ChatState.messagePage))
        if messageCache[sessionId] != page {
            messageCache[sessionId] = page
            ChatMarkdown.prepare(page)
        }
        cacheOrder.removeAll { $0 == sessionId }
        cacheOrder.append(sessionId)
        while cacheOrder.count > Self.cachedConversations {
            let dropped = cacheOrder.removeFirst()
            messageCache[dropped] = nil
            aheadDetails[dropped] = nil
        }
    }

    func keep(_ details: Details, for sessionId: String) {
        guard messageCache[sessionId] != nil else { return }
        aheadDetails[sessionId] = details
    }

    /// What was read ahead, where nothing newer was read since.
    func applyDetails(of id: String) {
        guard let details = aheadDetails[id] else { return }
        if models[id] == nil, let model = details.model { models[id] = model }
        if links[id] == nil, let found = details.links { links[id] = found }
        if changes[id] == nil, let found = details.changes { changes[id] = found }
        let target = ChatTarget.session(sessionId: id)
        if composerInfo[target] == nil, let info = details.composerInfo { composerInfo[target] = info }
    }

    /// Forgets what the core wrote in the interface's language, after it changed: the
    /// conversations read ahead (the tools' lines), their details and the plan's usage are
    /// read again.
    /// A text pasted in a draft; a few words are the user's own, wherever they were copied.
    func notePasted(_ text: String, in key: String) {
        guard text.contains(where: \.isNewline) || text.count > 200 else { return }
        pasted[key] = Array(((pasted[key] ?? []) + [text]).suffix(20))
    }

    /// The message went: its draft is empty again.
    func clearDraft(_ key: String) {
        drafts[key] = ""
        attachments[key] = nil
        pasted[key] = nil
        replySuggestions[key] = nil
    }

    func forgetReadings() {
        messageCache = [:]
        cacheOrder = []
        aheadDetails = [:]
        usageReadAt = 0
        bookmarksReadAt = 0
    }

    // MARK: Prepared by the user, by draft (a session, or `ChatState.newDraftKey`)

    /// Follow-up drafts, by session.
    var drafts: [String: String] = [:]
    /// Mentions and joined files of each draft.
    var attachments: [String: [ChatAttachment]] = [:]
    /// The texts pasted in each draft, as they were then: Claude is told a long one comes from
    /// elsewhere, not from the user. Nothing on screen reads them.
    @ObservationIgnored private(set) var pasted: [String: [String]] = [:]
    /// The Linear issue each new conversation is about: linked to its session once launched, and
    /// its copy takes the branch Linear suggests.
    var issues: [String: LinearIssueTask] = [:]
    /// Why a draft's message could not be put together, by draft.
    var composeErrors: [String: String] = [:]
    /// The model, the effort and Ultracode picked, until the message that takes them along.
    var choices: [String: ChatSessionChoice] = [:]
    /// Where each new conversation works; none: in the project.
    var folderChoices: [String: ChatFolderChoice] = [:]
    /// The permission mode picked in « Lancer »'s menu, by draft; none: Claude Code's own
    /// setting. Gone once launched: « Accès complet » never carries over to the next task.
    var launchModes: [String: PermissionModeKind] = [:]

    // MARK: Under way

    /// The last follow-up result, by session.
    var outcomes: [String: FollowUpSender.Outcome] = [:]
    /// The sessions whose message is on its way into their terminal.
    var hostedSending: Set<String> = []
    /// The sessions with an action under way (« Interrompre », « Arrêter », « Reprendre… », a
    /// dialog's button): their buttons wait.
    var hostedBusy: Set<String> = []
    /// A model or an effort picked for a session running here, on its way into its terminal.
    @ObservationIgnored var liveChoices: [String: Task<String?, Never>] = [:]
    /// The sessions a launched request became: each is one request's, whichever tab waits.
    @ObservationIgnored var adoptedSessions: Set<String> = []
    /// The copies requests were launched in (`~/…`): a session there is no other request's.
    @ObservationIgnored var launchedCopies: Set<String> = []

    /// The composers' focus requests, numbered across the tabs: the field they share in a
    /// window sees each as a new one.
    @ObservationIgnored private var focusSerial = 0

    func nextFocusRequest() -> Int {
        focusSerial += 1
        return focusSerial
    }

    // MARK: The user's choices, kept across launches
    // (Display preferences: UserDefaults, not the core's settings.)

    /// Where « Lancer » starts the new conversation being written: Mirador, unless its menu
    /// picked the editor for this one. Back to Mirador once it is launched (not kept).
    var launchPlace: ChatLaunchPlace = .mirador
    /// The editor picked in that menu (`EditorView.id`); nil: the project's, or the one of
    /// Réglages. Back to nil once launched.
    var launchEditorId: String?
    /// « Images et liens » at the right of the thread, over the main window.
    var isLinksPanelOpen: Bool = UserDefaults.standard.object(forKey: ChatStore.linksPanelKey) as? Bool ?? true {
        didSet { UserDefaults.standard.set(isLinksPanelOpen, forKey: Self.linksPanelKey) }
    }
    static let linksPanelKey = "chat.linksPanelOpen"

    /// « Vue concentrée »: the messages alone, the tools of a turn folded into one line.
    var isFocusView: Bool = UserDefaults.standard.bool(forKey: ChatStore.focusViewKey) {
        didSet { UserDefaults.standard.set(isFocusView, forKey: Self.focusViewKey) }
    }
    static let focusViewKey = "chat.focusView"
}

extension ChatSessionChoice {
    static let unchanged = ChatSessionChoice(model: nil, effort: nil, ultracode: nil)

    /// Nothing picked: the session keeps what it has.
    var isEmpty: Bool { model == nil && account == nil && effort == nil && ultracode == nil && permissionMode == nil }
}
