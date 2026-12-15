import Foundation
import MiradorCore
import Observation

/// What the ⌘K chat reads and calls. Each conversation is a Claude Code session: the core reads
/// its transcript, Mirador shows it, and the user's messages go into Cursor (never to a model
/// directly: Mirador does not make Claude work). `AppModel` provides it for real; the previews
/// use sample data.
@MainActor
protocol ChatModel: DictationServices {
    /// Most recent first; nil when the core could not read them (the last list stays).
    /// Reads the store and the transcripts off the main thread.
    func conversations() async -> [ConversationView]?
    /// The last `limit` messages, oldest first; nil when the transcript could not be read.
    /// Reads files off the main thread.
    func conversationMessages(_ sessionId: String, limit: UInt32) async -> [ChatMessageView]?
    /// Claude's usage windows (5 heures, semaine); nil when unknown.
    func usage() async -> UsageView?
    /// While `usage()` is nil: why, in the core's words. Reads `~/.claude/settings.json`.
    func usageMissingLabel() async -> String?
    /// « Opus 5.5 · effort très élevé », from the session's transcript; nil when it does not
    /// tell. Reads files off the main thread.
    func conversationModel(_ sessionId: String) async -> String?
    /// Réglages › Cursor › « Message de suivi depuis Mirador » is on.
    var followUpEnabled: Bool { get }
    /// The session whose message is on its way into Cursor, if any (one at a time).
    var followUpSendingSession: String? { get }
    /// Pastes the message into the session's conversation in Cursor, then sends it there.
    /// Only after the user's ↩ or click.
    func sendFollowUp(_ text: String, toSession sessionId: String) async -> FollowUpSender.Outcome
    /// The conversation was read in Mirador: a session « À relire » goes « Au repos ».
    func markSessionRead(_ sessionId: String)
    /// The conversation shown in the chat while the window is in front (nil otherwise): its
    /// requests are answered in the chat, not in the notch.
    func setFocusedConversation(_ sessionId: String?)

    // « Images et liens » and the composer's tools (chat_tools in the core).

    /// Every link and file of the conversation, in the order sent; nil when the transcript
    /// could not be read. Reads it off the main thread (only what was appended, after the first
    /// time).
    func conversationLinks(_ sessionId: String) async -> ConversationLinksView?
    /// « Modifications »: the files Claude changed in the conversation, the latest first; nil
    /// when the transcript could not be read. Off the main thread, as the links.
    func conversationChanges(_ sessionId: String) async -> ConversationChangesView?
    /// « Rechercher dans la conversation »: the messages holding the words, over the whole
    /// transcript, oldest first. Off the main thread.
    func searchConversation(_ sessionId: String, query: String) async -> [ConversationHit]
    /// The models, the efforts, the session's current ones and what cannot be carried, for a
    /// target. Off the main thread.
    func composerInfo(_ target: ChatTarget) async -> ChatComposerInfo?
    /// The project's files matching `query` for `@` (.gitignore respected), best first.
    func chatFiles(_ target: ChatTarget, query: String) async -> [WorkspaceFileView]
    /// The `/` commands matching `query`: built in, the user's, the project's, skills.
    func chatCommands(_ target: ChatTarget, query: String) async -> [SlashCommandView]
    /// The message as it goes to Claude Code: the text, then the mentions and the joined files
    /// as `@path` (files outside the project copied into it first). The error in words.
    func composeMessage(
        _ target: ChatTarget, text: String, mentions: [String], attachments: [String]
    ) async -> Result<String, ChatComposeError>
    /// « Réponse proposée » (Réglages › Choix du projet): the short reply Jev and Claude Haiku
    /// offer when Claude's turn ended with « Fait / À valider / Suite » and the user has not
    /// written since; nil otherwise, or when the setting is off. Asked off the main thread
    /// (a few seconds the first time for each Claude message, then from the core's memory).
    func replySuggestion(_ sessionId: String) async -> String?

    // « Sessions sans éditeur (essai) »: Claude Code in a terminal Mirador owns (core `hosted`).
    // Every call below follows a click or ↩ of the user's.

    /// Réglages › Éditeurs › « Sessions sans éditeur (essai) » is on.
    var hostedSessionsEnabled: Bool { get }
    /// Where a session Mirador started in this run stands (running, its terminal's dialog, how
    /// it ended); nil for the others. Off the main thread.
    func hostedSession(_ sessionId: String) async -> HostedSessionView?
    /// « Lancer dans Mirador »: Claude Code in the project (or the scratch folder), the request
    /// as its first message. The new session's id, or why it could not start.
    func launchHosted(_ target: ChatTarget, text: String, suggested: Int64?) async -> Result<String, ChatComposeError>
    /// The user's message, written into the session's terminal (pasted, then Enter). Nil when
    /// it went, else why not.
    func sendToHosted(_ text: String, toSession sessionId: String) async -> String?
    /// « Interrompre »: Échap in the session's terminal. Nil, or why not.
    func interruptHosted(_ sessionId: String) async -> String?
    /// A button of the dialog Claude Code shows in its terminal (the dialog's number, the
    /// button's index). Nil, or why not.
    func answerHostedDialog(_ sessionId: String, dialogId: UInt64, action: Int) async -> String?
    /// « Arrêter »: the session ends (a few seconds at most). Nil, or why not.
    func stopHosted(_ sessionId: String) async -> String?
    /// « Reprendre dans Cursor »: the session stops here, then its conversation opens in the
    /// editor. Nil, or why not.
    func resumeHostedInEditor(_ sessionId: String) async -> String?
    /// « Continuer dans Mirador »: the editor's conversation goes on in a terminal Mirador owns
    /// (its idle tab in the editor is asked to leave first). Nil, or why not.
    func continueInMirador(_ sessionId: String) async -> String?
}

extension ChatModel {
    /// The previews' models offer none unless they say so.
    func replySuggestion(_ sessionId: String) async -> String? { nil }

    // Nor changes or search.
    func conversationChanges(_ sessionId: String) async -> ConversationChangesView? { nil }
    func searchConversation(_ sessionId: String, query: String) async -> [ConversationHit] { [] }

    // The previews' models run no session.
    var hostedSessionsEnabled: Bool { false }
    func hostedSession(_ sessionId: String) async -> HostedSessionView? { nil }
    func launchHosted(_ target: ChatTarget, text: String, suggested: Int64?) async -> Result<String, ChatComposeError> {
        .failure(ChatComposeError(message: tr("Sessions sans éditeur indisponibles.")))
    }
    func sendToHosted(_ text: String, toSession sessionId: String) async -> String? { nil }
    func interruptHosted(_ sessionId: String) async -> String? { nil }
    func answerHostedDialog(_ sessionId: String, dialogId: UInt64, action: Int) async -> String? { nil }
    func stopHosted(_ sessionId: String) async -> String? { nil }
    func resumeHostedInEditor(_ sessionId: String) async -> String? { nil }
    func continueInMirador(_ sessionId: String) async -> String? { nil }
}

/// Why a message could not be put together (a joined file vanished, is too large…).
struct ChatComposeError: Error, Equatable {
    let message: String
}

// MARK: - The real model

extension AppModel: ChatModel {
    // The core reads the store and the transcripts: off the main thread.

    func conversations() async -> [ConversationView]? {
        guard let core else { return nil }
        return await Task.detached { try? core.conversations() }.value
    }

    func conversationMessages(_ sessionId: String, limit: UInt32) async -> [ChatMessageView]? {
        guard let core else { return nil }
        return await Task.detached { try? core.conversationMessages(sessionId: sessionId, limit: limit) }.value
    }

    func usage() async -> UsageView? {
        guard let core else { return nil }
        return await Task.detached { core.usage() }.value
    }

    func usageMissingLabel() async -> String? {
        guard let core else { return nil }
        let path = hookPath
        return await Task.detached { core.usageMissingLabel(hookPath: path) }.value
    }

    func conversationModel(_ sessionId: String) async -> String? {
        guard let core else { return nil }
        return await Task.detached { core.conversationModel(sessionId: sessionId) }.value
    }

    var followUpEnabled: Bool {
        settings?.followUpMessages ?? false
    }

    var followUpSendingSession: String? {
        FollowUpSender.shared.sendingSession
    }

    func sendFollowUp(_ text: String, toSession sessionId: String) async -> FollowUpSender.Outcome {
        await FollowUpSender.shared.send(text, toSession: sessionId)
    }

    func conversationLinks(_ sessionId: String) async -> ConversationLinksView? {
        guard let core else { return nil }
        return await Task.detached { try? core.conversationLinks(sessionId: sessionId, filter: .all) }.value
    }

    func conversationChanges(_ sessionId: String) async -> ConversationChangesView? {
        guard let core else { return nil }
        return await Task.detached { try? core.conversationChanges(sessionId: sessionId) }.value
    }

    func searchConversation(_ sessionId: String, query: String) async -> [ConversationHit] {
        guard let core else { return [] }
        return await Task.detached { (try? core.searchConversation(sessionId: sessionId, query: query)) ?? [] }.value
    }

    func composerInfo(_ target: ChatTarget) async -> ChatComposerInfo? {
        guard let core else { return nil }
        return await Task.detached { core.chatComposerInfo(target: target) }.value
    }

    func chatFiles(_ target: ChatTarget, query: String) async -> [WorkspaceFileView] {
        guard let core else { return [] }
        return await Task.detached { core.chatFiles(target: target, query: query, limit: 40) }.value
    }

    func chatCommands(_ target: ChatTarget, query: String) async -> [SlashCommandView] {
        guard let core else { return [] }
        return await Task.detached { core.chatCommands(target: target, query: query) }.value
    }

    func replySuggestion(_ sessionId: String) async -> String? {
        guard let core else { return nil }
        return await Task.detached { core.replySuggestion(sessionId: sessionId) }.value
    }

    // « Dictée »: the cloud engines and the review wait on the network, off the main thread.

    func dictationSetup() async -> DictationSetup? {
        guard let core, let engine = settings?.dictationEngine else { return nil }
        return await Task.detached {
            DictationSetup(engine: engine, setting: core.dictationSetting(), sampleRate: core.dictationSampleRate())
        }.value
    }

    func transcribeDictation(_ audio: Data, language: String) async -> Result<String, ChatComposeError> {
        guard let core else { return .failure(ChatComposeError(message: tr("Le cœur de Mirador n’a pas démarré."))) }
        return await Task.detached { () -> Result<String, ChatComposeError> in
            do {
                return .success(try core.transcribeDictation(audio: audio, language: language))
            } catch {
                return .failure(ChatComposeError(message: coreErrorMessage(error)))
            }
        }.value
    }

    func reviewDictation(_ text: String) async -> DictationReviewView {
        guard let core else { return DictationReviewView(text: text, reviewed: false) }
        return await Task.detached { core.reviewDictation(text: text) }.value
    }

    func composeMessage(
        _ target: ChatTarget, text: String, mentions: [String], attachments: [String]
    ) async -> Result<String, ChatComposeError> {
        guard let core else { return .failure(ChatComposeError(message: tr("Le cœur de Mirador n’a pas démarré."))) }
        return await Task.detached { () -> Result<String, ChatComposeError> in
            do {
                return .success(
                    try core.composeChatMessage(target: target, text: text, mentions: mentions, attachments: attachments))
            } catch {
                return .failure(ChatComposeError(message: coreErrorMessage(error)))
            }
        }.value
    }

    // MARK: Sessions sans éditeur

    var hostedSessionsEnabled: Bool {
        settings?.hostedSessions ?? false
    }

    func hostedSession(_ sessionId: String) async -> HostedSessionView? {
        guard let core else { return nil }
        return await Task.detached { core.hostedSession(sessionId: sessionId) }.value
    }

    func launchHosted(_ target: ChatTarget, text: String, suggested: Int64?) async -> Result<String, ChatComposeError> {
        guard let core else { return .failure(ChatComposeError(message: tr("Le cœur de Mirador n’a pas démarré."))) }
        let result = await Task.detached { () -> Result<String, ChatComposeError> in
            do {
                return .success(try core.launchHosted(target: target, text: text, suggestedId: suggested))
            } catch {
                return .failure(ChatComposeError(message: coreErrorMessage(error)))
            }
        }.value
        refresh()
        return result
    }

    func sendToHosted(_ text: String, toSession sessionId: String) async -> String? {
        await hostedCall { try $0.sendToHosted(sessionId: sessionId, text: text) }
    }

    func interruptHosted(_ sessionId: String) async -> String? {
        await hostedCall { try $0.interruptHosted(sessionId: sessionId) }
    }

    func answerHostedDialog(_ sessionId: String, dialogId: UInt64, action: Int) async -> String? {
        await hostedCall {
            try $0.answerHostedDialog(sessionId: sessionId, dialogId: dialogId, action: UInt32(clamping: action))
        }
    }

    func stopHosted(_ sessionId: String) async -> String? {
        await hostedCall { try $0.stopHosted(sessionId: sessionId) }
    }

    func resumeHostedInEditor(_ sessionId: String) async -> String? {
        raiseEditorWindow(ofSession: sessionId)
        return await hostedCall { try $0.resumeHostedInEditor(sessionId: sessionId) }
    }

    func continueInMirador(_ sessionId: String) async -> String? {
        await hostedCall { try $0.continueInMirador(sessionId: sessionId) }
    }

    /// Mirador quits: every session it runs ends (core `stop_all_hosted`, a few seconds at most).
    func stopHostedSessions() async {
        guard let core else { return }
        await Task.detached { core.stopAllHosted() }.value
    }

    /// A call that writes into a terminal or waits for a process: off the main thread, then the
    /// state again. The error in words, nil when it went.
    private func hostedCall(_ call: @escaping @Sendable (MiradorCore) throws -> Void) async -> String? {
        guard let core else { return tr("Le cœur de Mirador n’a pas démarré.") }
        let failure: String? = await Task.detached {
            do {
                try call(core)
                return nil
            } catch {
                return coreErrorMessage(error)
            }
        }.value
        refresh()
        return failure
    }
}

// MARK: - State

/// What the chat shows on its right side.
enum ChatSelection: Hashable {
    /// « Nouvelle conversation » : the request opens Cursor in the chosen project.
    case new
    /// A request just launched from the chat, pre-filled in Cursor; its session has not
    /// appeared yet.
    case launched
    /// A conversation (its session id).
    case session(String)

    var sessionId: String? {
        if case .session(let id) = self { return id }
        return nil
    }
}

/// Where a new conversation starts, while « Sessions sans éditeur (essai) » is on.
enum ChatLaunchPlace: String, Equatable {
    /// The workspace's editor (Cursor), the request pre-filled: as without the trial.
    case editor
    /// A terminal Mirador owns: the chat is the session's window; it stops when Mirador quits.
    case mirador
}

/// A request launched from the chat, waiting for its session to appear.
struct LaunchedRequest: Equatable {
    var text: String
    /// nil for « Sans workspace ».
    var workspaceId: Int64?
    /// « Portail client », « Sans workspace ».
    var workspaceName: String
    /// The scratch folder (`~/…`) of « Sans workspace »: its new session is the launched one.
    var folder: String?
    /// The editor the request opened in (« Cursor », « Kiro »).
    var editorName: String = "Cursor"
    /// Milliseconds since 1970.
    var at: Int64
    /// The conversations known at launch: the request's session is a new one.
    var knownSessions: Set<String>

    /// After this long, the request is considered left unsent in Cursor.
    static let expiry: Int64 = 30 * 60_000
}

/// Scroll the thread to a message (a link's, a change's, a search's); `serial` tells two
/// requests for the same one apart.
struct ChatScrollRequest: Equatable {
    let messageId: String
    /// The message is a tool's whose card opens: a change picked in « Modifications ».
    var opensTool = false
    let serial: Int
}

/// The chat's state while the window lives (owned by `WindowState`): open or not, the
/// conversation shown, what was read last, the drafts.
@MainActor
@Observable
final class ChatState {
    var isOpen = false
    var selection: ChatSelection = .new

    // MARK: Its own window

    /// « Détacher »: the chat in a window of its own (ChatWindowController) rather than over the
    /// main one. A choice of the user's, kept across launches (UserDefaults: about this Mac's
    /// screens, not the core's settings).
    private(set) var isDetached: Bool = UserDefaults.standard.bool(forKey: ChatState.detachedKey) {
        didSet { UserDefaults.standard.set(isDetached, forKey: Self.detachedKey) }
    }
    static let detachedKey = "chat.detached"
    /// « Toujours au premier plan »: its window over the other apps'.
    var isPinnedOnTop: Bool = UserDefaults.standard.object(forKey: ChatState.pinnedKey) as? Bool ?? true {
        didSet {
            UserDefaults.standard.set(isPinnedOnTop, forKey: Self.pinnedKey)
            presenter?.applyChatWindowPin()
        }
    }
    static let pinnedKey = "chat.pinnedOnTop"
    /// Its window has the keyboard.
    var isWindowKey = false
    /// The conversations, in a menu under the title of a narrow window.
    var isListShown = false
    /// « Images et liens » in its window: over the thread when narrow, so closed at first.
    private(set) var isWindowLinksPanelOpen = false
    /// The app's windows; nil in the previews.
    @ObservationIgnored weak var presenter: (any ChatWindowPresenter)?

    /// Over the main window, which lets go of the pointer meanwhile.
    var isOverWindow: Bool { isOpen && !isDetached }

    /// Out of the main window, as it stands: its conversation, its drafts, its keyboard.
    func detach() {
        guard !isDetached else { return }
        isDetached = true
        isListShown = false
        isWindowLinksPanelOpen = false
        presenter?.showChatWindow()
        focusRequest += 1
    }

    /// « Réintégrer »: back over the main window.
    func reattach() {
        guard isDetached else { return }
        isDetached = false
        isWindowKey = false
        presenter?.hideChatWindow()
        presenter?.showMainWindow()
        focusRequest += 1
    }
    /// Most recent first, as the core gave them.
    private(set) var conversations: [ConversationView] = []
    /// The conversations were read at least once (empty list vs. not read yet).
    private(set) var hasLoadedConversations = false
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
    static let messagePage = 60

    /// The latest page of each conversation read lately, most recent last: switching back to
    /// one shows it at once, while it is read again.
    @ObservationIgnored private var messageCache: [String: [ChatMessageView]] = [:]
    @ObservationIgnored private var cacheOrder: [String] = []
    static let cachedConversations = 16

    /// Of these conversations (most recent first), those not read yet: read ahead between two
    /// rounds, so opening one does not wait.
    func uncached(_ sessionIds: [String]) -> [String] {
        sessionIds.filter { messageCache[$0] == nil }
    }

    /// A conversation read ahead: kept for when it is opened, its Markdown made off the main
    /// thread meanwhile.
    func cache(messages list: [ChatMessageView], for sessionId: String) {
        let page = Array(list.suffix(Self.messagePage))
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

    func keep(_ details: Details, for sessionId: String) {
        guard messageCache[sessionId] != nil else { return }
        aheadDetails[sessionId] = details
    }

    /// Forgets what the core wrote in the interface's language, after it changed: the
    /// conversations read ahead (the tools' lines), their details and the plan's usage are
    /// read again.
    func forgetReadings() {
        messageCache = [:]
        cacheOrder = []
        aheadDetails = [:]
        usageReadAt = 0
    }

    /// The next page of older messages, read at the next round.
    func loadOlder() {
        guard canLoadOlder else { return }
        messageLimit += Self.messagePage
    }
    var usage: UsageView?
    /// Why `usage` is nil, in the core's words.
    var usageMissing: String?
    /// « Opus 5.5 · effort très élevé », by session.
    var models: [String: String] = [:]
    /// When `usage` was last asked for (ms), to ask less often than the messages.
    @ObservationIgnored var usageReadAt: Int64 = 0
    var launched: LaunchedRequest?
    /// Follow-up drafts, by session.
    var drafts: [String: String] = [:]
    /// « Réponse proposée », by session: shown in place of an empty draft, Tab writes it.
    var replySuggestions: [String: String] = [:]
    /// The last follow-up result, by session.
    var outcomes: [String: FollowUpSender.Outcome] = [:]

    // MARK: Sessions sans éditeur

    /// Where each session Mirador started stands, as last read (core `hosted_session`).
    var hosted: [String: HostedSessionView] = [:]
    /// The sessions whose message is on its way into their terminal.
    var hostedSending: Set<String> = []
    /// The sessions with an action under way (« Interrompre », « Arrêter », « Reprendre… », a
    /// dialog's button): their buttons wait.
    var hostedBusy: Set<String> = []
    /// Where « Lancer » starts a new conversation while the trial is on. A choice of the user's,
    /// kept across launches (a display preference: UserDefaults, not the core's settings).
    var launchPlace: ChatLaunchPlace =
        ChatLaunchPlace(rawValue: UserDefaults.standard.string(forKey: ChatState.launchPlaceKey) ?? "") ?? .editor
    {
        didSet { UserDefaults.standard.set(launchPlace.rawValue, forKey: Self.launchPlaceKey) }
    }
    static let launchPlaceKey = "chat.launchPlace"
    /// Bumped to move the keyboard focus to the composer.
    private(set) var focusRequest = 0
    /// A read is under way (reads are not stacked).
    @ObservationIgnored var isReading = false

    /// The selected conversation, from the last list; kept when it leaves the list.
    private(set) var selectedConversation: ConversationView?

    /// « Dictée » in the composer: one at a time; it stops when the chat closes or another
    /// conversation shows, its text going to the draft it was for.
    let dictation = DictationController()

    // MARK: Links and files

    /// « Images et liens », by session, as last read.
    var links: [String: ConversationLinksView] = [:]
    /// The panel at the right of the thread is open. A choice of the user's, kept across
    /// launches (a display preference: UserDefaults, not the core's settings).
    var isLinksPanelOpen: Bool = UserDefaults.standard.object(forKey: ChatState.linksPanelKey) as? Bool ?? true {
        didSet { UserDefaults.standard.set(isLinksPanelOpen, forKey: Self.linksPanelKey) }
    }
    static let linksPanelKey = "chat.linksPanelOpen"
    var linkFilter: ChatLinkFilter = .all
    /// The message the thread scrolls to (a link's), once it is read.
    private(set) var scrollRequest: ChatScrollRequest?

    // MARK: Reading the thread

    /// « Modifications », by session, as last read.
    var changes: [String: ConversationChangesView] = [:]
    /// « Modifications » is open, in the place of « Images et liens »; closed with the
    /// conversation.
    private(set) var isChangesPanelOpen = false
    /// « Rechercher dans la conversation », while its bar is open.
    var find: ChatFind?
    /// « Vue concentrée »: the messages alone, the tools of a turn folded into one line. A
    /// choice of the user's, kept across launches (UserDefaults, as the links' panel).
    var isFocusView: Bool = UserDefaults.standard.bool(forKey: ChatState.focusViewKey) {
        didSet { UserDefaults.standard.set(isFocusView, forKey: Self.focusViewKey) }
    }
    static let focusViewKey = "chat.focusView"
    /// The user's message above or below, asked with ⌥⌘↑ or ⌥⌘↓.
    private(set) var promptStep: ChatPromptStep?

    func goToPrompt(_ delta: Int) {
        promptStep = ChatPromptStep(delta: delta, serial: (promptStep?.serial ?? 0) + 1)
    }

    func toggleChangesPanel() {
        isChangesPanelOpen.toggle()
    }

    /// ⌘F: opens the bar; already open, its field takes the keyboard again.
    func openFind() {
        guard selection.sessionId != nil else { return }
        if find == nil { find = ChatFind() } else { find?.focusRequest += 1 }
    }

    func closeFind() {
        find = nil
        focusRequest += 1
    }

    // MARK: Composer tools

    /// What the composer offers, by target (models, efforts, what cannot be carried).
    var composerInfo: [ChatTarget: ChatComposerInfo] = [:]
    /// Mentions and joined files of each draft (`ChatState.newDraftKey` for a new conversation).
    var attachments: [String: [ChatAttachment]] = [:]
    /// The list open above the composer, if any.
    var popup: ChatPopup?
    /// Why a draft's message could not be put together, by draft.
    var composeErrors: [String: String] = [:]
    static let newDraftKey = "new"

    /// The draft the composer shows: the session's, or the new conversation's.
    var draftKey: String { selection.sessionId ?? Self.newDraftKey }

    /// Opens the chat on a session's conversation (the overview's rows, the notch).
    func openConversation(_ sessionId: String) {
        open(.session(sessionId))
    }

    func open(_ selection: ChatSelection? = nil) {
        if let selection { select(selection) }
        isOpen = true
        if isDetached { presenter?.showChatWindow() }
        focusRequest += 1
    }

    /// Behind « Modifications », it comes back in front rather than closing.
    func toggleLinksPanel() {
        let opens = isChangesPanelOpen || !showsLinksPanel
        isChangesPanelOpen = false
        if isDetached { isWindowLinksPanelOpen = opens } else { isLinksPanelOpen = opens }
    }

    var showsLinksPanel: Bool { isDetached ? isWindowLinksPanelOpen : isLinksPanelOpen }

    /// A link or a change was picked in a panel that covers the thread: it goes.
    func closeSidePanels() {
        isChangesPanelOpen = false
        if isDetached { isWindowLinksPanelOpen = false } else { isLinksPanelOpen = false }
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

    func attach(_ items: [ChatAttachment], to key: String) {
        var list = attachments[key] ?? []
        for item in items where !list.contains(where: { $0.path == item.path }) {
            list.append(item)
        }
        attachments[key] = list
    }

    func removeAttachment(_ id: UUID, from key: String) {
        attachments[key]?.removeAll { $0.id == id }
    }

    func close() {
        dictation.detach()
        find = nil
        isListShown = false
        isOpen = false
        if isDetached { presenter?.hideChatWindow() }
    }

    func select(_ selection: ChatSelection) {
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
        selectedConversation = selection.sessionId.flatMap { id in conversations.first { $0.sessionId == id } }
        // Read before: shown at once, the next read brings what changed since.
        if let id = selection.sessionId, id != messagesSession, let cached = messageCache[id] {
            messages = cached
            messagesSession = id
            if let details = aheadDetails[id] { apply(details, for: id) }
        } else if selection.sessionId != nil, previous.sessionId == nil, messagesSession != selection.sessionId {
            // From a new conversation: « Lecture… » rather than a conversation shown long ago.
            messages = []
            messagesSession = nil
        }
        if selection == .new {
            // « Nouvelle conversation » again: the launched request is left to Cursor.
            launched = nil
        }
        focusRequest += 1
    }

    func focusComposer() {
        focusRequest += 1
    }

    /// What was read ahead, where nothing newer was read since.
    private func apply(_ details: Details, for id: String) {
        if models[id] == nil, let model = details.model { models[id] = model }
        if links[id] == nil, let found = details.links { links[id] = found }
        if changes[id] == nil, let found = details.changes { changes[id] = found }
        let target = ChatTarget.session(sessionId: id)
        if composerInfo[target] == nil, let info = details.composerInfo { composerInfo[target] = info }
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

    /// Only what changed is set: an equal list read every 2 s redraws nothing.
    func receive(conversations list: [ConversationView], now: Int64) {
        if conversations != list { conversations = list }
        if !hasLoadedConversations { hasLoadedConversations = true }
        if let id = selection.sessionId, let current = list.first(where: { $0.sessionId == id }),
           selectedConversation != current
        {
            selectedConversation = current
        }
        adoptLaunchedSession(from: list, now: now)
    }

    func receive(messages list: [ChatMessageView], for sessionId: String, limit: Int) {
        cache(messages: list, for: sessionId)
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
    /// one.
    private func adoptLaunchedSession(from list: [ConversationView], now: Int64) {
        guard let launched else { return }
        if now - launched.at > LaunchedRequest.expiry {
            self.launched = nil
            if selection == .launched { select(.new) }
            return
        }
        let prefix = String(launched.text.prefix(24)).lowercased()
        let found = list.first { conversation in
            !launched.knownSessions.contains(conversation.sessionId)
                && conversation.lastActivityAt >= launched.at - 5_000
                && ((launched.workspaceId != nil && conversation.workspaceId == launched.workspaceId)
                    || (launched.folder != nil && conversation.folder == launched.folder)
                    || conversation.title.lowercased().hasPrefix(prefix))
        }
        guard let found else { return }
        self.launched = nil
        if selection == .launched {
            select(.session(found.sessionId))
        }
    }
}
