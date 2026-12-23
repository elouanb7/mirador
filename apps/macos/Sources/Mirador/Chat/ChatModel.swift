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
    /// One conversation, whatever its age (a tab kept open, a bookmark's); nil when unknown.
    func conversation(_ sessionId: String) async -> ConversationView?
    /// « Rechercher une conversation »: by their titles, projects and messages, older than the
    /// list's 7 days too. Reads the transcripts off the main thread.
    func searchConversations(_ query: String) async -> [ConversationMatch]
    /// « Signets »: Claude's answers bookmarked here or in Claude Code; nil when they could not
    /// be read.
    func bookmarks() async -> [BookmarkView]?
    /// « Mettre un signet » or « Retirer le signet » on an answer. Nil, or why not.
    func setBookmark(_ sessionId: String, messageId: String, _ bookmarked: Bool) async -> String?
    /// A whole conversation's. Returns the error's sentence.
    func setConversationBookmark(_ sessionId: String, _ bookmarked: Bool) async -> String?
    /// The tokens of a conversation, whatever its age; nil when it has none.
    func conversationTokens(_ sessionId: String) async -> SessionTokensView?
    /// Where the thread shows a bookmarked answer; nil when its conversation lost it.
    func bookmarkPlace(_ sessionId: String, uuid: String) async -> ConversationHit?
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
    /// Only after the user's ↩ or click. `settings`: the commands that set the model and the
    /// effort picked, sent before it, each as a message of its own.
    func sendFollowUp(
        _ text: String, settings: [String], toSession sessionId: String
    ) async -> FollowUpSender.Outcome
    /// The conversation was read in Mirador: a session « À relire » goes « Au repos ».
    func markSessionRead(_ sessionId: String)
    /// The conversation shown in the chat while its window is in front (nil otherwise): its
    /// requests are answered in the chat, not in the notch.
    /// `place`: the one of the chat's views that shows it (the main window, a detached one).
    func setFocusedConversation(_ sessionId: String?, in place: UUID)

    // « Images et liens » and the composer's tools (chat_tools in the core).

    /// Every link and file of the conversation, in the order sent; nil when the transcript
    /// could not be read. Reads it off the main thread (only what was appended, after the first
    /// time).
    func conversationLinks(_ sessionId: String) async -> ConversationLinksView?
    /// « Modifications »: the files Claude changed in the conversation, the latest first; nil
    /// when the transcript could not be read. Off the main thread, as the links.
    func conversationChanges(_ sessionId: String) async -> ConversationChangesView?
    /// « Agents et tâches »: the agents the session started and its background tasks, those at
    /// work first; or why they could not be read. Off the main thread.
    func sessionTasks(_ sessionId: String) async -> Result<SessionTasksView, ChatComposeError>
    /// One of them and what it did: an agent's last `limit` messages, or the end of what a command
    /// printed. Off the main thread.
    func sessionTaskContent(
        _ sessionId: String, taskId: String, limit: UInt32
    ) async -> Result<SessionTaskContentView, ChatComposeError>
    /// What the live sessions have at work, by session, as the core last told; those with nothing
    /// at work are not in it.
    var tasksAtWork: [String: TasksAtWorkView] { get }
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

    // « Sessions sans éditeur »: Claude Code in a terminal Mirador owns (core `hosted`).
    // Every call below follows a click or ↩ of the user's.

    /// Where a session Mirador started in this run stands (running, its terminal's dialog, how
    /// it ended); nil for the others. Off the main thread.
    func hostedSession(_ sessionId: String) async -> HostedSessionView?
    /// « API · DeepSeek » for a session paid with a key, running or not; nil: the subscription.
    func sessionAccountLabel(_ sessionId: String) async -> String?
    /// « Lancer dans Mirador »: Claude Code in the project (or the scratch folder), the request
    /// as its first message, with the model and the effort picked. The new session's id, or why
    /// it could not start.
    func launchHosted(
        _ target: ChatTarget, text: String, suggested: Int64?, choice: ChatSessionChoice
    ) async -> Result<String, ChatComposeError>
    /// The user's message, written into the session's terminal (typed, then Enter). `pasted`: the
    /// texts they pasted in it. Nil when it went, else why not.
    func sendToHosted(_ text: String, pasted: [String], toSession sessionId: String) async -> String?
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
    /// Another permission mode for a session running in Mirador, even while Claude works; for
    /// « Accès complet », between two turns, Claude Code stops and takes the same conversation up
    /// again. Nil, or why not.
    func changeHostedMode(_ sessionId: String, to mode: PermissionModeKind) async -> String?
    /// Another model, effort or Ultracode for it, even while Claude works. Nil, or why not.
    func changeHostedChoice(_ sessionId: String, to choice: ChatSessionChoice) async -> String?
    /// What « Accès complet » would mean for the session, where it works.
    func hostedFullAccessNotice(_ sessionId: String) async -> String
}

extension ChatModel {
    /// The previews' models offer none unless they say so.
    func replySuggestion(_ sessionId: String) async -> String? { nil }

    // Nor changes or search.
    func conversationChanges(_ sessionId: String) async -> ConversationChangesView? { nil }
    func searchConversation(_ sessionId: String, query: String) async -> [ConversationHit] { [] }
    // Nor agents or background tasks.
    func sessionTasks(_ sessionId: String) async -> Result<SessionTasksView, ChatComposeError> {
        let none = TasksAtWorkView(agents: 0, commands: 0, monitors: 0, others: 0, total: 0, label: "")
        return .success(SessionTasksView(items: [], atWork: none, olderLabel: nil))
    }
    func sessionTaskContent(
        _ sessionId: String, taskId: String, limit: UInt32
    ) async -> Result<SessionTaskContentView, ChatComposeError> {
        .failure(ChatComposeError(message: ""))
    }
    var tasksAtWork: [String: TasksAtWorkView] { [:] }
    func conversation(_ sessionId: String) async -> ConversationView? { nil }
    func searchConversations(_ query: String) async -> [ConversationMatch] { [] }
    func bookmarks() async -> [BookmarkView]? { nil }
    func setBookmark(_ sessionId: String, messageId: String, _ bookmarked: Bool) async -> String? { nil }
    func setConversationBookmark(_ sessionId: String, _ bookmarked: Bool) async -> String? { nil }
    func conversationTokens(_ sessionId: String) async -> SessionTokensView? { nil }
    func bookmarkPlace(_ sessionId: String, uuid: String) async -> ConversationHit? { nil }

    // The previews' models run no session.
    func hostedSession(_ sessionId: String) async -> HostedSessionView? { nil }
    func sessionAccountLabel(_ sessionId: String) async -> String? { nil }
    func launchHosted(
        _ target: ChatTarget, text: String, suggested: Int64?, choice: ChatSessionChoice
    ) async -> Result<String, ChatComposeError> {
        .failure(ChatComposeError(message: tr("Sessions sans éditeur indisponibles.")))
    }
    func sendToHosted(_ text: String, pasted: [String], toSession sessionId: String) async -> String? { nil }
    func interruptHosted(_ sessionId: String) async -> String? { nil }
    func answerHostedDialog(_ sessionId: String, dialogId: UInt64, action: Int) async -> String? { nil }
    func stopHosted(_ sessionId: String) async -> String? { nil }
    func resumeHostedInEditor(_ sessionId: String) async -> String? { nil }
    func continueInMirador(_ sessionId: String) async -> String? { nil }
    func changeHostedMode(_ sessionId: String, to mode: PermissionModeKind) async -> String? { nil }
    func changeHostedChoice(_ sessionId: String, to choice: ChatSessionChoice) async -> String? { nil }
    func hostedFullAccessNotice(_ sessionId: String) async -> String { fullAccessNotice(inCopy: false) }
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

    func conversation(_ sessionId: String) async -> ConversationView? {
        guard let core else { return nil }
        return await Task.detached { (try? core.conversation(sessionId: sessionId)) ?? nil }.value
    }

    func searchConversations(_ query: String) async -> [ConversationMatch] {
        guard let core else { return [] }
        return await Task.detached { (try? core.searchConversations(query: query)) ?? [] }.value
    }

    func bookmarks() async -> [BookmarkView]? {
        guard let core else { return nil }
        return await Task.detached { try? core.bookmarks() }.value
    }

    func setBookmark(_ sessionId: String, messageId: String, _ bookmarked: Bool) async -> String? {
        guard let core else { return tr("Le cœur de Mirador n’a pas démarré.") }
        let failure: String? = await Task.detached {
            do {
                try core.setBookmark(sessionId: sessionId, messageId: messageId, bookmarked: bookmarked)
                return nil
            } catch {
                return coreErrorMessage(error)
            }
        }.value
        refresh()
        return failure
    }

    func setConversationBookmark(_ sessionId: String, _ bookmarked: Bool) async -> String? {
        guard let core else { return tr("Le cœur de Mirador n’a pas démarré.") }
        let failure: String? = await Task.detached {
            do {
                try core.setConversationBookmark(sessionId: sessionId, bookmarked: bookmarked)
                return nil
            } catch {
                return coreErrorMessage(error)
            }
        }.value
        refresh()
        return failure
    }

    func conversationTokens(_ sessionId: String) async -> SessionTokensView? {
        guard let core else { return nil }
        return await Task.detached { core.conversationTokens(sessionId: sessionId) }.value
    }

    func bookmarkPlace(_ sessionId: String, uuid: String) async -> ConversationHit? {
        guard let core else { return nil }
        return await Task.detached { (try? core.bookmarkPlace(sessionId: sessionId, uuid: uuid)) ?? nil }.value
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

    func sendFollowUp(
        _ text: String, settings: [String], toSession sessionId: String
    ) async -> FollowUpSender.Outcome {
        await FollowUpSender.shared.send(text, after: settings, toSession: sessionId)
    }

    func conversationLinks(_ sessionId: String) async -> ConversationLinksView? {
        guard let core else { return nil }
        return await Task.detached { try? core.conversationLinks(sessionId: sessionId, filter: .all) }.value
    }

    func conversationChanges(_ sessionId: String) async -> ConversationChangesView? {
        guard let core else { return nil }
        return await Task.detached { try? core.conversationChanges(sessionId: sessionId) }.value
    }

    func sessionTasks(_ sessionId: String) async -> Result<SessionTasksView, ChatComposeError> {
        guard let core else { return .failure(ChatComposeError(message: tr("Le cœur de Mirador n’a pas démarré."))) }
        return await Task.detached { () -> Result<SessionTasksView, ChatComposeError> in
            do {
                return .success(try core.sessionTasks(sessionId: sessionId))
            } catch {
                return .failure(ChatComposeError(message: coreErrorMessage(error)))
            }
        }.value
    }

    func sessionTaskContent(
        _ sessionId: String, taskId: String, limit: UInt32
    ) async -> Result<SessionTaskContentView, ChatComposeError> {
        guard let core else { return .failure(ChatComposeError(message: tr("Le cœur de Mirador n’a pas démarré."))) }
        return await Task.detached { () -> Result<SessionTaskContentView, ChatComposeError> in
            do {
                let content = try core.sessionTaskContent(sessionId: sessionId, taskId: taskId, messageLimit: limit)
                // An agent's thread draws them at once: their Markdown is read here.
                ChatMarkdown.read(content.messages)
                return .success(content)
            } catch {
                return .failure(ChatComposeError(message: coreErrorMessage(error)))
            }
        }.value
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

    func hostedSession(_ sessionId: String) async -> HostedSessionView? {
        guard let core else { return nil }
        return await Task.detached { core.hostedSession(sessionId: sessionId) }.value
    }

    func sessionAccountLabel(_ sessionId: String) async -> String? {
        guard let core else { return nil }
        return await Task.detached { core.sessionAccountLabel(sessionId: sessionId) }.value
    }

    func launchHosted(
        _ target: ChatTarget, text: String, suggested: Int64?, choice: ChatSessionChoice
    ) async -> Result<String, ChatComposeError> {
        guard let core else { return .failure(ChatComposeError(message: tr("Le cœur de Mirador n’a pas démarré."))) }
        let result = await Task.detached { () -> Result<String, ChatComposeError> in
            do {
                return .success(try core.launchHosted(target: target, text: text, suggestedId: suggested, choice: choice))
            } catch {
                return .failure(ChatComposeError(message: coreErrorMessage(error)))
            }
        }.value
        refresh()
        return result
    }

    func sendToHosted(_ text: String, pasted: [String], toSession sessionId: String) async -> String? {
        await hostedCall { try $0.sendToHosted(sessionId: sessionId, text: text, pasted: pasted) }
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

    func changeHostedMode(_ sessionId: String, to mode: PermissionModeKind) async -> String? {
        await hostedCall { try $0.changeHostedMode(sessionId: sessionId, mode: mode) }
    }

    func changeHostedChoice(_ sessionId: String, to choice: ChatSessionChoice) async -> String? {
        await hostedCall { try $0.changeHostedChoice(sessionId: sessionId, choice: choice) }
    }

    func hostedFullAccessNotice(_ sessionId: String) async -> String {
        guard let core else { return fullAccessNotice(inCopy: false) }
        return await Task.detached { core.fullAccessNoticeFor(sessionId: sessionId) }.value
    }

    /// Mirador quits: the sessions it runs go on in their keepers, those in its own process
    /// stop (core `quit_keeping_hosted`); « Quitter et arrêter les sessions » stops them all
    /// (core `stop_all_hosted`). A few seconds at most.
    func endHostedSessions(stoppingAll: Bool) async {
        guard let core else { return }
        await Task.detached {
            if stoppingAll { core.stopAllHosted() } else { core.quitKeepingHosted() }
        }.value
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

/// Where « Lancer » starts a new conversation: Mirador by default, the editor from its menu.
enum ChatLaunchPlace: String, Equatable {
    /// The workspace's editor (Cursor), the request pre-filled; the user sends it there.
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
    /// The copy the request waits for while its project's commands run; nil once it went.
    var copy: LaunchedCopy? = nil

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
