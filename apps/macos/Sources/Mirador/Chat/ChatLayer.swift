import AppKit
import MiradorCore
import SwiftUI

/// The ⌘K chat over the main window (the toolbar field, ⌘K, the global shortcut open it): a
/// veil over the window (dimmed and lightly blurred, as under a sheet), the panel in front,
/// sized with the window. Échap, ✕ or a click on the veil closes it; the drafts stay.
struct ChatLayer<Model: WindowModel>: View {
    let model: Model
    @Bindable var state: WindowState

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .top) {
                if state.chat.isOverWindow {
                    ChatScrim { state.chat.close() }
                        .transition(.opacity)
                    ChatHost(model: model, state: state)
                        .background(ChatKeys { key in
                            // The issue being written is over the chat: Échap closes it first.
                            if key == .escape, state.newIssue != nil { return false }
                            return key == .terminal ? state.chat.toggleTerminal(of: model) : state.chat.handle(key)
                        })
                        .frame(
                            width: ChatPanelSize.width(in: proxy.size),
                            height: ChatPanelSize.height(in: proxy.size)
                        )
                        .padding(.top, Theme.Space.s3)
                        .transition(
                            reduceMotion ? .opacity : .opacity.combined(with: .scale(scale: 0.98, anchor: .top))
                        )
                        // As both leave, the veil went over the chat, which darkened at once.
                        .zIndex(1)
                }
            }
            .frame(width: proxy.size.width, height: proxy.size.height, alignment: .top)
        }
        .animation(
            reduceMotion ? .easeOut(duration: 0.15) : .spring(response: 0.3, dampingFraction: 0.86),
            value: state.chat.isOverWindow
        )
    }
}

extension ChatState {
    /// Whether the key was for the chat: the keys of a conversation do nothing without one.
    func handle(_ key: ChatKeys.Key) -> Bool {
        switch key {
        case .escape:
            escape()
            return true
        case .findConversation:
            openListSearch()
            return true
        default: break
        }
        guard selection.sessionId != nil else { return false }
        switch key {
        case .find: openFind()
        case .previousPrompt: goToPrompt(-1)
        case .nextPrompt: goToPrompt(1)
        case .focusView: isFocusView.toggle()
        case .bookmark: bookmarks.toggleConversation()
        default: return false
        }
        return true
    }

    /// « Terminal » (⌃⌥T): folded, the keyboard goes back to the composer.
    @discardableResult
    func toggleTerminal(of model: some WindowModel) -> Bool {
        guard let id = selection.sessionId, let model = model as? any TerminalModel else { return false }
        if !model.toggleTerminals(of: id) { focusComposer() }
        return true
    }

    /// In a detached window, the tabs' keys too.
    func handle(_ key: ChatKeys.Key, in window: ChatWindowModel) -> Bool {
        switch key {
        case .newTab:
            windows?.newTab(beside: self)
        case .closeTab:
            // The last one closes with its window, as any window does.
            guard window.tabs.count > 1 else { return false }
            windows?.closeTab(window.selected.id, in: window)
        case .nextTab, .previousTab:
            guard window.tabs.count > 1 else { return false }
            windows?.stepTab(key == .nextTab ? 1 : -1, in: window)
        case .tab(let number):
            guard window.tabs.count > 1 else { return false }
            // ⌘9: the last one, as in a browser.
            let index = number == 9 ? window.tabs.count - 1 : number - 1
            if window.tabs.indices.contains(index) { windows?.selectTab(window.tabs[index].id, in: window) }
        default:
            return handle(key)
        }
        return true
    }

    /// Échap stops a dictation's recording first (its text goes into the field), then closes
    /// the list open above the composer, then the search, then the chat; in its own window the
    /// chat stays (⌘W closes it, as any window).
    private func escape() {
        if dictation.isRecording {
            dictation.stop()
        } else if case .preparing = dictation.phase {
            dictation.cancel()
        } else if popup != nil {
            popup = nil
        } else if find != nil {
            closeFind()
        } else if !isDetached {
            close()
        }
    }
}

/// The veil behind the chat: the window dimmed and lightly blurred, as under a sheet; only
/// dimmed with « Réduire la transparence ». Static. A click on it closes the chat.
struct ChatScrim: View {
    let onClose: () -> Void

    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        ZStack {
            if !reduceTransparency {
                // The material blurs what is under it in the window; at part opacity, lightly.
                Rectangle()
                    .fill(.ultraThinMaterial)
                    .opacity(0.75)
            }
            Color.black.opacity(dim)
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: onClose)
        .accessibilityHidden(true)
    }

    private var dim: Double {
        switch (colorScheme == .dark, reduceTransparency) {
        case (true, false): 0.28
        case (true, true): 0.4
        case (false, false): 0.1
        case (false, true): 0.2
        }
    }
}

/// The chat's size in the window's content: about 960 × 640, more in a large window (mostly in
/// height: more of the conversation in view; the reading column stays narrow), less in a small
/// one; with room for « Images et liens » always: the panel slides in and out beside the thread,
/// the chat keeping its size and place (its header does not move).
enum ChatPanelSize {
    /// « Images et liens ».
    static let linksWidth: CGFloat = 300

    static func width(in size: CGSize) -> CGFloat {
        let base = min(max(960, size.width * 0.72), 1200)
        return max(0, min(size.width - 32, base + linksWidth + 1))
    }

    /// What the thread keeps beside a panel, at least: what « Images et liens » leaves it in the
    /// narrowest window that shows both.
    private static let threadWidth = ChatWindowSize.withSidePanel - linksWidth - 1
    /// An agent's conversation or a command's output, comfortable to read.
    private static let comfortableWidth: CGFloat = 480

    /// The side panel's width while it shows one of them, in `room` for it and the thread.
    static func readingWidth(in room: CGFloat, isBeside: Bool) -> CGFloat {
        guard isBeside else { return max(0, min(room - 1, comfortableWidth)) }
        return max(linksWidth, min(room - 1 - threadWidth, max(comfortableWidth, room * 0.42))).rounded()
    }

    static func height(in size: CGSize) -> CGFloat {
        max(0, min(size.height - 28, min(max(640, size.height * 0.86), 1080)))
    }
}

/// Reads the conversations while the chat is open (every 2 s, and when the core announces a
/// change), and does what the panel asks: launch a new conversation, send a follow-up, list
/// files and commands, join files.
struct ChatHost<Model: WindowModel>: View {
    let model: Model
    @Bindable var state: WindowState
    /// The detached window it shows in; nil over the main one.
    var window: ChatWindowModel? = nil

    /// Tells this view from the chat's others, for the conversation each has in front. Its window
    /// uses it too, when it closes.
    private var placeId: UUID { window?.id ?? state.id }

    /// `.key` while the window is the one the user works in.
    @Environment(\.controlActiveState) private var activeState
    /// The folder and the editor of « Sans workspace », read when the chat opens and when it is
    /// picked.
    @State private var noWorkspace: OneOffSettingsView?
    /// The repositories of the projects picked, for « Dans une copie isolée », as last read.
    @State private var copySources: [Int64: [CopySourceView]] = [:]
    /// Why a new task of a project starts in a copy by default (another session works there);
    /// absent: in the project.
    @State private var copyDefaults: [Int64: String] = [:]
    /// What each repository's settings ask of its copies, read again while the copy's line shows.
    @State private var copySettings: [String: CopySettingsView] = [:]
    /// « Lancer »'s editors for the project picked (the core's `launch_editors`), as last read.
    @State private var launchEditorList: [EditorView] = []
    /// The permission modes offered (Claude Code's settings may turn some off), as last read.
    @State private var permissionModes: [PermissionModeOption] = []
    /// « Accès complet » asked for a session already open.
    @State private var fullAccessQuestion: FullAccessQuestion?
    /// Linear's tools, read while a request is about an issue.
    @State private var issueTools: LinearAgentTools?
    /// A launch in a copy held while the user reads the project's commands.
    @State private var pendingCommands: PendingCopyCommands?

    private var chat: ChatState { state.chat }
    private var store: ChatStore { state.chat.store }
    private var chatModel: (any ChatModel)? { model as? any ChatModel }
    private var isolation: (any IsolationModel)? { model as? any IsolationModel }
    private var linear: (any LinearModel)? { model as? any LinearModel }

    /// The session whose conversation is on screen, if the chat is open on one.
    private var shownSessionId: String? { chat.isOpen ? chat.selection.sessionId : nil }

    /// The shown conversation, while the window is the one the user works in.
    private var focusedSessionId: String? {
        (chat.isDetached ? chat.isWindowKey : activeState == .key) ? shownSessionId : nil
    }

    /// What « Réponse proposée » depends on: the conversation shown, Claude's last message read,
    /// the session's state (asked again when the conversation opens or Claude's turn ends).
    /// Nil when no composer would show it (« Message de suivi » off, a terminal session).
    private var replySuggestionKey: String? {
        guard let id = shownSessionId, id == chat.messagesSession,
              let conversation = chat.selectedConversation,
              chat.hosted[id]?.running == true || (conversation.inEditor && chatModel?.followUpEnabled == true)
        else { return nil }
        // Its stock replies (« Vas-y ») are in Mirador's language.
        return "\(id)|\(chat.messages.last?.id ?? "")|\(conversation.state)|\(Localizer.shared.language)"
    }

    /// The shown conversation's suggestion, while Claude's turn is over.
    private var replySuggestion: String? {
        guard let id = chat.selection.sessionId, let conversation = chat.selectedConversation,
              conversation.state == .review || conversation.state == .idle
        else { return nil }
        return chat.replySuggestions[id]
    }

    /// Asked of the core off the main thread; the field shows it once it comes.
    private func readReplySuggestion() async {
        guard replySuggestionKey != nil, let id = shownSessionId, let chatModel else { return }
        let suggestion = await chatModel.replySuggestion(id)
        guard !Task.isCancelled else { return }
        if store.replySuggestions[id] != suggestion { store.replySuggestions[id] = suggestion }
    }

    /// What the shown conversation waits for: answered in the chat, as in Claude Code. Its
    /// terminal's screen shows on its own card, read with the session (`hosted`), at once.
    private var conversationRequests: [RequestView] {
        guard let id = chat.selection.sessionId else { return [] }
        return model.snapshot.pending.filter { $0.sessionId == id && $0.kind != .terminal }
    }

    private func perform(_ request: RequestView, _ action: RequestAction) {
        withAnimation(.easeOut(duration: 0.2)) {
            switch action {
            case .allow: model.allow(request.id)
            case .always(let rule): model.allowAlways(request.id, rule: rule)
            case .deny: model.deny(request.id)
            case .answer(let answers): model.answer(request.id, answers)
            case .open: model.openInEditor(request.id)
            case .terminal(let index): model.answerTerminal(request.id, action: index)
            }
        }
    }

    /// Messages read per conversation (the last ones).
    /// Between two reads while the chat is open.
    private static var readInterval: Duration { .seconds(2) }
    /// Between two reads of the usage.
    private static var usageInterval: Int64 { 30_000 }
    /// Between two reads of the bookmarks: those set in Claude Code meanwhile.
    private static var bookmarksInterval: Int64 { 10_000 }

    var body: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            ChatPanel(
                conversations: chat.conversations,
                hasLoadedConversations: chat.hasLoadedConversations || chatModel == nil,
                selection: chat.selection,
                selected: chat.selectedConversation,
                launched: chat.launched,
                messages: chat.shownMessages,
                messagesSession: chat.messagesSession,
                isLoadingMessages: chat.isLoadingMessages,
                usage: chat.usage,
                usageMissing: chat.usageMissing,
                modelLabel: chat.selection.sessionId.flatMap { chat.models[$0] },
                tokens: chat.selection.sessionId.flatMap { id in
                    store.tokens[id] ?? model.snapshot.sessions.first { $0.sessionId == id }?.tokens
                },
                // The sections of STATUS.md this session writes (TaskProgress.swift).
                tasks: chat.selectedConversation.map { conversation in
                    model.workspaces.first { $0.id == conversation.workspaceId }?
                        .sessionTasks(sessionId: conversation.sessionId, cwd: conversation.folder) ?? []
                } ?? [],
                opensIn: chat.selection.sessionId.flatMap { id in
                    model.snapshot.sessions.first { $0.sessionId == id }?.opensIn
                } ?? tr("l’éditeur"),
                launchEditor: launchEditor,
                canLoadOlder: chat.canLoadOlder,
                isLoadingOlder: chat.isLoadingOlder,
                onLoadOlder: {
                    chat.loadOlder()
                    Task { await readOlderPage() }
                },
                now: Int64(context.date.timeIntervalSince1970 * 1000),
                composer: composerMode,
                draft: draft,
                focusRequest: chat.focusRequest,
                actions: actions,
                links: chat.selection.sessionId.flatMap { chat.links[$0] },
                isLinksPanelOpen: chat.showsLinksPanel,
                linkFilter: chat.linkFilter,
                changes: chat.selection.sessionId.flatMap { chat.changes[$0] },
                isChangesPanelOpen: chat.isChangesPanelOpen,
                sidePanelTasks: chatModel == nil ? nil : chat.tasks,
                tasksAtWork: chat.selection.sessionId.flatMap { chatModel?.tasksAtWork[$0] },
                find: chat.find,
                isFocusView: chat.isFocusView,
                promptStep: chat.promptStep,
                tools: tools,
                composeError: store.composeErrors[chat.draftKey],
                scrollRequest: chat.scrollRequest,
                requests: conversationRequests,
                onRequest: perform,
                replySuggestion: replySuggestion,
                dictation: chatModel == nil ? nil : chat.dictation,
                canContinueInMirador: chatModel != nil,
                isContinuing: chat.selection.sessionId.map { store.hostedBusy.contains($0) } ?? false,
                permissionModes: permissionModes,
                window: window.map(style),
                list: listTools
            )
        }
        .environment(\.chatBookmarks, chatModel == nil ? nil : chat.bookmarks)
        .background {
            if let chatModel {
                ChatTasksReader(
                    tasks: chat.tasks, model: chatModel, isShown: chat.isOpen,
                    atWork: chat.selection.sessionId.flatMap { chatModel.tasksAtWork[$0] })
            }
        }
        .onChange(of: state.id, initial: true) {
            let chat = chat
            chat.bookmarks.toggleConversation = {
                guard let id = chat.selection.sessionId else { return }
                setConversationBookmark(id, !listTools.isBookmarked(id))
            }
            chat.bookmarks.set = { messageId, bookmarked in
                guard let id = chat.messagesSession else { return }
                setBookmark(messageId, of: id, bookmarked)
            }
        }
        // A window's tabs take turns in this view: what it reads starts again with each.
        .task(id: ReadKey(tab: state.id, selection: chat.selection)) { await readLoop() }
        .task(id: replySuggestionKey) { await readReplySuggestion() }
        // « Langue » changed: what was read in the old one is read again.
        .onChange(of: Localizer.shared.language) {
            store.forgetReadings()
            Task { await read() }
        }
        // A conversation shown in the open chat counts as read.
        .onChange(of: shownSessionId, initial: true) {
            if let shownSessionId { chatModel?.markSessionRead(shownSessionId) }
        }
        .onChange(of: focusedSessionId, initial: true) {
            chatModel?.setFocusedConversation(focusedSessionId, in: placeId)
        }
        .onDisappear { chatModel?.setFocusedConversation(nil, in: placeId) }
        .task(id: SuggestionKey(tab: state.id, text: state.commandText)) { await suggestProject() }
        .task(id: ListKey(tab: state.id, words: chat.trimmedListQuery)) { await searchConversations() }
        .task(id: chat.showsBookmarks) { if chat.showsBookmarks { await readBookmarks() } }
        .task(id: popupQuery) { await readPopup() }
        .task(id: findRequest) { await searchConversation() }
        .task(id: infoTarget) { await readComposerInfo() }
        .task(id: state.picksNoWorkspace) { noWorkspace = model.oneOffSettings() }
        .task(id: copySourcesKey) { await readCopySources() }
        .task(id: draftIssue?.issueId) { await readIssueTools() }
        .copyCommandsQuestion($pendingCommands, model: isolation) { show(WindowToast(message: $0)) }
        .fullAccessQuestion($fullAccessQuestion) { changeMode($0, to: .fullAccess) }
        .task(id: chat.isOpen ? chat.selection : nil) {
            guard chat.isOpen else { return }
            permissionModes = await Task.detached { permissionModeOptions() }.value
        }
        .task(id: launchEditorsKey) {
            guard let key = launchEditorsKey else { return }
            launchEditorList = model.launchEditors(for: key.noWorkspace ? nil : key.workspaceId)
        }
        .onChange(of: model.snapshot) {
            guard !chat.isReading else { return }
            Task { await read() }
        }
        // Back from System Settings with the permission: the warnings go.
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            guard store.outcomes.values.contains(.accessibilityMissing), WindowRaiser.isTrusted else { return }
            store.outcomes = store.outcomes.filter { $0.value != .accessibilityMissing }
        }
    }

    private struct ReadKey: Equatable {
        let tab: UUID
        let selection: ChatSelection
    }

    private struct SuggestionKey: Equatable {
        let tab: UUID
        let text: String
    }

    private struct ListKey: Equatable {
        let tab: UUID
        let words: String
    }

    // MARK: What the panel shows

    private var composerMode: ChatComposerMode {
        switch chat.selection {
        case .new:
            return .newConversation(projectPick)
        case .launched:
            return .launched
        case .session(let id):
            if let hosted = hostedState(id) { return .hosted(hosted) }
            if let conversation = chat.selectedConversation, conversation.readOnly {
                return .readOnly(agent: conversation.agentLabel ?? "")
            }
            guard let conversation = chat.selectedConversation, conversation.inEditor else { return .terminal }
            guard let chatModel, chatModel.followUpEnabled else { return .followUpOff }
            return .followUp(isSending: chatModel.followUpSendingSession == id, outcome: store.outcomes[id])
        }
    }

    /// A session Mirador runs, or ran and that has not gone to the editor since: its composer
    /// writes into the terminal, or offers « Reprendre dans Cursor ».
    private func hostedState(_ id: String) -> ChatHostedState? {
        let isBusy = store.hostedBusy.contains(id)
        if let view = chat.hosted[id], view.running {
            return ChatHostedState(view: view, isSending: store.hostedSending.contains(id), isBusy: isBusy)
        }
        // Stopped: until the editor took the conversation back.
        guard let conversation = chat.selectedConversation, conversation.launchedInMirador, !conversation.inEditor
        else { return nil }
        if let view = chat.hosted[id] { return ChatHostedState(view: view, isBusy: isBusy) }
        let editor = model.snapshot.sessions.first { $0.sessionId == id }?.opensIn ?? tr("l’éditeur")
        return ChatHostedState(stoppedIn: editor, accountLabel: store.accountLabels[id], isBusy: isBusy)
    }

    /// The new conversation's draft is the toolbar field's; a follow-up has one per session.
    private var draft: Binding<String> {
        switch chat.selection {
        case .new, .launched:
            return Binding(
                get: { state.commandText },
                set: { text in
                    state.commandText = text
                    store.composeErrors[chat.newDraftKey] = nil
                    chat.dictation.issue = nil
                }
            )
        case .session(let id):
            return Binding(
                get: { store.drafts[id] ?? "" },
                set: { text in
                    store.drafts[id] = text
                    if store.outcomes[id] != nil { store.outcomes[id] = nil }
                    store.composeErrors[id] = nil
                    chat.dictation.issue = nil
                }
            )
        }
    }

    /// The editor « Lancer dans … » opens: the one picked in its list, else the workspace's, the
    /// one of Réglages for « Sans workspace » or before a project is chosen.
    private var launchEditor: String {
        if let editor = chosenEditor { return editor.name }
        if state.picksNoWorkspace { return noWorkspace?.editorName ?? tr("l’éditeur") }
        return state.selectedWorkspace.flatMap { id in
            model.workspaces.first { $0.id == id }?.launchEditorName
        } ?? noWorkspace?.editorName ?? tr("l’éditeur")
    }

    /// The editor picked in « Lancer »'s list, else the first one there (the project's).
    private var chosenEditor: EditorView? {
        launchEditorList.first { $0.id == store.launchEditorId } ?? launchEditorList.first
    }

    private struct LaunchEditorsKey: Equatable {
        let workspaceId: Int64?
        let noWorkspace: Bool
    }

    /// Read again when the project changes: its editor comes first.
    private var launchEditorsKey: LaunchEditorsKey? {
        guard chat.isOpen, chat.selection == .new else { return nil }
        return LaunchEditorsKey(workspaceId: state.selectedWorkspace, noWorkspace: state.picksNoWorkspace)
    }

    private var projectPick: ChatProjectPick {
        var pick = ChatProjectPick(
            choices: choices,
            all: model.workspaces
                .map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) }
                .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending },
            selected: state.selectedWorkspace,
            isPicked: state.pickedWorkspace != nil,
            isSearching: state.isSuggesting,
            hasQuery: state.trimmedCommand.count >= WindowState.suggestionThreshold,
            isLaunching: state.isLaunching,
            isNoWorkspace: state.picksNoWorkspace,
            noWorkspaceFolder: noWorkspace?.scratchFolder
        )
        pick.launchPlace = launchesInMirador ? .mirador : .editor
        pick.editors = launchEditorList
        pick.editorId = chosenEditor?.id
        pick.folder = folderPick
        pick.modes = permissionModes
        pick.mode = store.launchModes[chat.newDraftKey]
        return pick
    }

    /// The Linear issue the request being written is about.
    private var draftIssue: LinearIssueTask? {
        chat.selection == .new ? store.issues[chat.newDraftKey] : nil
    }

    /// Again every few seconds until Claude Code has them: the user may be running the command.
    private func readIssueTools() async {
        guard draftIssue != nil, let linear else { return }
        while !Task.isCancelled {
            let tools = await linear.readLinearAgentTools()
            guard !Task.isCancelled else { return }
            if issueTools != tools { issueTools = tools }
            if tools.installed { return }
            try? await Task.sleep(for: .seconds(5))
        }
    }

    private struct CopySourcesKey: Equatable {
        let workspaceId: Int64
        /// Read again when a copy is asked for: the branch, the files not committed.
        let isIsolated: Bool
        /// « Accès complet » starts in a copy unless the user says otherwise.
        let mode: PermissionModeKind?
    }

    /// The mode picked, when it applies: the editor's sessions go by the editor's setting.
    private var launchMode: PermissionModeKind? { launchesInMirador ? store.launchModes[chat.newDraftKey] : nil }

    /// The project whose repositories « Dossier » offers: the one picked for a new conversation.
    private var copySourcesKey: CopySourcesKey? {
        guard chat.isOpen, chat.selection == .new, let id = state.selectedWorkspace else { return nil }
        return CopySourcesKey(workspaceId: id, isIsolated: folderChoice.isIsolated, mode: launchMode)
    }

    /// The user's choice; until there is one, a copy when another session works in the project.
    private var folderChoice: ChatFolderChoice {
        if let chosen = store.folderChoices[chat.newDraftKey] { return chosen }
        return ChatFolderChoice(isIsolated: copyDefaultReason != nil)
    }

    /// Why the project picked starts its new tasks in a copy, while the user has not chosen.
    private var copyDefaultReason: String? {
        guard store.folderChoices[chat.newDraftKey] == nil else { return nil }
        return state.selectedWorkspace.flatMap { copyDefaults[$0] }
    }

    /// There before the project is found too: the field does not move while the user types.
    private var folderPick: ChatFolderPick? {
        guard isolation != nil, !state.picksNoWorkspace else { return nil }
        var pick = ChatFolderPick(sources: state.selectedWorkspace.flatMap { copySources[$0] }, choice: folderChoice)
        pick.settings = copySettings
        pick.defaultReason = copyDefaultReason
        return pick
    }

    /// The project's repositories and whether its tasks start in a copy; while the copy's line
    /// shows, its settings every few seconds (the user may be editing them).
    private func readCopySources() async {
        guard let id = copySourcesKey?.workspaceId, let isolation else { return }
        let sources = await isolation.copySources(id)
        guard !Task.isCancelled else { return }
        copySources[id] = sources
        copyDefaults[id] = await isolation.copyByDefault(id, mode: launchMode)
        while !Task.isCancelled, copySourcesKey?.isIsolated == true {
            for source in sources {
                if let settings = await isolation.copySettings(source.repository), copySettings[source.repository] != settings {
                    copySettings[source.repository] = settings
                }
            }
            try? await Task.sleep(for: .seconds(5))
        }
    }

    /// The suggestions, with the user's pick in front when the model did not offer it.
    private var choices: [WorkspaceChoice] {
        var choices = state.suggestion?.choices ?? []
        if let picked = state.pickedWorkspace,
           !choices.contains(where: { $0.id == picked }),
           let workspace = model.workspaces.first(where: { $0.id == picked })
        {
            choices.insert(WorkspaceChoice(id: workspace.id, name: workspace.name, client: workspace.client), at: 0)
        }
        return Array(choices.prefix(3))
    }

    // MARK: Reading the thread

    /// What a search depends on: the words, and the conversation as it grows.
    private struct FindRequest: Equatable {
        let sessionId: String
        let words: String
        let lastMessageId: String?
    }

    private var findRequest: FindRequest? {
        guard let find = chat.find, let id = shownSessionId else { return nil }
        return FindRequest(sessionId: id, words: find.trimmed, lastMessageId: chat.messages.last?.id)
    }

    /// Searched by the core off the main thread, after a pause in the typing; new words go to
    /// their latest match, a message that came meanwhile moves nothing.
    private func searchConversation() async {
        guard let request = findRequest, let chatModel else { return }
        var hits: [ConversationHit] = []
        if !request.words.isEmpty {
            try? await Task.sleep(for: .milliseconds(150))
            guard !Task.isCancelled else { return }
            hits = await chatModel.searchConversation(request.sessionId, query: request.words)
        }
        guard !Task.isCancelled, let find = chat.find, find.trimmed == request.words else { return }
        let isNew = find.searched != request.words
        chat.find?.receive(hits, for: request.words)
        if isNew, let hit = chat.find?.hit(0) { show(hit) }
    }

    private func show(_ hit: ConversationHit) {
        chat.find?.current = hit.messageId
        jump(to: hit.messageId, messagesFromEnd: hit.messagesFromEnd)
    }

    private func jump(to messageId: String, messagesFromEnd: UInt64, opensTool: Bool = false) {
        chat.jump(to: messageId, messagesFromEnd: messagesFromEnd, opensTool: opensTool)
        Task { await read() }
    }

    private var findActions: ChatFindActions {
        ChatFindActions(
            open: { chat.openFind() },
            close: { chat.closeFind() },
            setQuery: { chat.find?.query = $0 },
            step: { delta in
                if let hit = chat.find?.hit(delta) { show(hit) }
            }
        )
    }

    // MARK: Composer tools

    /// Where the composer's message goes: the session, or the new conversation's project.
    private var composerTarget: ChatTarget? {
        switch chat.selection {
        case .session(let id): .session(sessionId: id)
        case .new: state.picksNoWorkspace ? .scratch : state.selectedWorkspace.map { .workspace(workspaceId: $0) }
        case .launched: nil
        }
    }

    /// The models and efforts do not depend on the project: a new conversation shows them
    /// before one is chosen.
    private var infoTarget: ChatTarget? {
        switch chat.selection {
        case .session(let id): .session(sessionId: id)
        case .new: state.picksNoWorkspace ? .scratch : .workspace(workspaceId: state.selectedWorkspace ?? -1)
        case .launched: nil
        }
    }

    private var tools: ChatComposerTools {
        ChatComposerTools(
            info: infoTarget.flatMap { chat.composerInfo[$0] },
            attachments: store.attachments[chat.draftKey] ?? [],
            issue: draftIssue,
            missingIssueTools: issueTools.flatMap { $0.installed ? nil : $0 },
            popup: chat.popup,
            // A new conversation takes files before its project is chosen: they wait with the
            // draft (absolute paths), and go with the request once it is launched.
            canAttach: chat.selection == .new || composerTarget != nil,
            choice: store.choices[chat.draftKey] ?? .unchanged,
            choiceRoute: choiceRoute
        )
    }

    /// How the model and the effort picked reach Claude Code.
    private var choiceRoute: ChatChoiceRoute {
        switch chat.selection {
        case .new:
            return launchesInMirador ? .launch : .unavailable
        case .session(let id):
            guard infoTarget.flatMap({ chat.composerInfo[$0] })?.modelAndEffort == true else { return .unavailable }
            let state = chat.selectedConversation?.state
            if let hosted = chat.hosted[id], hosted.running {
                return state == .waiting || hosted.dialog != nil ? .afterAnswer : .live
            }
            return state == .running ? .afterTurn : .nextMessage
        case .launched:
            return .unavailable
        }
    }

    /// « Lancer » starts in Mirador unless its menu picked the editor (or no core runs them).
    private var launchesInMirador: Bool {
        chatModel != nil && store.launchPlace == .mirador
    }

    /// One pick in the list: what the session has already is not asked again.
    private func pick(_ change: (inout ChatSessionChoice) -> Void) {
        guard tools.canChooseModel else { return }
        let key = chat.draftKey
        var choice = store.choices[key] ?? .unchanged
        change(&choice)
        // While a change is on its way, what the session has is about to be something else.
        if store.liveChoices[key] != nil {
            store.choices[key] = choice
        } else if let info = infoTarget.flatMap({ chat.composerInfo[$0] }), chat.selection.sessionId != nil {
            if choice.model == info.currentModelAlias { (choice.model, choice.account) = (nil, nil) }
            if choice.effort == info.currentEffort { choice.effort = nil }
            if choice.ultracode == info.ultracode { choice.ultracode = nil }
        } else if choice.ultracode == false {
            choice.ultracode = nil
        }
        store.choices[key] = choice.isEmpty ? nil : choice
        if choiceRoute == .live, let id = chat.selection.sessionId { applySoon(id) }
    }

    /// The model or the effort picked for a session running here goes into its terminal once the
    /// picking pauses (the effort's bar crosses several levels).
    private func applySoon(_ id: String) {
        let picked = store.choices[id]
        Task {
            try? await Task.sleep(for: .milliseconds(600))
            guard picked != nil, store.choices[id] == picked else { return }
            if let failure = await applyChoice(id) { show(WindowToast(message: failure, tone: .error)) }
        }
    }

    /// What is still picked for a session running here, applied now; nil, or why not (the session
    /// then keeps what it has). One at a time: a pick made meanwhile follows.
    private func applyChoice(_ id: String) async -> String? {
        guard let chatModel else { return nil }
        while let choice = store.choices[id] {
            let change = store.liveChoices[id] ?? Task {
                let failure = await chatModel.changeHostedChoice(id, to: choice)
                let target = ChatTarget.session(sessionId: id)
                if let info = await chatModel.composerInfo(target) { store.composerInfo[target] = info }
                store.liveChoices[id] = nil
                if failure != nil || store.choices[id] == choice { store.choices[id] = nil }
                return failure
            }
            store.liveChoices[id] = change
            if let failure = await change.value { return failure }
        }
        return nil
    }

    private func stepEffort(_ delta: Int) {
        let tools = tools
        let levels = (tools.info?.efforts ?? []).map(\.level)
        guard !levels.isEmpty else { return }
        let index = levels.firstIndex { $0 == tools.effort?.level } ?? (delta > 0 ? -1 : levels.count)
        pick { $0.effort = levels[min(max(0, index + delta), levels.count - 1)] }
    }

    /// What the open list reads: its kind and query, for the target.
    private struct PopupQuery: Equatable {
        let kind: ChatPopupKind
        let query: String
        let target: ChatTarget
    }

    private var popupQuery: PopupQuery? {
        guard let popup = chat.popup, popup.kind == .files || popup.kind == .commands else { return nil }
        let target = composerTarget ?? infoTarget
        guard let target else { return nil }
        return PopupQuery(kind: popup.kind, query: popup.query, target: target)
    }

    /// The files or the commands for what was typed, read by the core off the main thread.
    private func readPopup() async {
        guard let query = popupQuery, let chatModel else { return }
        // A pause in the typing first.
        try? await Task.sleep(for: .milliseconds(60))
        guard !Task.isCancelled else { return }
        switch query.kind {
        case .files:
            let files = await chatModel.chatFiles(query.target, query: query.query)
            guard !Task.isCancelled, chat.popup?.kind == .files else { return }
            chat.popup?.files = files
        case .commands:
            let commands = await chatModel.chatCommands(query.target, query: query.query)
            guard !Task.isCancelled, chat.popup?.kind == .commands else { return }
            chat.popup?.commands = commands
        case .model, .effort, .projects:
            return
        }
        chat.popup?.hasLoaded = true
        if let popup = chat.popup, !popup.isChoosable(popup.selected) {
            chat.popup?.selected = popup.moved(1)
        }
    }

    private func readComposerInfo() async {
        guard let target = infoTarget, let chatModel else { return }
        if let info = await chatModel.composerInfo(target), store.composerInfo[target] != info {
            store.composerInfo[target] = info
        }
    }

    private var composerActions: ChatComposerActions {
        ChatComposerActions(
            token: { token, fromEdit in receive(token, fromEdit: fromEdit) },
            openPopup: { kind in
                chat.popup = popup(kind)
                chat.focusComposer()
            },
            closePopup: { chat.popup = nil },
            movePopup: { delta in
                guard let popup = chat.popup else { return }
                // ↑ raises the effort, as → does.
                if popup.kind == .effort { return stepEffort(-delta) }
                chat.popup?.selected = popup.moved(delta)
            },
            choose: { index in choose(index) },
            pickEffort: { level in pick { $0.effort = level } },
            pickUltracode: { isOn in pick { $0.ultracode = isOn } },
            stepEffort: stepEffort,
            attach: { urls in
                let items = ChatAttachment.joined(urls)
                guard !items.isEmpty else { return }
                chat.attach(items, to: chat.draftKey)
                store.composeErrors[chat.draftKey] = nil
            },
            pasted: { text in store.notePasted(text, in: chat.draftKey) },
            removeAttachment: { id in chat.removeAttachment(id, from: chat.draftKey) },
            detachIssue: { store.issues[chat.newDraftKey] = nil },
            dictate: dictate,
            openDictationIssue: { action in
                switch action {
                case .systemSettings(let url):
                    Microphone.openSettings(url)
                case .apiKey(let kind):
                    SettingsNavigation.prepare(.apiKeys, highlight: .apiKey(kind))
                    goToSettings()
                }
            }
        )
    }

    /// The microphone or ⇧⌘D. Should the field go away before the text is in (the chat closed,
    /// another conversation shown), the text goes at the end of the draft it was for.
    private func dictate() {
        guard let chatModel else { return }
        chat.popup = nil
        let draft = draft
        chat.dictation.toggle(services: chatModel) { text in
            draft.wrappedValue = DictationSplice.appended(text, to: draft.wrappedValue)
        }
    }

    /// The models, on the one the session has or will have.
    private var modelPopup: ChatPopup {
        let tools = tools
        var popup = ChatPopup(kind: .model)
        if tools.canChooseModel { popup.models = tools.offeredModels }
        popup.selected = popup.models.firstIndex { $0 == tools.currentModel } ?? 0
        return popup
    }

    /// `@` before a project is chosen: the projects first, then the files of the one picked.
    private func popup(_ kind: ChatPopupKind, query: String = "", token: NSRange? = nil) -> ChatPopup {
        if kind == .model { return modelPopup }
        guard kind == .files, composerTarget == nil else { return ChatPopup(kind: kind, query: query, token: token) }
        var popup = ChatPopup(kind: .projects, query: query, token: token)
        let pick = projectPick
        popup.projects = pick.choices + pick.all.filter { choice in !pick.choices.contains { $0.id == choice.id } }
        popup.hasLoaded = true
        return popup
    }

    /// The word under the caret: `@…` opens the files, `/…` at the start the commands; elsewhere
    /// the typed list closes (a list opened with its button closes on typing only).
    private func receive(_ token: ComposerToken?, fromEdit: Bool) {
        guard let token else {
            if let popup = chat.popup, popup.token != nil || fromEdit {
                chat.popup = nil
            }
            return
        }
        let kind: ChatPopupKind = token.kind == .command ? .commands : composerTarget == nil ? .projects : .files
        let range = NSRange(location: Int(token.start), length: Int(token.end) - Int(token.start))
        if var popup = chat.popup, popup.kind == kind {
            if popup.query != token.query {
                popup.query = token.query
                // The projects stay as they are: what is typed is the file's name.
                if kind != .projects {
                    popup.selected = 0
                    popup.hasLoaded = false
                }
            }
            popup.token = range
            if popup != chat.popup { chat.popup = popup }
        } else {
            chat.popup = popup(token.kind == .command ? .commands : .files, query: token.query, token: range)
        }
    }

    /// ↩, Tab or a click in the list: a file becomes a chip (its typed `@…` goes), a command
    /// takes the head of the message.
    private func choose(_ index: Int?) {
        guard let popup = chat.popup else { return }
        let index = index ?? popup.selected
        guard popup.isChoosable(index) else {
            // Nothing to choose (no match, the model): ↩ closes the list; the next one sends.
            if popup.rowCount == 0 || popup.kind == .model { chat.popup = nil }
            return
        }
        switch popup.kind {
        case .files:
            if let token = popup.token { replace(token, with: "") }
            chat.attach([ChatAttachment.mention(popup.files[index])], to: chat.draftKey)
        case .projects:
            state.pickedWorkspace = popup.projects[index].id
            chat.popup = ChatPopup(kind: .files, query: popup.query, token: popup.token)
            return
        case .commands:
            let name = popup.commands[index].name
            if ["/model", "/effort"].contains(name) {
                // Mirador's own list, rather than a command that opens one in the editor.
                if let token = popup.token { replace(token, with: "") }
                chat.popup = self.popup(name == "/model" ? .model : .effort)
                return
            }
            if let token = popup.token {
                let text = draft.wrappedValue as NSString
                let after = token.location + token.length
                let spaced = after < text.length && text.substring(with: NSRange(location: after, length: 1)) == " "
                replace(token, with: spaced ? name : name + " ")
            } else {
                // Opened with its button: the command goes first, replacing one already there.
                var text = draft.wrappedValue
                if text.hasPrefix("/") {
                    text = String(text.drop { !$0.isWhitespace }.drop { $0 == " " })
                }
                draft.wrappedValue = text.isEmpty ? name + " " : name + " " + text
            }
        case .model:
            let model = popup.models[index]
            pick {
                $0.model = model.alias
                $0.account = model.account
            }
        case .effort:
            break
        }
        chat.popup = nil
        chat.focusComposer()
    }

    private func replace(_ range: NSRange, with replacement: String) {
        let text = draft.wrappedValue as NSString
        guard range.location >= 0, range.location + range.length <= text.length else { return }
        draft.wrappedValue = text.replacingCharacters(in: range, with: replacement)
    }

    private var actions: ChatActions {
        ChatActions(
            select: { select($0) },
            submit: submit,
            pick: { id in
                state.pickedWorkspace = id
                chat.focusComposer()
            },
            pickNoWorkspace: {
                state.picksNoWorkspace = true
                chat.focusComposer()
            },
            openInCursor: { id in Task { await model.openSession(id) } },
            openSettings: {
                // Réglages › Cursor, the « Message de suivi » row lit up.
                SettingsNavigation.prepare(.cursor, highlight: .followUp)
                goToSettings()
            },
            openIntegrations: {
                // Réglages › Outils d’IA, Claude Code's hooks lit up.
                SettingsNavigation.prepare(.aiTools, highlight: .claudeCode)
                goToSettings()
            },
            close: { chat.close() },
            detach: { chat.windows?.detach() },
            reattach: { chat.windows?.reattach(chat) },
            togglePinOnTop: { chat.windows?.togglePin(of: chat) },
            showList: { chat.isListShown = $0 },
            tabs: tabActions,
            list: listActions,
            closeSidePanels: { chat.closeSidePanels() },
            toggleLinks: { chat.toggleLinksPanel() },
            filterLinks: { chat.linkFilter = $0 },
            jump: { link in jump(to: link.messageId, messagesFromEnd: link.messagesFromEnd) },
            toggleChanges: { chat.toggleChangesPanel() },
            toggleTasks: { chat.toggleTasksPanel() },
            showChange: { file in
                jump(to: file.messageId, messagesFromEnd: file.messagesFromEnd, opensTool: true)
            },
            toggleFocusView: { chat.isFocusView.toggle() },
            toggleTerminal: { chat.toggleTerminal(of: model) },
            find: findActions,
            composer: composerActions,
            chooseLaunchPlace: { place in
                store.launchPlace = place
                if place == .mirador { store.launchEditorId = nil }
                store.composeErrors[chat.newDraftKey] = nil
                chat.focusComposer()
            },
            chooseLaunchEditor: { editor in
                store.launchPlace = .editor
                store.launchEditorId = editor.id
                store.composeErrors[chat.newDraftKey] = nil
                chat.focusComposer()
            },
            chooseFolder: { choice in
                store.folderChoices[chat.newDraftKey] = choice
                store.composeErrors[chat.newDraftKey] = nil
                chat.focusComposer()
            },
            chooseMode: { mode in
                store.launchModes[chat.newDraftKey] = mode
                store.composeErrors[chat.newDraftKey] = nil
                chat.focusComposer()
            },
            openCopySettings: openCopySettings,
            copyLaunch: copyLaunchActions,
            hosted: hostedActions
        )
    }

    /// Réglages, in the main window: over it, the chat gives way; in its own, it stays.
    private func goToSettings() {
        if chat.isDetached {
            chat.windows?.showSettings()
        } else {
            state.destination = .settings
            chat.close()
        }
    }

    private func show(_ toast: WindowToast) {
        state.show(toast, for: 6)
    }

    // MARK: Conversations, tabs and windows

    /// In a detached window, a conversation open in another tab shows there.
    private func select(_ selection: ChatSelection, conversation: ConversationView? = nil) {
        if let windows = chat.windows, chat.isDetached {
            windows.select(selection, conversation: conversation, in: chat)
        } else {
            // Open in a detached window: it shows there rather than twice.
            if let id = selection.sessionId, id != chat.selection.sessionId, chat.windows?.showTab(ofSession: id) == true { return }
            chat.select(selection, conversation: conversation)
        }
    }

    private func style(_ window: ChatWindowModel) -> ChatWindowStyle {
        let others = window.siblings.compactMap { chat.windows?.model($0) }
        return ChatWindowStyle(
            isPinnedOnTop: window.isPinnedOnTop,
            isListShown: chat.isListShown,
            tabs: window.tabs.count > 1 || !others.isEmpty ? window.tabs.map { tab(of: $0, in: window) } : [],
            otherWindows: others.map { ChatWindowChoice(id: $0.id, title: tab(of: $0.selected, in: $0).title) }
        )
    }

    private func tab(of tab: WindowState, in window: ChatWindowModel) -> ChatTabItem {
        let isSelected = tab === window.selected
        switch tab.chat.selection {
        case .session(let id):
            let conversation = store.conversation(id) ?? tab.chat.selectedConversation
            return ChatTabItem(
                id: tab.id, title: conversation?.title ?? tr("Conversation"),
                place: conversation.map { $0.callsign.isEmpty ? $0.workspaceName : $0.callsign },
                state: conversation?.state, isSelected: isSelected)
        case .new:
            return ChatTabItem(
                id: tab.id, title: tab.trimmedCommand.isEmpty ? tr("Nouvelle conversation") : tab.trimmedCommand,
                isSelected: isSelected)
        case .launched:
            return ChatTabItem(id: tab.id, title: tab.chat.launched?.text ?? tr("Nouvelle conversation"), isSelected: isSelected)
        }
    }

    private var tabActions: ChatTabActions {
        guard let window, let windows = chat.windows else { return ChatTabActions() }
        return ChatTabActions(
            new: { windows.newTab(beside: chat) },
            select: { windows.selectTab($0, in: window) },
            close: { windows.closeTab($0, in: window) },
            move: { windows.moveTab($0, to: $1, in: window) },
            dragOut: { windows.dragTabOut($0, from: window) },
            dragBack: { windows.dragTabBack() },
            drop: { windows.dropTab($0, from: window) },
            moveTo: { windows.moveTab($0, from: window, to: $1) },
            gather: { windows.gather(into: chat) }
        )
    }

    private var listTools: ChatListTools {
        ChatListTools(
            query: chat.listQuery,
            matches: chat.trimmedListQuery.isEmpty ? nil : chat.listMatches,
            isSearching: chat.listSearched != chat.trimmedListQuery,
            showsBookmarks: chat.showsBookmarks,
            bookmarks: store.bookmarks,
            focusRequest: chat.listFocusRequest
        )
    }

    private var listActions: ChatListActions {
        ChatListActions(
            setQuery: { chat.listQuery = $0 },
            openMatch: open,
            showBookmarks: { chat.showsBookmarks = $0 },
            openBookmark: { bookmark in Task { await open(bookmark) } },
            removeBookmark: { bookmark in
                if bookmark.wholeConversation {
                    setConversationBookmark(bookmark.sessionId, false)
                } else {
                    setBookmark(bookmark.uuid, of: bookmark.sessionId, false)
                }
            },
            setConversationBookmark: setConversationBookmark,
            openInTab: chat.isDetached ? { chat.windows?.openInNewTab($0, beside: chat) } : nil,
            openInWindow: chat.windows == nil ? nil : { chat.windows?.openInNewWindow($0) }
        )
    }

    /// « Rechercher une conversation »: by the core off the main thread, after a pause in the
    /// typing.
    private func searchConversations() async {
        let words = chat.trimmedListQuery
        guard let chatModel, !words.isEmpty else { return chat.receive(matches: [], for: "") }
        try? await Task.sleep(for: .milliseconds(150))
        guard !Task.isCancelled else { return }
        let matches = await chatModel.searchConversations(words)
        guard !Task.isCancelled else { return }
        chat.receive(matches: matches, for: words)
    }

    /// A result: its conversation, on the words when its messages hold them.
    private func open(_ match: ConversationMatch) {
        let words = chat.trimmedListQuery
        let id = match.conversation.sessionId
        select(.session(id), conversation: match.conversation)
        guard match.excerpt != nil, chat.selection == .session(id) else { return }
        chat.openFind()
        chat.find?.query = words
    }

    // MARK: Signets

    private func readBookmarks() async {
        guard let chatModel else { return }
        store.bookmarksReadAt = Self.now()
        if let list = await chatModel.bookmarks() { store.receive(bookmarks: list) }
    }

    /// `messageId`: the message's, or its line's alone (a bookmark's `uuid`).
    private func setBookmark(_ messageId: String, of sessionId: String, _ bookmarked: Bool) {
        guard let chatModel else { return }
        Task {
            if let failure = await chatModel.setBookmark(sessionId, messageId: messageId, bookmarked) {
                show(WindowToast(message: failure, tone: .error))
            }
            await readBookmarks()
        }
    }

    private func setConversationBookmark(_ sessionId: String, _ bookmarked: Bool) {
        guard let chatModel else { return }
        Task {
            if let failure = await chatModel.setConversationBookmark(sessionId, bookmarked) {
                show(WindowToast(message: failure, tone: .error))
            }
            await readBookmarks()
        }
    }

    /// Its conversation, scrolled to the answer.
    private func open(_ bookmark: BookmarkView) async {
        guard let chatModel else { return }
        let id = bookmark.sessionId
        var known = store.conversation(id)
        if known == nil { known = await chatModel.conversation(id) }
        if bookmark.wholeConversation { return select(.session(id), conversation: known) }
        guard let place = await chatModel.bookmarkPlace(id, uuid: bookmark.uuid) else {
            show(WindowToast(message: tr("Cette réponse n’est plus dans la conversation."), tone: .error))
            return
        }
        select(.session(id), conversation: known)
        // Open in another tab, it shows there.
        let shown = window?.selected.chat ?? chat
        guard shown.selection == .session(id) else { return }
        shown.jump(to: place.messageId, messagesFromEnd: place.messagesFromEnd)
        if shown === chat { await read() }
    }

    // MARK: Sessions sans éditeur

    /// Each after the user's click; one at a time per session.
    private var hostedActions: ChatHostedActions {
        ChatHostedActions(
            interrupt: { id in hostedAction(id) { await $0.interruptHosted(id) } },
            stop: { id in hostedAction(id) { await $0.stopHosted(id) } },
            resume: { id in
                hostedAction(id, success: tr("\(chat.hosted[id]?.editorName ?? tr("L’éditeur")) s’ouvre sur la conversation.")) {
                    await $0.resumeHostedInEditor(id)
                }
            },
            continueHere: { id in
                hostedAction(id, success: tr("La conversation continue dans Mirador.")) {
                    await $0.continueInMirador(id)
                }
            },
            answer: { id, dialogId, index in
                hostedAction(id) { await $0.answerHostedDialog(id, dialogId: dialogId, action: index) }
            },
            changeMode: { id, mode in
                guard mode == .fullAccess, let chatModel else { return changeMode(id, to: mode) }
                Task {
                    fullAccessQuestion = FullAccessQuestion(
                        sessionId: id, notice: await chatModel.hostedFullAccessNotice(id))
                }
            }
        )
    }

    /// Another permission mode for a session running in Mirador, asked by the user. Its button
    /// shows it; « Accès complet » started Claude Code again: that is said.
    private func changeMode(_ id: String, to mode: PermissionModeKind) {
        let label = permissionModes.first { $0.mode == mode }?.label ?? ""
        hostedAction(id, success: mode == .fullAccess ? tr("La session continue : \(label).") : nil) {
            await $0.changeHostedMode(id, to: mode)
        }
    }

    /// Runs a hosted session's action off the main thread, then reads again; its error in a
    /// toast.
    private func hostedAction(
        _ id: String, success: String? = nil, _ call: @escaping @MainActor (any ChatModel) async -> String?
    ) {
        guard let chatModel, !store.hostedBusy.contains(id) else { return }
        store.hostedBusy.insert(id)
        Task {
            let failure = await call(chatModel)
            store.hostedBusy.remove(id)
            if let failure {
                show(WindowToast(message: failure, tone: .error))
            } else if let success {
                show(WindowToast(message: success))
            }
            await read()
        }
    }

    /// The selected session's place in Mirador, if it runs or ran there in this run.
    private func readHosted(_ id: String, with chatModel: any ChatModel) async {
        let view = await chatModel.hostedSession(id)
        if store.hosted[id] != view { store.hosted[id] = view }
        let account = view == nil ? await chatModel.sessionAccountLabel(id) : view?.accountLabel
        if store.accountLabels[id] != account { store.accountLabels[id] = account }
    }

    // MARK: Reading

    private func readLoop() async {
        while !Task.isCancelled {
            await read()
            try? await Task.sleep(for: Self.readInterval)
        }
    }

    /// The conversations, the selected one's messages and links, and now and then the usage;
    /// all read by the core off the main thread.
    private func read() async {
        guard let chatModel else { return }
        chat.isReading = true
        defer { chat.isReading = false }
        let now = Self.now()
        // A conversation opened for the first time: its messages before the list.
        if let id = chat.selection.sessionId, chat.isLoadingMessages {
            await readMessages(of: id, with: chatModel)
        }
        if let list = await chatModel.conversations() {
            chat.receive(conversations: list, now: now)
        }
        if let id = chat.selection.sessionId {
            // Older than the list's days (a tab kept open, a search's, a bookmark's).
            if chat.selectedConversation == nil, let alone = await chatModel.conversation(id) {
                chat.receive(selected: alone)
            }
            if chat.hosted[id] != nil || chat.selectedConversation?.launchedInMirador == true {
                await readHosted(id, with: chatModel)
            }
            await readMessages(of: id, with: chatModel)
            // Read together, set together: the panel is drawn once, not once for each.
            let label = await chatModel.conversationModel(id)
            let links = await chatModel.conversationLinks(id)
            let changes = await chatModel.conversationChanges(id)
            let info = await chatModel.composerInfo(.session(sessionId: id))
            let tokens = await chatModel.conversationTokens(id)
            if let tokens, store.tokens[id] != tokens { store.tokens[id] = tokens }
            if store.models[id] != label { store.models[id] = label }
            if let links, store.links[id] != links { store.links[id] = links }
            if let changes, store.changes[id] != changes { store.changes[id] = changes }
            if let info, store.composerInfo[.session(sessionId: id)] != info {
                store.composerInfo[.session(sessionId: id)] = info
            }
        } else if chat.selection == .new, chat.isOpen {
            // A key saved or removed in Réglages, another « Compte par défaut ».
            await readComposerInfo()
        }
        if now - store.bookmarksReadAt >= Self.bookmarksInterval { await readBookmarks() }
        if now - store.usageReadAt >= Self.usageInterval {
            store.usageReadAt = now
            let usage = await chatModel.usage()
            let missing = usage == nil ? await chatModel.usageMissingLabel() : nil
            if store.usage != usage { store.usage = usage }
            if store.usageMissing != missing { store.usageMissing = missing }
        }
        await readAhead(with: chatModel)
    }

    /// The page asked for by scrolling up, alone: the rest of a round can wait for the next.
    private func readOlderPage() async {
        guard let chatModel, let id = chat.selection.sessionId else { return }
        await readMessages(of: id, with: chatModel)
    }

    private func readMessages(of id: String, with chatModel: any ChatModel) async {
        let limit = chat.messageLimit
        let messages = await chatModel.conversationMessages(id, limit: UInt32(limit))
        // A page was asked for during the read: these fewer messages would take it back.
        if chat.selection.sessionId == id, chat.messageLimit != limit { return }
        if let messages {
            chat.receive(messages: messages, for: id, limit: limit)
        } else if chat.isLoadingMessages {
            // Unreadable transcript: the empty state rather than a reading forever.
            chat.receive(messages: [], for: id, limit: limit)
        }
    }

    /// The most recent conversations, read ahead a few at a round: opening one shows it at once,
    /// with its model, its links and its composer's tools.
    private func readAhead(with chatModel: any ChatModel) async {
        let recent = chat.conversations.prefix(Self.readAheadCount).map(\.sessionId)
        for id in store.uncached(recent).prefix(Self.readAheadPerRound) {
            guard !Task.isCancelled else { return }
            guard let messages = await chatModel.conversationMessages(id, limit: UInt32(ChatState.messagePage)) else {
                continue
            }
            store.cache(messages: messages, for: id)
            let details = ChatStore.Details(
                model: await chatModel.conversationModel(id),
                links: await chatModel.conversationLinks(id),
                changes: await chatModel.conversationChanges(id),
                composerInfo: await chatModel.composerInfo(.session(sessionId: id))
            )
            store.keep(details, for: id)
        }
    }

    /// How many of the most recent conversations are read ahead, and how many at a round.
    private static var readAheadCount: Int { 10 }
    private static var readAheadPerRound: Int { 3 }

    // MARK: Sending

    private func submit() {
        // While dictating, the words heard are not in the draft yet: the send button stops the
        // recording, and the next click sends.
        if chat.dictation.holdsField {
            if chat.dictation.isRecording { chat.dictation.stop() }
            return
        }
        switch chat.selection {
        case .new:
            if launchesInMirador {
                launchInMirador()
            } else {
                launch()
            }
        case .session(let id):
            if chat.hosted[id]?.running == true {
                sendToHosted(id)
            } else {
                sendFollowUp(id)
            }
        case .launched: break
        }
    }

    /// The mentions and joined files of a draft, as the core takes them.
    private func parts(of key: String) -> (mentions: [String], files: [String]) {
        let items = store.attachments[key] ?? []
        return (items.filter { $0.kind == .mention }.map(\.path), items.filter { $0.kind != .mention }.map(\.path))
    }

    /// ↩ on a new conversation: Cursor opens in the project (or the scratch folder of « Sans
    /// workspace ») with the request pre-filled (its files as `@path`); the user sends it there.
    /// The chat waits for its session, then shows it.
    private func launch(commandsConfirmed: Bool = false) {
        let text = state.trimmedCommand
        let key = chat.newDraftKey
        let (mentions, files) = parts(of: key)
        let noWorkspace = state.picksNoWorkspace
        let workspace = state.selectedWorkspace
        guard !text.isEmpty || !mentions.isEmpty || !files.isEmpty,
              noWorkspace || workspace != nil, !state.isLaunching
        else { return }
        let target: ChatTarget = workspace.map { .workspace(workspaceId: $0) } ?? .scratch
        let issue = store.issues[key]
        // An issue's request says nothing of its project: it teaches the picker nothing.
        let suggested = issue == nil ? state.suggestion?.chosen : workspace
        let scratch = noWorkspace ? model.oneOffSettings() : nil
        guard folderPick?.isReady != false else { return }
        let copy = folderPick?.copy
        if let copy, !commandsConfirmed {
            return askCommands(repository: copy.repository) { launch(commandsConfirmed: true) }
        }
        // Picked in « Lancer »'s list; nil: the project's editor, as the core chooses it.
        let editor = store.launchEditorId == nil ? nil : chosenEditor
        let editorName = launchEditor
        state.isLaunching = true
        store.composeErrors[key] = nil
        Task {
            var request = text
            // In a copy, the core puts the request together once the copy is there.
            if let chatModel, copy == nil, !mentions.isEmpty || !files.isEmpty {
                switch await chatModel.composeMessage(
                    target, text: text, mentions: mentions, attachments: files)
                {
                case .success(let composed): request = composed
                case .failure(let error):
                    state.isLaunching = false
                    store.composeErrors[key] = error.message
                    return
                }
            }
            let shown = workspace.flatMap { id in model.workspaces.first { $0.id == id } }
            chat.launched = LaunchedRequest(
                text: request,
                // In a copy, only its folder tells its session.
                workspaceId: copy == nil ? workspace : nil,
                workspaceName: shown?.name ?? (noWorkspace ? tr("Sans workspace") : ""),
                folder: scratch?.scratchFolder,
                editorName: editorName,
                at: Self.now(),
                knownSessions: Set(chat.conversations.map(\.sessionId))
            )
            chat.select(.launched)
            let attachments = store.attachments[key]
            store.attachments[key] = nil
            store.issues[key] = nil
            state.resetCommand()
            var isLaunched: Bool
            if let workspace, let copy, let isolation {
                let task = CopyTask(text: text, mentions: mentions, attachments: files, issueId: issue?.issueId)
                let folderChoice = folderChoice
                switch await isolation.makeCopy(
                    for: task, in: workspace, copy: copy, suggested: suggested, place: .editor(editorId: editor?.id))
                {
                case .success(let made) where made.runsCommands:
                    // The editor opens once the project's commands are done: the request waits here.
                    chat.launched?.folder = made.folderLabel
                    chat.launched?.copy = LaunchedCopy(
                        made: made, workspaceId: workspace, place: .editor, editor: editor, choice: .unchanged,
                        text: text, attachments: attachments, folderChoice: folderChoice, issue: issue)
                    store.folderChoices[key] = nil
                    // The next task starts in Mirador again.
                    store.launchPlace = .mirador
                    store.launchEditorId = nil
                    store.launchModes[key] = nil
                    store.choices[key] = nil
                    state.isLaunching = false
                    goOnInCopy(wait: true)
                    return
                case .success(let made):
                    switch await isolation.launchInCopy(made, in: workspace, editor: editor, wait: true) {
                    case .success(let launch):
                        expectSession(of: issue, in: workspace)
                        store.launchedCopies.insert(launch.folderLabel)
                        chat.launched?.folder = launch.folderLabel
                        store.folderChoices[key] = nil
                        isLaunched = true
                    case .failure(let error):
                        await isolation.discardCopy(made.folder)
                        store.composeErrors[key] = error.message
                        isLaunched = false
                    }
                case .failure(let error):
                    store.composeErrors[key] = error.message
                    isLaunched = false
                }
            } else if let workspace {
                expectSession(of: issue, in: workspace)
                await model.launch(request, in: workspace, suggested: suggested, editor: editor)
                isLaunched = model.lastError == nil
            } else {
                await model.launchWithoutWorkspace(request, editor: editor)
                isLaunched = model.lastError == nil
            }
            state.isLaunching = false
            if isLaunched {
                // The next task starts in Mirador again.
                store.launchPlace = .mirador
                store.launchEditorId = nil
                store.launchModes[key] = nil
                store.choices[key] = nil
                let said = tr("\(editorName) s’ouvre avec la demande pré-remplie, prête à être envoyée.")
                show(WindowToast(message: said))
                launched(issue, in: workspace, session: nil, after: said)
            } else {
                if let issue { linear?.forgetLinearLaunch(issue.issueId) }
                // The editor did not open (the toast says why): the request goes back to the composer.
                chat.launched = nil
                chat.select(.new)
                state.commandText = text
                if let workspace { state.pickedWorkspace = workspace } else { state.picksNoWorkspace = true }
                store.attachments[key] = attachments
                store.issues[key] = issue
            }
        }
    }

    // MARK: A request about a Linear issue

    /// The next session that starts in the workspace is the issue's. Said just before its editor
    /// opens, or once a copy is open: its preparation takes a while, and another session may start
    /// meanwhile.
    private func expectSession(of issue: LinearIssueTask?, in workspace: Int64) {
        if let issue { linear?.expectLinearSession(issue.issueId, in: workspace) }
    }

    /// The request went, in `session` when Mirador runs it: the issue goes to « In Progress », and
    /// the window says so (`after` what it says already).
    private func launched(_ issue: LinearIssueTask?, in workspace: Int64?, session: String?, after said: String? = nil) {
        guard let issue, let linear else { return }
        Task {
            guard let sentence = await linear.linearLaunched(issue.issueId, in: workspace, session: session) else { return }
            show(WindowToast(message: said.map { "\($0) \(sentence)" } ?? sentence))
        }
    }

    /// ↩ on a new conversation, « Lancer dans Mirador »: the core starts Claude Code in the
    /// project (or the scratch folder) with the request as its first message, in a terminal it
    /// owns; the chat shows the session at once. On failure the request stays in the composer.
    private func launchInMirador(commandsConfirmed: Bool = false) {
        let text = state.trimmedCommand
        let key = chat.newDraftKey
        let (mentions, files) = parts(of: key)
        let noWorkspace = state.picksNoWorkspace
        let workspace = state.selectedWorkspace
        guard let chatModel, !text.isEmpty || !mentions.isEmpty || !files.isEmpty,
              noWorkspace || workspace != nil, !state.isLaunching
        else { return }
        let target: ChatTarget = noWorkspace ? .scratch : workspace.map { .workspace(workspaceId: $0) } ?? .scratch
        let issue = store.issues[key]
        // An issue's request says nothing of its project: it teaches the picker nothing.
        let suggested = issue == nil ? state.suggestion?.chosen : workspace
        var choice = store.choices[key] ?? .unchanged
        choice.permissionMode = launchMode
        guard folderPick?.isReady != false else { return }
        let copy = folderPick?.copy
        if let copy, !commandsConfirmed {
            return askCommands(repository: copy.repository) { launchInMirador(commandsConfirmed: true) }
        }
        state.isLaunching = true
        store.composeErrors[key] = nil
        Task {
            var request = text
            if copy == nil, !mentions.isEmpty || !files.isEmpty {
                switch await chatModel.composeMessage(target, text: text, mentions: mentions, attachments: files) {
                case .success(let composed): request = composed
                case .failure(let error):
                    state.isLaunching = false
                    store.composeErrors[key] = error.message
                    return
                }
            }
            let launched: Result<String, ChatComposeError>
            if let workspace, let copy, let isolation {
                let folderChoice = folderChoice
                switch await isolation.makeCopy(
                    for: CopyTask(text: text, mentions: mentions, attachments: files, issueId: issue?.issueId),
                    in: workspace, copy: copy, suggested: suggested, place: .mirador)
                {
                case .success(let made) where made.runsCommands:
                    // The session starts once the project's commands are done: the request waits here.
                    let shown = model.workspaces.first { $0.id == workspace }
                    chat.launched = LaunchedRequest(
                        text: text,
                        workspaceId: nil,
                        workspaceName: shown?.name ?? "",
                        folder: made.folderLabel,
                        editorName: launchEditor,
                        at: Self.now(),
                        knownSessions: Set(chat.conversations.map(\.sessionId)),
                        copy: LaunchedCopy(
                            made: made, workspaceId: workspace, place: .mirador, editor: nil, choice: choice,
                            text: text, attachments: store.attachments[key], folderChoice: folderChoice, issue: issue)
                    )
                    chat.select(.launched)
                    state.forgetRequest()
                    state.isLaunching = false
                    goOnInCopy(wait: true)
                    return
                case .success(let made):
                    launched = await isolation.launchHostedInCopy(made, choice: choice, wait: true)
                    if case .failure = launched { await isolation.discardCopy(made.folder) }
                case .failure(let error):
                    launched = .failure(error)
                }
            } else {
                launched = await chatModel.launchHosted(target, text: request, suggested: suggested, choice: choice)
            }
            switch launched {
            case .success(let id):
                state.forgetRequest()
                state.isLaunching = false
                self.launched(issue, in: workspace, session: id)
                store.hosted[id] = await chatModel.hostedSession(id)
                chat.select(.session(id))
                await read()
            case .failure(let error):
                state.isLaunching = false
                store.composeErrors[key] = error.message
            }
        }
    }

    // MARK: A request waiting for its copy

    /// The request of `chat.launched` goes into its copy once the project's commands are done
    /// (at once when not `wait`: « Lancer quand même »); meanwhile the chat shows what runs.
    private func goOnInCopy(wait: Bool) {
        guard let isolation, var copy = chat.launched?.copy else { return }
        let folder = copy.made.folder
        copy.failure = nil
        copy.isBusy = true
        chat.launched?.copy = copy
        let chat = chat
        Task {
            let watch = Task { @MainActor in
                while !Task.isCancelled {
                    if let preparation = await isolation.copyPreparation(folder),
                       chat.launched?.copy?.made.folder == folder
                    {
                        chat.launched?.copy?.preparation = preparation
                    }
                    try? await Task.sleep(for: .milliseconds(400))
                }
            }
            defer { watch.cancel() }
            switch copy.place {
            case .mirador:
                let launched = await isolation.launchHostedInCopy(copy.made, choice: copy.choice, wait: wait)
                // Dropped meanwhile (« Annuler »): nothing more to show.
                guard chat.launched?.copy?.made.folder == folder else { return }
                switch launched {
                case .success(let id):
                    chat.launched = nil
                    chat.store.adoptedSessions.insert(id)
                    self.launched(copy.issue, in: copy.workspaceId, session: id)
                    chat.store.hosted[id] = await chatModel?.hostedSession(id)
                    if chat.selection == .launched { chat.select(.session(id)) }
                    await read()
                case .failure(let error):
                    chat.launched?.copy?.failure = error.message
                    chat.launched?.copy?.isBusy = false
                    chat.launched?.copy?.preparation = await isolation.copyPreparation(folder)
                }
            case .editor:
                let launched = await isolation.launchInCopy(copy.made, in: copy.workspaceId, editor: copy.editor, wait: wait)
                guard chat.launched?.copy?.made.folder == folder else { return }
                switch launched {
                case .success(let launch):
                    // From here, as any launch in the editor: its session is waited for.
                    chat.store.launchedCopies.insert(launch.folderLabel)
                    chat.launched?.copy = nil
                    chat.launched?.folder = launch.folderLabel
                    chat.launched?.at = Self.now()
                    let said = tr("\(launch.editorName) s’ouvre avec la demande pré-remplie, prête à être envoyée.")
                    show(WindowToast(message: said))
                    expectSession(of: copy.issue, in: copy.workspaceId)
                    self.launched(copy.issue, in: copy.workspaceId, session: nil, after: said)
                case .failure(let error):
                    chat.launched?.copy?.failure = error.message
                    chat.launched?.copy?.isBusy = false
                    chat.launched?.copy?.preparation = await isolation.copyPreparation(folder)
                }
            }
        }
    }

    private var copyLaunchActions: ChatCopyLaunchActions {
        ChatCopyLaunchActions(
            drop: dropCopy,
            launchAnyway: { goOnInCopy(wait: false) },
            prepareAgain: prepareCopyAgain,
            openLog: {
                guard let copy = chat.launched?.copy, let isolation else { return }
                Task {
                    if let failure = await isolation.openCopyLog(copy.made.folder, in: copy.workspaceId) {
                        show(WindowToast(message: failure))
                    }
                }
            }
        )
    }

    /// The project's commands, asked about before a copy runs them the first time or once they
    /// changed; `go` at once otherwise. `repository` for a new copy, `copy` for one prepared again.
    private func askCommands(repository: String? = nil, copy: String? = nil, then go: @escaping () -> Void) {
        guard let isolation else { return go() }
        Task {
            let asked: CopyCommandsView? =
                if let repository {
                    await isolation.copyCommandsToConfirm(repository: repository)
                } else if let copy {
                    await isolation.copyCommandsToConfirm(copy: copy)
                } else {
                    nil
                }
            if let asked {
                pendingCommands = PendingCopyCommands(commands: asked, then: go)
            } else {
                go()
            }
        }
    }

    /// « Préparer à nouveau » : the project's commands run again, then the request goes.
    private func prepareCopyAgain() {
        guard let copy = chat.launched?.copy, !copy.isBusy else { return }
        askCommands(copy: copy.made.folder) { prepareCopyAgainConfirmed() }
    }

    private func prepareCopyAgainConfirmed() {
        guard let isolation, let copy = chat.launched?.copy, !copy.isBusy else { return }
        chat.launched?.copy?.isBusy = true
        Task {
            if let failure = await isolation.prepareCopyAgain(copy.made.folder) {
                chat.launched?.copy?.failure = failure
                chat.launched?.copy?.isBusy = false
                return
            }
            chat.launched?.copy?.isBusy = false
            goOnInCopy(wait: true)
        }
    }

    /// « Annuler », « Supprimer la copie » : the preparation stops, the copy goes (unless work
    /// would be lost: it then stays on the workspace's page), and the request comes back to the
    /// field when the field is empty.
    private func dropCopy() {
        guard let isolation, let copy = chat.launched?.copy else { return }
        chat.launched = nil
        chat.select(.new)
        if state.trimmedCommand.isEmpty {
            state.commandText = copy.text
            state.pickedWorkspace = copy.workspaceId
            store.attachments[chat.newDraftKey] = copy.attachments
            store.folderChoices[chat.newDraftKey] = copy.folderChoice
            store.launchModes[chat.newDraftKey] = copy.choice.permissionMode
            store.issues[chat.newDraftKey] = copy.issue
        }
        Task { await isolation.discardCopy(copy.made.folder) }
    }

    /// « Réglage » under the copy's line: the file opens in the project's editor (made first
    /// when missing); said in the field when it cannot.
    private func openCopySettings(_ repository: String, personal: Bool) {
        guard let isolation, let workspace = state.selectedWorkspace else { return }
        let key = chat.newDraftKey
        Task {
            if let failure = await isolation.openCopySettings(repository, in: workspace, personal: personal) {
                store.composeErrors[key] = failure
            } else if let settings = await isolation.copySettings(repository) {
                copySettings[repository] = settings
            }
        }
    }

    /// ↩ on a session Mirador runs: put together by the core (files as `@path`), then written
    /// into its terminal (typed, then Enter). Works with « Message de suivi » off: nothing is
    /// pasted into another app.
    private func sendToHosted(_ id: String) {
        guard let chatModel, !store.hostedSending.contains(id) else { return }
        let text = (store.drafts[id] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let (mentions, files) = parts(of: id)
        guard !text.isEmpty || !mentions.isEmpty || !files.isEmpty else { return }
        store.composeErrors[id] = nil
        store.hostedSending.insert(id)
        Task {
            defer { store.hostedSending.remove(id) }
            var message = text
            if !mentions.isEmpty || !files.isEmpty {
                switch await chatModel.composeMessage(
                    .session(sessionId: id), text: text, mentions: mentions, attachments: files)
                {
                case .success(let composed): message = composed
                case .failure(let error):
                    store.composeErrors[id] = error.message
                    return
                }
            }
            // The message goes with the model just picked, or waits for another ↩.
            if let failure = await applyChoice(id) {
                store.composeErrors[id] = failure
                return
            }
            if let failure = await chatModel.sendToHosted(message, pasted: store.pasted[id] ?? [], toSession: id) {
                store.composeErrors[id] = failure
            } else {
                store.clearDraft(id)
            }
            await read()
        }
    }

    /// ↩ on a conversation open in Cursor, with « Message de suivi » on: put together by the
    /// core (files as `@path`), pasted into it, then sent there (FollowUpSender checks every
    /// step).
    private func sendFollowUp(_ id: String) {
        guard let chatModel, chatModel.followUpEnabled, chatModel.followUpSendingSession == nil else { return }
        let text = (store.drafts[id] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let (mentions, files) = parts(of: id)
        guard !text.isEmpty || !mentions.isEmpty || !files.isEmpty else { return }
        store.outcomes[id] = nil
        store.composeErrors[id] = nil
        // Picked while Claude works, they wait for a message sent once its turn is over.
        let choice = choiceRoute == .nextMessage ? store.choices[id] : nil
        Task {
            var message = text
            if !mentions.isEmpty || !files.isEmpty {
                switch await chatModel.composeMessage(
                    .session(sessionId: id), text: text, mentions: mentions, attachments: files)
                {
                case .success(let composed): message = composed
                case .failure(let error):
                    store.composeErrors[id] = error.message
                    return
                }
            }
            let outcome = await chatModel.sendFollowUp(
                message, settings: choice.map(sessionChoiceCommands) ?? [], toSession: id)
            if outcome == .sent {
                // Unless another was picked meanwhile.
                if let choice, store.choices[id] == choice { store.choices[id] = nil }
                store.clearDraft(id)
            }
            store.outcomes[id] = outcome
            await read()
        }
    }

    // MARK: Project of a new conversation

    /// Keywords first; when they are not clear, the model decides (AppModel).
    private func suggestProject() async {
        let text = state.trimmedCommand
        guard text.count >= WindowState.suggestionThreshold else {
            state.suggestion = nil
            state.isSuggesting = false
            return
        }
        state.isSuggesting = true
        // Wait for a pause in the typing before asking.
        try? await Task.sleep(for: .milliseconds(300))
        guard !Task.isCancelled else { return }
        let suggestion = await model.suggestProject(for: text)
        guard !Task.isCancelled, text == state.trimmedCommand else { return }
        state.suggestion = suggestion
        state.isSuggesting = false
    }

    private static func now() -> Int64 {
        Int64(Date().timeIntervalSince1970 * 1000)
    }
}

/// The chat's keys wherever the keyboard focus is in its window (a conversation row, the
/// thread): Échap, and those of the conversation shown (⌘F, ⌥⌘↑, ⌥⌘↓, ⌃⌥F, ⌘D). Échap is left to
/// an input method composing text.
struct ChatKeys: NSViewRepresentable {
    enum Key: Equatable {
        case escape
        /// ⌘F: « Rechercher dans la conversation ».
        case find
        /// ⌥⌘↑ and ⌥⌘↓: the user's message above, below.
        case previousPrompt, nextPrompt
        /// ⌃⌥F: « Vue concentrée ».
        case focusView
        /// ⌃⌥T: « Terminal ».
        case terminal
        /// ⇧⌘F: « Rechercher une conversation ».
        case findConversation
        /// ⌘D: the conversation goes into « Signets », or leaves them.
        case bookmark
        /// In a detached window: ⌘T or ⌘N, ⌘W, ⌃Tab and ⌃⇧Tab, ⌘1 to ⌘9.
        case newTab, closeTab, nextTab, previousTab
        case tab(Int)

        init?(_ event: NSEvent) {
            // The arrows come with `.function` and `.numericPad`.
            let modifiers = event.modifierFlags.intersection([.command, .option, .control, .shift])
            let code = Int(event.keyCode)
            switch (code, modifiers) {
            case (Self.escapeCode, []): self = .escape
            case (Self.upCode, [.command, .option]): self = .previousPrompt
            case (Self.downCode, [.command, .option]): self = .nextPrompt
            case (Self.tabCode, .control): self = .nextTab
            case (Self.tabCode, [.control, .shift]): self = .previousTab
            default:
                // The digits by their key: they need ⇧ on a French keyboard.
                if modifiers == .command, let digit = Self.digitCodes.firstIndex(of: code) {
                    self = .tab(digit + 1)
                    return
                }
                // The letter, wherever the keyboard puts it.
                switch (event.charactersIgnoringModifiers?.lowercased(), modifiers) {
                case ("f", .command): self = .find
                case ("f", [.control, .option]): self = .focusView
                case ("t", [.control, .option]): self = .terminal
                case ("f", [.command, .shift]): self = .findConversation
                case ("d", .command): self = .bookmark
                case ("t", .command), ("n", .command): self = .newTab
                case ("w", .command): self = .closeTab
                default: return nil
                }
            }
        }

        private static let escapeCode = 53
        private static let tabCode = 48
        /// The keys 1 to 9 above the letters.
        private static let digitCodes = [18, 19, 20, 21, 23, 22, 26, 28, 25]
        private static let downCode = 125
        private static let upCode = 126
    }

    /// False when the key was not for the chat: it goes on its way.
    let onKey: (Key) -> Bool

    func makeNSView(context: Context) -> NSView {
        let view = MonitorView()
        view.onKey = onKey
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        (nsView as? MonitorView)?.onKey = onKey
    }

    private final class MonitorView: NSView {
        var onKey: ((Key) -> Bool)?
        private var monitor: Any?

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if let monitor {
                NSEvent.removeMonitor(monitor)
                self.monitor = nil
            }
            guard window != nil else { return }
            monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                guard let self, let window = self.window, event.window === window, let key = Key(event) else {
                    return event
                }
                if key == .escape, let text = window.firstResponder as? NSTextView, text.hasMarkedText() { return event }
                // The shell's programs have their own use of it.
                if key == .escape, window.firstResponder is ShellScreen { return event }
                return self.onKey?(key) == true ? nil : event
            }
        }

        override func hitTest(_ point: NSPoint) -> NSView? { nil }
    }
}
