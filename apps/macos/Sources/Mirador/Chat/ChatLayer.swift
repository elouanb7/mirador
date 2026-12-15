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
                if state.chat.isOpen {
                    ChatScrim { state.chat.close() }
                        .transition(.opacity)
                    ChatHost(model: model, state: state)
                        .background(EscapeToClose { escape() })
                        .frame(
                            width: ChatPanelSize.width(in: proxy.size),
                            height: ChatPanelSize.height(in: proxy.size)
                        )
                        .padding(.top, Theme.Space.s3)
                        .transition(
                            reduceMotion ? .opacity : .opacity.combined(with: .scale(scale: 0.98, anchor: .top))
                        )
                }
            }
            .frame(width: proxy.size.width, height: proxy.size.height, alignment: .top)
        }
        .animation(
            reduceMotion ? .easeOut(duration: 0.15) : .spring(response: 0.3, dampingFraction: 0.86),
            value: state.chat.isOpen
        )
    }

    /// Échap stops a dictation's recording first (its text goes into the field), then closes
    /// the list open above the composer, then the chat.
    private func escape() {
        let dictation = state.chat.dictation
        if dictation.isRecording {
            dictation.stop()
        } else if case .preparing = dictation.phase {
            dictation.cancel()
        } else if state.chat.popup != nil {
            state.chat.popup = nil
        } else {
            state.chat.close()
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

    static func height(in size: CGSize) -> CGFloat {
        max(0, min(size.height - 28, min(max(640, size.height * 0.86), 1080)))
    }
}

/// Reads the conversations while the chat is open (every 2 s, and when the core announces a
/// change), and does what the panel asks: launch a new conversation, send a follow-up, list
/// files and commands, join files.
private struct ChatHost<Model: WindowModel>: View {
    let model: Model
    @Bindable var state: WindowState

    /// `.key` while the window is the one the user works in.
    @Environment(\.controlActiveState) private var activeState
    /// The folder and the editor of « Sans workspace », read when the chat opens and when it is
    /// picked.
    @State private var noWorkspace: OneOffSettingsView?

    private var chat: ChatState { state.chat }
    private var chatModel: (any ChatModel)? { model as? any ChatModel }

    /// The session whose conversation is on screen, if the chat is open on one.
    private var shownSessionId: String? { chat.isOpen ? chat.selection.sessionId : nil }

    /// The shown conversation, while the window is the one the user works in.
    private var focusedSessionId: String? { activeState == .key ? shownSessionId : nil }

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
        if chat.replySuggestions[id] != suggestion { chat.replySuggestions[id] = suggestion }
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
                    model.snapshot.sessions.first { $0.sessionId == id }?.tokens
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
                isLinksPanelOpen: chat.isLinksPanelOpen,
                linkFilter: chat.linkFilter,
                tools: tools,
                composeError: chat.composeErrors[chat.draftKey],
                scrollRequest: chat.scrollRequest,
                requests: conversationRequests,
                onRequest: perform,
                replySuggestion: replySuggestion,
                dictation: chatModel == nil ? nil : chat.dictation,
                canContinueInMirador: chatModel?.hostedSessionsEnabled == true,
                isContinuing: chat.selection.sessionId.map { chat.hostedBusy.contains($0) } ?? false
            )
        }
        .task(id: chat.selection) { await readLoop() }
        .task(id: replySuggestionKey) { await readReplySuggestion() }
        // « Langue » changed: what was read in the old one is read again.
        .onChange(of: Localizer.shared.language) {
            chat.forgetReadings()
            Task { await read() }
        }
        // A conversation shown in the open chat counts as read.
        .onChange(of: shownSessionId, initial: true) {
            if let shownSessionId { chatModel?.markSessionRead(shownSessionId) }
        }
        .onChange(of: focusedSessionId, initial: true) {
            chatModel?.setFocusedConversation(focusedSessionId)
        }
        .onDisappear { chatModel?.setFocusedConversation(nil) }
        .task(id: state.commandText) { await suggestProject() }
        .task(id: popupQuery) { await readPopup() }
        .task(id: infoTarget) { await readComposerInfo() }
        .task(id: state.picksNoWorkspace) { noWorkspace = model.oneOffSettings() }
        .onChange(of: model.snapshot) {
            guard !chat.isReading else { return }
            Task { await read() }
        }
        // Back from System Settings with the permission: the warnings go.
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            guard chat.outcomes.values.contains(.accessibilityMissing), WindowRaiser.isTrusted else { return }
            chat.outcomes = chat.outcomes.filter { $0.value != .accessibilityMissing }
        }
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
            guard let conversation = chat.selectedConversation, conversation.inEditor else { return .terminal }
            guard let chatModel, chatModel.followUpEnabled else { return .followUpOff }
            return .followUp(isSending: chatModel.followUpSendingSession == id, outcome: chat.outcomes[id])
        }
    }

    /// A session Mirador runs, or ran and that has not gone to the editor since: its composer
    /// writes into the terminal, or offers « Reprendre dans Cursor ».
    private func hostedState(_ id: String) -> ChatHostedState? {
        let isBusy = chat.hostedBusy.contains(id)
        if let view = chat.hosted[id], view.running {
            return ChatHostedState(view: view, isSending: chat.hostedSending.contains(id), isBusy: isBusy)
        }
        // Stopped: until the editor took the conversation back.
        guard let conversation = chat.selectedConversation, conversation.launchedInMirador, !conversation.inEditor
        else { return nil }
        if let view = chat.hosted[id] { return ChatHostedState(view: view, isBusy: isBusy) }
        let editor = model.snapshot.sessions.first { $0.sessionId == id }?.opensIn ?? tr("l’éditeur")
        return ChatHostedState(stoppedIn: editor, isBusy: isBusy)
    }

    /// The new conversation's draft is the toolbar field's; a follow-up has one per session.
    private var draft: Binding<String> {
        switch chat.selection {
        case .new, .launched:
            return Binding(
                get: { state.commandText },
                set: { text in
                    state.commandText = text
                    chat.composeErrors[ChatState.newDraftKey] = nil
                    chat.dictation.issue = nil
                }
            )
        case .session(let id):
            return Binding(
                get: { chat.drafts[id] ?? "" },
                set: { text in
                    chat.drafts[id] = text
                    if chat.outcomes[id] != nil { chat.outcomes[id] = nil }
                    chat.composeErrors[id] = nil
                    chat.dictation.issue = nil
                }
            )
        }
    }

    /// The editor ↩ opens: the workspace's, the one of Réglages for « Sans workspace ».
    private var launchEditor: String {
        if state.picksNoWorkspace { return noWorkspace?.editorName ?? tr("l’éditeur") }
        return state.selectedWorkspace.flatMap { id in
            model.workspaces.first { $0.id == id }?.launchEditorName
        } ?? tr("l’éditeur")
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
        if chatModel?.hostedSessionsEnabled == true {
            pick.launchPlace = chat.launchPlace
        }
        return pick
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
            attachments: chat.attachments[chat.draftKey] ?? [],
            popup: chat.popup,
            canAttach: composerTarget != nil
        )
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
        case .model, .effort:
            return
        }
        chat.popup?.hasLoaded = true
        if let popup = chat.popup, !popup.isChoosable(popup.selected) {
            chat.popup?.selected = popup.moved(1)
        }
    }

    private func readComposerInfo() async {
        guard let target = infoTarget, let chatModel else { return }
        if let info = await chatModel.composerInfo(target), chat.composerInfo[target] != info {
            chat.composerInfo[target] = info
        }
    }

    private var composerActions: ChatComposerActions {
        ChatComposerActions(
            token: { token, fromEdit in receive(token, fromEdit: fromEdit) },
            openPopup: { kind in
                chat.popup = ChatPopup(kind: kind)
                chat.focusComposer()
            },
            closePopup: { chat.popup = nil },
            movePopup: { delta in
                guard let popup = chat.popup else { return }
                chat.popup?.selected = popup.moved(delta)
            },
            choose: { index in choose(index) },
            attach: { urls in
                let items = ChatAttachment.joined(urls)
                guard !items.isEmpty else { return }
                chat.attach(items, to: chat.draftKey)
                chat.composeErrors[chat.draftKey] = nil
            },
            removeAttachment: { id in chat.removeAttachment(id, from: chat.draftKey) },
            dictate: dictate,
            openDictationIssue: { action in
                switch action {
                case .systemSettings(let url):
                    Microphone.openSettings(url)
                case .apiKey(let kind):
                    chat.close()
                    SettingsNavigation.prepare(.apiKeys, highlight: .apiKey(kind))
                    state.destination = .settings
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

    /// The word under the caret: `@…` opens the files, `/…` at the start the commands; elsewhere
    /// the typed list closes (a list opened with its button closes on typing only).
    private func receive(_ token: ComposerToken?, fromEdit: Bool) {
        guard let token else {
            if let popup = chat.popup, popup.token != nil || fromEdit {
                chat.popup = nil
            }
            return
        }
        let kind: ChatPopupKind = token.kind == .mention ? .files : .commands
        if kind == .files, composerTarget == nil { return }
        let range = NSRange(location: Int(token.start), length: Int(token.end) - Int(token.start))
        if var popup = chat.popup, popup.kind == kind {
            if popup.query != token.query {
                popup.query = token.query
                popup.selected = 0
                popup.hasLoaded = false
            }
            popup.token = range
            if popup != chat.popup { chat.popup = popup }
        } else {
            chat.popup = ChatPopup(kind: kind, query: token.query, token: range)
        }
    }

    /// ↩, Tab or a click in the list: a file becomes a chip (its typed `@…` goes), a command
    /// takes the head of the message.
    private func choose(_ index: Int?) {
        guard let popup = chat.popup else { return }
        let index = index ?? popup.selected
        guard popup.isChoosable(index) else {
            // Nothing to choose (no match, the model, the effort): ↩ closes the list; the next
            // one sends.
            if popup.rowCount == 0 || popup.kind == .model || popup.kind == .effort { chat.popup = nil }
            return
        }
        switch popup.kind {
        case .files:
            if let token = popup.token { replace(token, with: "") }
            chat.attach([ChatAttachment.mention(popup.files[index])], to: chat.draftKey)
        case .commands:
            let name = popup.commands[index].name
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
        case .model, .effort:
            return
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
            select: { chat.select($0) },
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
                chat.close()
                SettingsNavigation.prepare(.cursor, highlight: .followUp)
                state.destination = .settings
            },
            openIntegrations: {
                // Réglages › Intégrations, the Claude Code row lit up.
                chat.close()
                SettingsNavigation.prepare(.integrations, highlight: .claudeCode)
                state.destination = .settings
            },
            close: { chat.close() },
            toggleLinks: { chat.toggleLinksPanel() },
            filterLinks: { chat.linkFilter = $0 },
            jump: { link in
                chat.jump(to: link)
                Task { await read() }
            },
            composer: composerActions,
            chooseLaunchPlace: { place in
                chat.launchPlace = place
                chat.composeErrors[ChatState.newDraftKey] = nil
                chat.focusComposer()
            },
            hosted: hostedActions
        )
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
            }
        )
    }

    /// Runs a hosted session's action off the main thread, then reads again; its error in a
    /// toast.
    private func hostedAction(
        _ id: String, success: String? = nil, _ call: @escaping @MainActor (any ChatModel) async -> String?
    ) {
        guard let chatModel, !chat.hostedBusy.contains(id) else { return }
        chat.hostedBusy.insert(id)
        Task {
            let failure = await call(chatModel)
            chat.hostedBusy.remove(id)
            if let failure {
                state.show(WindowToast(message: failure, tone: .error), for: 6)
            } else if let success {
                state.show(WindowToast(message: success), for: 6)
            }
            await read()
        }
    }

    /// The selected session's place in Mirador, if it runs or ran there in this run.
    private func readHosted(_ id: String, with chatModel: any ChatModel) async {
        let view = await chatModel.hostedSession(id)
        if chat.hosted[id] != view { chat.hosted[id] = view }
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
            if chat.hosted[id] != nil || chat.selectedConversation?.launchedInMirador == true {
                await readHosted(id, with: chatModel)
            }
            await readMessages(of: id, with: chatModel)
            // Read together, set together: the panel is drawn once, not once for each.
            let label = await chatModel.conversationModel(id)
            let links = await chatModel.conversationLinks(id)
            let info = await chatModel.composerInfo(.session(sessionId: id))
            if chat.models[id] != label { chat.models[id] = label }
            if let links, chat.links[id] != links { chat.links[id] = links }
            if let info, chat.composerInfo[.session(sessionId: id)] != info {
                chat.composerInfo[.session(sessionId: id)] = info
            }
        }
        if now - chat.usageReadAt >= Self.usageInterval {
            chat.usageReadAt = now
            let usage = await chatModel.usage()
            let missing = usage == nil ? await chatModel.usageMissingLabel() : nil
            if chat.usage != usage { chat.usage = usage }
            if chat.usageMissing != missing { chat.usageMissing = missing }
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
        for id in chat.uncached(recent).prefix(Self.readAheadPerRound) {
            guard !Task.isCancelled else { return }
            guard let messages = await chatModel.conversationMessages(id, limit: UInt32(ChatState.messagePage)) else {
                continue
            }
            chat.cache(messages: messages, for: id)
            let details = ChatState.Details(
                model: await chatModel.conversationModel(id),
                links: await chatModel.conversationLinks(id),
                composerInfo: await chatModel.composerInfo(.session(sessionId: id))
            )
            chat.keep(details, for: id)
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
            if chatModel?.hostedSessionsEnabled == true, chat.launchPlace == .mirador {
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
        let items = chat.attachments[key] ?? []
        return (items.filter { $0.kind == .mention }.map(\.path), items.filter { $0.kind != .mention }.map(\.path))
    }

    /// ↩ on a new conversation: Cursor opens in the project (or the scratch folder of « Sans
    /// workspace ») with the request pre-filled (its files as `@path`); the user sends it there.
    /// The chat waits for its session, then shows it.
    private func launch() {
        let text = state.trimmedCommand
        let key = ChatState.newDraftKey
        let (mentions, files) = parts(of: key)
        let noWorkspace = state.picksNoWorkspace
        let workspace = state.selectedWorkspace
        guard !text.isEmpty || !mentions.isEmpty || !files.isEmpty,
              noWorkspace || workspace != nil, !state.isLaunching
        else { return }
        let target: ChatTarget = workspace.map { .workspace(workspaceId: $0) } ?? .scratch
        let suggested = state.suggestion?.chosen
        let scratch = noWorkspace ? model.oneOffSettings() : nil
        state.isLaunching = true
        Task {
            var request = text
            if let chatModel, !mentions.isEmpty || !files.isEmpty {
                switch await chatModel.composeMessage(
                    target, text: text, mentions: mentions, attachments: files)
                {
                case .success(let composed): request = composed
                case .failure(let error):
                    state.isLaunching = false
                    chat.composeErrors[key] = error.message
                    return
                }
            }
            let shown = workspace.flatMap { id in model.workspaces.first { $0.id == id } }
            chat.launched = LaunchedRequest(
                text: request,
                workspaceId: workspace,
                workspaceName: shown?.name ?? (noWorkspace ? tr("Sans workspace") : ""),
                folder: scratch?.scratchFolder,
                editorName: shown?.launchEditorName ?? scratch?.editorName ?? "Cursor",
                at: Self.now(),
                knownSessions: Set(chat.conversations.map(\.sessionId))
            )
            chat.select(.launched)
            let attachments = chat.attachments[key]
            chat.attachments[key] = nil
            state.resetCommand()
            if let workspace {
                await model.launch(request, in: workspace, suggested: suggested)
            } else {
                await model.launchWithoutWorkspace(request)
            }
            state.isLaunching = false
            if model.lastError == nil {
                state.show(WindowToast(message: tr("Cursor s’ouvre avec la demande pré-remplie, prête à être envoyée.")), for: 6)
            } else {
                // Cursor did not open (the toast says why): the request goes back to the composer.
                chat.launched = nil
                chat.select(.new)
                state.commandText = text
                if let workspace { state.pickedWorkspace = workspace } else { state.picksNoWorkspace = true }
                chat.attachments[key] = attachments
            }
        }
    }

    /// ↩ on a new conversation, « Lancer dans Mirador »: the core starts Claude Code in the
    /// project (or the scratch folder) with the request as its first message, in a terminal it
    /// owns; the chat shows the session at once. On failure the request stays in the composer.
    private func launchInMirador() {
        let text = state.trimmedCommand
        let key = ChatState.newDraftKey
        let (mentions, files) = parts(of: key)
        let noWorkspace = state.picksNoWorkspace
        let workspace = state.selectedWorkspace
        guard let chatModel, !text.isEmpty || !mentions.isEmpty || !files.isEmpty,
              noWorkspace || workspace != nil, !state.isLaunching
        else { return }
        let target: ChatTarget = noWorkspace ? .scratch : workspace.map { .workspace(workspaceId: $0) } ?? .scratch
        let suggested = state.suggestion?.chosen
        state.isLaunching = true
        chat.composeErrors[key] = nil
        Task {
            var request = text
            if !mentions.isEmpty || !files.isEmpty {
                switch await chatModel.composeMessage(target, text: text, mentions: mentions, attachments: files) {
                case .success(let composed): request = composed
                case .failure(let error):
                    state.isLaunching = false
                    chat.composeErrors[key] = error.message
                    return
                }
            }
            switch await chatModel.launchHosted(target, text: request, suggested: suggested) {
            case .success(let id):
                chat.attachments[key] = nil
                state.resetCommand()
                state.isLaunching = false
                chat.hosted[id] = await chatModel.hostedSession(id)
                chat.select(.session(id))
                await read()
            case .failure(let error):
                state.isLaunching = false
                chat.composeErrors[key] = error.message
            }
        }
    }

    /// ↩ on a session Mirador runs: put together by the core (files as `@path`), then written
    /// into its terminal (pasted, then Enter). Works with « Message de suivi » off: nothing is
    /// pasted into another app.
    private func sendToHosted(_ id: String) {
        guard let chatModel, !chat.hostedSending.contains(id) else { return }
        let text = (chat.drafts[id] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let (mentions, files) = parts(of: id)
        guard !text.isEmpty || !mentions.isEmpty || !files.isEmpty else { return }
        chat.composeErrors[id] = nil
        chat.hostedSending.insert(id)
        Task {
            defer { chat.hostedSending.remove(id) }
            var message = text
            if !mentions.isEmpty || !files.isEmpty {
                switch await chatModel.composeMessage(
                    .session(sessionId: id), text: text, mentions: mentions, attachments: files)
                {
                case .success(let composed): message = composed
                case .failure(let error):
                    chat.composeErrors[id] = error.message
                    return
                }
            }
            if let failure = await chatModel.sendToHosted(message, toSession: id) {
                chat.composeErrors[id] = failure
            } else {
                chat.drafts[id] = ""
                chat.attachments[id] = nil
                chat.replySuggestions[id] = nil
            }
            await read()
        }
    }

    /// ↩ on a conversation open in Cursor, with « Message de suivi » on: put together by the
    /// core (files as `@path`), pasted into it, then sent there (FollowUpSender checks every
    /// step).
    private func sendFollowUp(_ id: String) {
        guard let chatModel, chatModel.followUpEnabled, chatModel.followUpSendingSession == nil else { return }
        let text = (chat.drafts[id] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let (mentions, files) = parts(of: id)
        guard !text.isEmpty || !mentions.isEmpty || !files.isEmpty else { return }
        chat.outcomes[id] = nil
        chat.composeErrors[id] = nil
        Task {
            var message = text
            if !mentions.isEmpty || !files.isEmpty {
                switch await chatModel.composeMessage(
                    .session(sessionId: id), text: text, mentions: mentions, attachments: files)
                {
                case .success(let composed): message = composed
                case .failure(let error):
                    chat.composeErrors[id] = error.message
                    return
                }
            }
            let outcome = await chatModel.sendFollowUp(message, toSession: id)
            if outcome == .sent {
                chat.drafts[id] = ""
                chat.attachments[id] = nil
                chat.replySuggestions[id] = nil
            }
            chat.outcomes[id] = outcome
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

/// Échap closes the chat wherever the keyboard focus is in its window (a conversation row, the
/// thread), except while an input method is composing text: then Échap is the input method's.
private struct EscapeToClose: NSViewRepresentable {
    let onEscape: () -> Void

    func makeNSView(context: Context) -> NSView {
        let view = MonitorView()
        view.onEscape = onEscape
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        (nsView as? MonitorView)?.onEscape = onEscape
    }

    private final class MonitorView: NSView {
        var onEscape: (() -> Void)?
        private var monitor: Any?

        /// The Escape key.
        private static let escapeKeyCode: UInt16 = 53

        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            if let monitor {
                NSEvent.removeMonitor(monitor)
                self.monitor = nil
            }
            guard window != nil else { return }
            monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                guard let self, let window = self.window, event.window === window,
                      event.keyCode == Self.escapeKeyCode,
                      event.modifierFlags.intersection(.deviceIndependentFlagsMask).subtracting(.function).isEmpty
                else { return event }
                if let text = window.firstResponder as? NSTextView, text.hasMarkedText() { return event }
                self.onEscape?()
                return nil
            }
        }

        override func hitTest(_ point: NSPoint) -> NSView? { nil }
    }
}
