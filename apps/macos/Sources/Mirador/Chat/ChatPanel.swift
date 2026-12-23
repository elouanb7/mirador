import MiradorCore
import SwiftUI

/// What the bottom of the chat offers for the selection.
enum ChatComposerMode: Equatable {
    /// A request for a new session: the composer, the project, ↩ opens Cursor pre-filled.
    case newConversation(ChatProjectPick)
    /// A session open in Cursor, with « Message de suivi » on: the composer sends into it.
    case followUp(isSending: Bool, outcome: FollowUpSender.Outcome?)
    /// A session open in Cursor, with « Message de suivi » off: where to turn it on.
    case followUpOff
    /// A session run in a terminal: read only.
    case terminal
    /// A session of another tool (« Codex »): Mirador shows it, nothing goes back to it.
    case readOnly(agent: String)
    /// A launched request waits in Cursor: nothing to type here.
    case launched
    /// A session Mirador runs (« Sessions sans éditeur »): the composer writes into its
    /// terminal, « Interrompre » and « Arrêter » under it; once stopped, « Reprendre dans
    /// Cursor ».
    case hosted(ChatHostedState)
}

/// What the chat's buttons and keys do (all after a click or a key: nothing on its own).
struct ChatActions {
    var select: (ChatSelection) -> Void = { _ in }
    /// ↩ or the send button: launch the new conversation, or send the follow-up.
    var submit: () -> Void = {}
    var pick: (Int64) -> Void = { _ in }
    /// « Sans workspace » in the project row.
    var pickNoWorkspace: () -> Void = {}
    var openInCursor: (String) -> Void = { _ in }
    var openSettings: () -> Void = {}
    /// Réglages › Intégrations, where « Connecter Claude Code » installs the status line.
    var openIntegrations: () -> Void = {}
    var close: () -> Void = {}
    /// « Détacher » and « Réintégrer »: its own window, or over the main one.
    var detach: () -> Void = {}
    var reattach: () -> Void = {}
    /// « Toujours au premier plan ».
    var togglePinOnTop: () -> Void = {}
    /// The conversations in a menu, in a narrow window.
    var showList: (Bool) -> Void = { _ in }
    /// A detached window's tabs.
    var tabs = ChatTabActions()
    /// The search and the bookmarks of the list, and where its rows can open.
    var list = ChatListActions()
    /// The panels of a narrow window, once something was picked in them.
    var closeSidePanels: () -> Void = {}
    /// « Images et liens »: open or fold the panel, filter it, go to a link's message.
    var toggleLinks: () -> Void = {}
    var filterLinks: (ChatLinkFilter) -> Void = { _ in }
    var jump: (ChatLinkView) -> Void = { _ in }
    /// « Modifications »: open or close the panel, go to a file's latest change.
    var toggleChanges: () -> Void = {}
    /// « Agents et tâches »: open or close the panel.
    var toggleTasks: () -> Void = {}
    var showChange: (ChangedFileView) -> Void = { _ in }
    var toggleFocusView: () -> Void = {}
    /// « Terminal »: opens or folds the drawer of the conversation.
    var toggleTerminal: () -> Void = {}
    /// « Rechercher dans la conversation ».
    var find = ChatFindActions()
    var composer = ChatComposerActions()
    /// The list of « Lancer »: Mirador (the default), for this conversation.
    var chooseLaunchPlace: (ChatLaunchPlace) -> Void = { _ in }
    /// The list of « Lancer »: this editor, for this conversation.
    var chooseLaunchEditor: (EditorView) -> Void = { _ in }
    /// « Dans le projet » or « Dans une copie isolée » (« Lancer »'s list, the line under the field).
    var chooseFolder: (ChatFolderChoice) -> Void = { _ in }
    /// « Autorisations »: the permission mode of the session to start; nil: Claude Code's setting.
    var chooseMode: (PermissionModeKind?) -> Void = { _ in }
    /// « Réglage du projet » (false) or « Réglage personnel » (true) of a repository's copies.
    var openCopySettings: (String, Bool) -> Void = { _, _ in }
    /// The buttons of a request waiting for its copy.
    var copyLaunch = ChatCopyLaunchActions()
    /// A session Mirador runs: « Interrompre », « Arrêter », « Reprendre dans Cursor », the
    /// buttons of its terminal's dialog.
    var hosted = ChatHostedActions()
}

/// The chat in a window of its own (ChatWindows): what its header and its tab bar show.
struct ChatWindowStyle: Equatable {
    var isPinnedOnTop = true
    var isListShown = false
    /// None: no tab bar (a conversation alone, in the only detached window).
    var tabs: [ChatTabItem] = []
    /// The other detached windows: « Regrouper les fenêtres », « Déplacer dans l’autre fenêtre ».
    var otherWindows: [ChatWindowChoice] = []
}

/// The ⌘K chat (`Chat.tpl`): the conversations on the left (those waiting first), the selected
/// one on the right with its header, its thread and the composer, and « Images et liens »
/// beside the thread when open. Every conversation is a Claude Code session: Mirador shows it
/// and hands the user's messages to the editor.
struct ChatPanel: View {
    let conversations: [ConversationView]
    let hasLoadedConversations: Bool
    let selection: ChatSelection
    /// The selected conversation, when `selection` is one.
    let selected: ConversationView?
    let launched: LaunchedRequest?
    let messages: [ChatMessageView]
    /// The conversation `messages` are of: the one shown before, while the selected one is
    /// read for the first time.
    var messagesSession: String? = nil
    let isLoadingMessages: Bool
    let usage: UsageView?
    /// Why there is no usage, in the core's words.
    var usageMissing: String? = nil
    /// « Opus 5.5 · effort très élevé », for the selected conversation.
    var modelLabel: String? = nil
    /// The selected conversation's tokens, read live by the core.
    var tokens: SessionTokensView? = nil
    /// « En cours » of the STATUS.md sections this session writes: the compact gauge, the
    /// steps on a click.
    var tasks: [TaskProgressView] = []
    /// The app the selected conversation runs in (« Cursor »).
    var opensIn: String = tr("l’éditeur")
    /// The editor a new request opens in: the chosen workspace's.
    var launchEditor: String = tr("l’éditeur")
    /// Older messages of the selected conversation may be left (scroll to the top for them).
    var canLoadOlder = false
    var isLoadingOlder = false
    var onLoadOlder: () -> Void = {}
    /// Milliseconds since 1970, for « il y a 5 min ».
    let now: Int64
    let composer: ChatComposerMode
    @Binding var draft: String
    let focusRequest: Int
    let actions: ChatActions
    /// « Images et liens » of the selected conversation, once read.
    var links: ConversationLinksView? = nil
    var isLinksPanelOpen = false
    var linkFilter: ChatLinkFilter = .all
    /// The files Claude changed in the selected conversation, once read.
    var changes: ConversationChangesView? = nil
    var isChangesPanelOpen = false
    /// « Agents et tâches »: the panel reads its own state, this view only whether it is open.
    var sidePanelTasks: ChatTasks? = nil
    /// What the selected conversation has at work; nil: nothing.
    var tasksAtWork: TasksAtWorkView? = nil
    /// « Rechercher dans la conversation », while its bar is open.
    var find: ChatFind? = nil
    /// « Vue concentrée »: the messages alone, the tools of a turn in one line.
    var isFocusView = false
    /// The user's message above or below, asked from the keyboard.
    var promptStep: ChatPromptStep? = nil
    var tools = ChatComposerTools()
    /// Why the last message could not be put together (a joined file gone…).
    var composeError: String? = nil
    var scrollRequest: ChatScrollRequest? = nil
    /// What the selected conversation waits for (a permission, a question): answered here, at
    /// the foot of the thread, as in Claude Code; the notch leaves it out meanwhile.
    var requests: [RequestView] = []
    var onRequest: (RequestView, RequestAction) -> Void = { _, _ in }
    /// « Réponse proposée » : in the empty follow-up field, in italics; Tab writes it.
    var replySuggestion: String? = nil
    /// « Dictée » in the composer (the microphone, ⇧⌘D).
    var dictation: DictationController? = nil
    /// A conversation whose title shows as a field (« Renommer… »), for the previews.
    var renamingSessionId: String? = nil
    /// « Continuer dans Mirador » is offered for the editor's conversations (Sessions sans
    /// éditeur on).
    var canContinueInMirador = false
    /// « Continuer dans Mirador » is under way for the selected conversation.
    var isContinuing = false
    /// The permission modes a session running in Mirador may change to, Claude Code's setting first.
    var permissionModes: [PermissionModeOption] = []
    /// In its own window: narrow, its title the window's, the conversations in a menu. Nil over
    /// the main window.
    var window: ChatWindowStyle? = nil
    /// The list's search and its bookmarks.
    var list = ChatListTools()

    /// The conversation « Continuer dans Mirador » asks about.
    @State private var confirmsContinue: String?
    /// The session « Reprendre dans … » asks about while Claude works in it.
    @State private var confirmsResume: String?

    static let listWidth: CGFloat = 288
    static let headerHeight: CGFloat = 56

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// Around the thread and the composer.
    private var gutter: CGFloat { window == nil ? Theme.Space.s8 : Theme.Space.s4 }

    /// From one conversation to another: the threads cross-fade, short, the new one rising a
    /// little, and the header's title fades in; at once with « Réduire les animations ».
    private var switchMotion: Animation? {
        reduceMotion ? nil : .easeOut(duration: 0.18)
    }

    /// The header's title and state: in with the thread, out at once.
    private var titleTransition: AnyTransition {
        guard let switchMotion else { return .identity }
        return .asymmetric(insertion: .opacity.animation(switchMotion), removal: .identity)
    }

    /// The thread's alone, its own animation with it: what happens inside the thread as it comes
    /// in (its scroll to the bottom) is not animated. Under the switch's animation, a thread read
    /// on the click was seen scrolling down to its bottom.
    private var threadTransition: AnyTransition {
        guard let switchMotion else { return .identity }
        return .asymmetric(insertion: .opacity.combined(with: .offset(y: 4)), removal: .opacity).animation(switchMotion)
    }

    /// The requests of the conversation, below its last message: the window's strip, without
    /// the session's figures (the header has them).
    private var requestArea: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            ForEach(requests, id: \.id) { request in
                WindowRequestCard(request: request, now: now) { action in
                    onRequest(request, action)
                }
                .transition(.opacity)
            }
            if let id = selection.sessionId, let hosted, let dialog = hosted.dialog {
                ChatTerminalDialogCard(
                    dialog: dialog,
                    callsign: selected.map { $0.callsign.isEmpty ? $0.workspaceName.uppercased() : $0.callsign } ?? "MIRADOR",
                    isBusy: hosted.isBusy,
                    onAnswer: { index in actions.hosted.answer(id, dialog.id, index) },
                    onStop: { actions.hosted.stop(id) }
                )
                .transition(.opacity)
            }
        }
        .frame(maxWidth: ChatThread.maxWidth)
        .frame(maxWidth: .infinity)
        .padding(.horizontal, gutter)
        .padding(.vertical, Theme.Space.s3)
    }

    var body: some View {
        Group {
            if let window { ownWindow(window) } else { overMainWindow }
        }
        .environment(\.chatGutter, gutter)
        .environment(\.chatSpeaker, speaker)
    }

    /// `isMenu`: under the title of a narrow window.
    private func conversationList(isMenu: Bool = false) -> some View {
        ChatConversationList(
            conversations: conversations,
            hasLoaded: hasLoadedConversations,
            selection: selection,
            launched: launched,
            usage: usage,
            usageMissing: usageMissing,
            now: now,
            onSelect: actions.select,
            onOpenIntegrations: actions.openIntegrations,
            tools: list,
            actions: actions.list,
            onNew: window == nil ? { actions.select(.new) } : actions.tabs.new,
            isMenu: isMenu,
            previewRenaming: renamingSessionId
        )
    }

    private var overMainWindow: some View {
        GeometryReader { proxy in
            HStack(spacing: 0) {
                conversationList()
                    .frame(width: Self.listWidth)
                    .background(Palette.sidebar)

                Rectangle()
                    .fill(Palette.line)
                    .frame(width: 1)

                VStack(spacing: 0) {
                    header
                    Rectangle().fill(Palette.line).frame(height: 1)
                    conversation(room: proxy.size.width - Self.listWidth - 1, sidePanelBeside: true)
                }
                .frame(maxWidth: .infinity)
                .background(Palette.paper)
                .modifier(confirmationAlerts)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous))
        .windowOverlay(radius: Theme.Radius.xl)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Conversations avec Claude"))
        .accessibilityAddTraits(.isModal)
        .onExitCommand(perform: actions.close)
    }

    /// The chat in its own window: the thread and the composer under a header that is also the
    /// window's title bar; the conversations beside them in a wide one.
    private func ownWindow(_ style: ChatWindowStyle) -> some View {
        GeometryReader { proxy in
            let showsList = proxy.size.width >= ChatWindowSize.withList
            let room = proxy.size.width - (showsList ? Self.listWidth + 1 : 0)
            HStack(spacing: 0) {
                if showsList {
                    conversationList()
                        .padding(.top, ChatWindowSize.buttonsHeight - Theme.Space.s4)
                        .frame(width: Self.listWidth)
                        .background(Palette.sidebar)
                    Rectangle().fill(Palette.line).frame(width: 1)
                }
                VStack(spacing: 0) {
                    ChatWindowHeader(
                        title: windowTitle,
                        subtitle: windowSubtitle,
                        state: selection.sessionId == nil ? nil : selected?.state,
                        tokens: selection.sessionId == nil ? nil : tokens,
                        style: style,
                        leading: showsList ? 20 : ChatWindowSize.buttonsWidth,
                        list: showsList ? nil : AnyView(conversationList(isMenu: true).frame(width: 320, height: 460)),
                        menu: hasWindowMenu ? AnyView(windowMenu) : nil,
                        actions: actions
                    )
                    Rectangle().fill(Palette.line).frame(height: 1)
                    if !style.tabs.isEmpty {
                        ChatTabBar(tabs: style.tabs, windows: style.otherWindows, actions: actions.tabs)
                    }
                    conversation(room: room, sidePanelBeside: room >= ChatWindowSize.withSidePanel)
                }
                .frame(maxWidth: .infinity)
                .background(Palette.paper)
                .environment(\.chatIsNarrow, room < ChatWindowSize.narrow)
                .modifier(confirmationAlerts)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Conversation avec \(speaker)"))
    }

    private var windowTitle: String {
        switch selection {
        case .session: selected?.title ?? tr("Conversation")
        case .new: tr("Nouvelle conversation")
        case .launched: launched?.text ?? tr("Nouvelle conversation")
        }
    }

    /// « ATE·PORTAIL · En cours ».
    private var windowSubtitle: String {
        switch selection {
        case .session:
            guard let selected else { return "" }
            let place = selected.callsign.isEmpty ? selected.workspaceName : selected.callsign
            return [place, selected.stateLabel].filter { !$0.isEmpty }.joined(separator: " · ")
        case .new:
            return launchesInMirador ? tr("dans Mirador, sans éditeur") : tr("dans \(launchEditor)")
        case .launched:
            return launched.map { launched in
                launched.copy == nil
                    ? tr("\(launched.workspaceName) · pré-remplie dans \(launched.editorName)")
                    : "\(launched.workspaceName) · \(launched.placeLabel)"
            } ?? ""
        }
    }

    /// What the wide header has as buttons, for a narrow one.
    @ViewBuilder
    private var windowMenu: some View {
        if let selected, selection.sessionId != nil {
            Button(tr("Rechercher dans la conversation"), action: actions.find.open)
            Toggle(tr("Vue concentrée"), isOn: Binding(get: { isFocusView }, set: { _ in actions.toggleFocusView() }))
            TerminalMenuItem(sessionId: selected.sessionId, action: actions.toggleTerminal)
            ChatBookmarkMenuItem(isBookmarked: list.isBookmarked(selected.sessionId)) {
                actions.list.setConversationBookmark(selected.sessionId, $0)
            }
            Divider()
            Button(tr("Images et liens"), action: actions.toggleLinks)
            if let changes, !changes.files.isEmpty {
                Button(tr("Modifications"), action: actions.toggleChanges)
            }
            if hasTasks {
                Button(TasksToggle.words(atWork: tasksAtWork), action: actions.toggleTasks)
            }
            Divider()
            if let hosted {
                if hosted.running {
                    Button(tr("Reprendre dans \(hosted.editorName)")) { resume(selected, hosted) }
                        .disabled(hosted.isBusy)
                }
            } else if selected.inEditor {
                Button(tr("Ouvrir dans \(opensIn)")) { actions.openInCursor(selected.sessionId) }
                if canContinueInMirador {
                    Button(tr("Continuer dans Mirador")) { confirmsContinue = selected.sessionId }
                        .disabled(isContinuing)
                }
            }
        }
        if let window, !window.otherWindows.isEmpty {
            Divider()
            if let tab = window.tabs.first(where: \.isSelected) {
                ChatTabMoveItems(
                    tab: tab.id, canLeave: window.tabs.count > 1, windows: window.otherWindows, move: actions.tabs.moveTo)
            }
            Button(tr("Regrouper les fenêtres en onglets"), action: actions.tabs.gather)
        }
    }

    /// « … » has something to offer.
    private var hasWindowMenu: Bool {
        (selected != nil && selection.sessionId != nil) || window?.otherWindows.isEmpty == false
    }

    /// Stopping the session here ends Claude's turn: asked first while it works.
    private func resume(_ selected: ConversationView, _ hosted: ChatHostedState) {
        if selected.state == .running {
            confirmsResume = selected.sessionId
        } else {
            actions.hosted.resume(selected.sessionId)
        }
    }

    /// The thread, what waits under it and the composer; « Images et liens », « Modifications » or
    /// « Agents et tâches » beside them, or over them when there is no room.
    private func conversation(room: CGFloat, sidePanelBeside: Bool) -> some View {
        // An agent's conversation or an output reads badly at the width of a list.
        let isReading = showsTasks && sidePanelTasks?.openedId != nil
        let sidePanelBeside = isReading ? room >= ChatWindowSize.withSidePanel : sidePanelBeside
        let width = isReading
            ? ChatPanelSize.readingWidth(in: room, isBeside: sidePanelBeside) : ChatPanelSize.linksWidth
        return HStack(spacing: 0) {
            VStack(spacing: 0) {
                ConversationAlerts(sessionId: selection.sessionId, gutter: gutter)
                // The conversation before and the new one overlap while they cross-fade.
                ZStack { main }
                    .environment(\.chatFocusView, isFocusView)
                    .environment(\.chatFindQuery, find?.trimmed ?? "")
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .overlay(alignment: .topTrailing) { findBar }
                    .chatProbeFrame("thread")
                    .modifier(GlidesBesidePanel(
                        panel: sidePanelBeside && showsSidePanel ? width + 1 : 0, room: room, gutter: gutter))
                if selection.sessionId != nil, !requests.isEmpty || hosted?.dialog != nil {
                    if window == nil {
                        requestArea
                    } else {
                        // Taller than a small window: it scrolls, its buttons always in reach.
                        FittingScroll { requestArea }
                    }
                }
                Rectangle().fill(Palette.line).frame(height: 1)
                composerArea
                    .frame(maxWidth: ChatThread.maxWidth)
                    .frame(maxWidth: .infinity)
                    .padding(.horizontal, gutter)
                    .padding(.top, Theme.Space.s3)
                    .padding(.bottom, Theme.Space.s4)
                    // The lists above the composer go over the thread.
                    .zIndex(1)
                TerminalDrawer(sessionId: selection.sessionId, onFold: actions.toggleTerminal)
            }
            if sidePanelBeside, showsSidePanel {
                // From the right edge as the thread narrows, in one move; out the same way.
                // « Modifications » and « Agents et tâches » take the place of « Images et liens ».
                sidePanel(width: width, closesOnPick: false)
                    .background(Palette.paper)
                    .chatProbeFrame("links")
                    .transition(.move(edge: .trailing))
                    // Leaving, it uncovers the thread, already at its width.
                    .zIndex(1)
            }
        }
        .overlay(alignment: .trailing) {
            if !sidePanelBeside, showsSidePanel {
                ZStack(alignment: .trailing) {
                    Color.black.opacity(0.12)
                        .contentShape(Rectangle())
                        .onTapGesture(perform: actions.closeSidePanels)
                        .accessibilityHidden(true)
                        .transition(.opacity)
                    sidePanel(width: width, closesOnPick: true)
                        .background(Palette.paper)
                        .transition(.move(edge: .trailing))
                        // Over the veil as they leave too.
                        .zIndex(1)
                }
            }
        }
        .clipped()
        // On its button only: from a new request to a conversation, the panel comes with
        // the conversation, the thread coming in not carried by this move.
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: isLinksPanelOpen)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: isChangesPanelOpen)
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: sidePanelTasks?.isOpen)
        // Wider for what a click opened in it.
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: sidePanelTasks?.turns)
    }

    private var showsSidePanel: Bool { showsTasks || shownChanges != nil || showsLinks }

    /// `width`: « Agents et tâches »'s, the others are lists. `closesOnPick`: it covers the thread
    /// it leads to.
    private func sidePanel(width: CGFloat, closesOnPick: Bool) -> some View {
        HStack(spacing: 0) {
            Rectangle().fill(Palette.line).frame(width: 1)
            if showsTasks, let sidePanelTasks {
                ChatTasksPanel(tasks: sidePanelTasks, width: width, now: now, onClose: actions.toggleTasks)
            } else if let shownChanges {
                ChatChangesPanel(
                    changes: shownChanges,
                    onSelect: { file in
                        actions.showChange(file)
                        if closesOnPick { actions.closeSidePanels() }
                    },
                    onClose: actions.toggleChanges
                )
            } else {
                ChatLinksPanel(
                    links: links,
                    filter: linkFilter,
                    onFilter: actions.filterLinks,
                    onSelect: { link in
                        actions.jump(link)
                        if closesOnPick { actions.closeSidePanels() }
                    },
                    onClose: actions.toggleLinks
                )
            }
        }
    }

    /// The panel sits beside a conversation, never beside a new request.
    private var showsLinks: Bool {
        isLinksPanelOpen && selection.sessionId != nil
    }

    private var showsTasks: Bool {
        sidePanelTasks?.isOpen == true && selection.sessionId != nil
    }

    /// The conversation has agents or background tasks, ended ones included.
    private var hasTasks: Bool {
        tasksAtWork != nil || sidePanelTasks?.hasSome == true
    }

    /// The changes to list: the conversation has some and the panel is open.
    private var shownChanges: ConversationChangesView? {
        guard isChangesPanelOpen, selection.sessionId != nil, let changes, !changes.files.isEmpty else { return nil }
        return changes
    }

    private var findBar: some View {
        ZStack {
            if let find, selection.sessionId != nil {
                ChatFindBar(find: find, actions: actions.find)
                    .padding(.top, Theme.Space.s2)
                    .padding(.trailing, window == nil ? Theme.Space.s4 : Theme.Space.s2)
                    .transition(.opacity)
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.12), value: find == nil)
    }

    /// The selected session, when Mirador runs it or ran it.
    private var hosted: ChatHostedState? {
        if case .hosted(let state) = composer { return state }
        return nil
    }

    /// The new conversation starts in Mirador (Sessions sans éditeur).
    private var launchesInMirador: Bool {
        if case .newConversation(let pick) = composer { return pick.launchesInMirador }
        return false
    }

    // MARK: Header

    /// What gives way in a header too narrow for its buttons.
    private enum HeaderFold {
        case none
        /// The buttons after the panels' go in « … », as in a window of its own.
        case icons
        /// The panels' too, but for what is at work.
        case panels
    }

    /// Folded only when the title at its shortest and the buttons without words do not fit: wider
    /// than its room, the row would take the whole conversation out of the panel with it.
    private var header: some View {
        ViewThatFits(in: .horizontal) {
            FitsAtNarrowest { headerRow(folding: .none) }
            FitsAtNarrowest { headerRow(folding: .icons) }
            headerRow(folding: .panels)
        }
        .frame(height: Self.headerHeight)
        .chatProbeFrame("header")
    }

    private func headerRow(folding fold: HeaderFold) -> some View {
        HStack(alignment: .center, spacing: Theme.Space.s3) {
            // Another conversation: its title and state come in with the thread, fading in where
            // they stand; the ones before leave at once (side by side, the two would push each
            // other; stacked, they would share the room as one and the title gave way first).
            Group { headerTitle }
                .id(selection)
                .transition(titleTransition)

            Spacer(minLength: Theme.Space.s2)

            if let selected, selection.sessionId != nil {
                if fold == .none {
                    // Everything when there is room; then the tokens shorten (« 1,2 M »), then the
                    // buttons' words go. The tokens never do.
                    ViewThatFits(in: .horizontal) {
                        headerActions(selected, shortensTokens: false, isCompact: false)
                        headerActions(selected, shortensTokens: true, isCompact: false)
                        headerActions(selected, shortensTokens: true, isCompact: true)
                    }
                } else {
                    headerActions(selected, shortensTokens: true, isCompact: true, folding: fold)
                }
            }

            ChatIconButton(
                label: tr("Détacher : la conversation dans sa propre fenêtre"), systemImage: "pip.enter",
                action: actions.detach
            )

            ToolbarIconButton(label: tr("Fermer (Échap)"), radius: 8, action: actions.close) {
                Image(systemName: "xmark")
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(Palette.ink2)
            }
        }
        .padding(.leading, 20)
        .padding(.trailing, Theme.Space.s4)
        .frame(height: Self.headerHeight)
    }

    /// The selection's title, its state and its task.
    @ViewBuilder
    private var headerTitle: some View {
        switch selection {
        case .session:
            if let selected {
                if !selected.callsign.isEmpty {
                    CallsignChip(text: selected.callsign, isWaiting: selected.state == .waiting)
                }
                title(selected.title)
                // The model when there is room and the composer does not show it.
                ViewThatFits(in: .horizontal) {
                    stateLine(selected, model: composer.showsModel ? nil : modelLabel)
                    stateLine(selected, model: nil)
                }
                if !tasks.isEmpty {
                    TaskProgressButton(tasks: tasks)
                }
            } else {
                title(tr("Conversation"))
            }
        case .new:
            title(tr("Nouvelle conversation"))
            if launchesInMirador {
                subtitle(tr("Session Claude Code dans Mirador, sans éditeur"))
            } else {
                subtitle(tr("Session Claude Code dans \(launchEditor), demande pré-remplie"))
            }
        case .launched:
            title(launched?.text ?? tr("Nouvelle conversation"))
            if let launched {
                subtitle(launched.copy == nil
                    ? tr("\(launched.workspaceName) · pré-remplie dans \(launched.editorName)")
                    : "\(launched.workspaceName) · \(launched.placeLabel)")
            }
        }
    }

    private func stateLine(_ selected: ConversationView, model: String?) -> some View {
        HStack(spacing: 6) {
            StateGlyph(state: selected.state, size: 11)
            Text(selected.stateLabel)
                .foregroundStyle(Palette.ink2)
            if let model {
                Text("· \(model)")
                    .foregroundStyle(Palette.ink3)
            }
            // Running in Mirador, the list under the field says it.
            if hosted?.running != true {
                if selected.mode == .fullAccess {
                    FullAccessMark()
                } else if !selected.modeLabel.isEmpty {
                    Text("· \(selected.modeLabel)")
                        .foregroundStyle(Palette.ink3)
                        .help(tr("Mode d’autorisation de la session"))
                }
            }
        }
        .font(.system(size: 12))
        .lineLimit(1)
        .fixedSize()
        .accessibilityElement(children: .combine)
    }

    private func headerActions(
        _ selected: ConversationView, shortensTokens: Bool, isCompact: Bool, folding fold: HeaderFold = .none
    ) -> some View {
        HStack(spacing: Theme.Space.s2) {
            if let tokens {
                ChatTokensButton(tokens: tokens, isShort: shortensTokens)
            }
            if fold != .panels, let changes, !changes.files.isEmpty {
                ChangesToggle(changes: changes, isOn: isChangesPanelOpen, action: actions.toggleChanges)
            }
            if hasTasks, fold != .panels || tasksAtWork != nil {
                TasksToggle(atWork: tasksAtWork, isOn: showsTasks, isCompact: isCompact, action: actions.toggleTasks)
            }
            if fold != .panels {
                LinksToggle(
                    count: links?.total, isOn: isLinksPanelOpen && shownChanges == nil && !showsTasks,
                    isCompact: isCompact, action: actions.toggleLinks
                )
            }
            if fold == .none {
                headerIcons(selected, isCompact: isCompact)
            } else {
                MoreActionsMenu { windowMenu }
            }
        }
        .fixedSize()
    }

    @ViewBuilder
    private func headerIcons(_ selected: ConversationView, isCompact: Bool) -> some View {
        HStack(spacing: 2) {
            ChatIconButton(
                label: tr("Rechercher dans la conversation (⌘F)"), systemImage: "magnifyingglass",
                isOn: find != nil, action: find == nil ? actions.find.open : actions.find.close
            )
            ChatIconButton(
                label: isFocusView
                    ? tr("Afficher aussi les outils (⌃⌥F)")
                    : tr("Vue concentrée : les messages, les outils repliés (⌃⌥F)"),
                systemImage: "text.alignleft", isOn: isFocusView, action: actions.toggleFocusView
            )
            TerminalToggle(sessionId: selected.sessionId, action: actions.toggleTerminal)
            let isBookmarked = list.isBookmarked(selected.sessionId)
            ChatIconButton(
                label: isBookmarked
                    ? tr("Retirer la conversation des signets (⌘D)")
                    : tr("Ajouter la conversation aux signets (⌘D)"),
                systemImage: isBookmarked ? "bookmark.fill" : "bookmark", isOn: isBookmarked
            ) { actions.list.setConversationBookmark(selected.sessionId, !isBookmarked) }
        }
        if let hosted {
            // The session leaves Mirador for the editor: stopped here first. Once stopped,
            // the button is in place of the composer.
            if hosted.running {
                HeaderFillButton(title: tr("Reprendre dans \(hosted.editorName)")) { resume(selected, hosted) }
                .disabled(hosted.isBusy)
                .help(tr("Arrêter la session dans Mirador, puis rouvrir la conversation dans \(hosted.editorName)"))
            }
        } else if selected.inEditor {
            if canContinueInMirador {
                HeaderFillButton(title: isContinuing ? tr("Passage dans Mirador…") : tr("Continuer dans Mirador")) {
                    confirmsContinue = selected.sessionId
                }
                .disabled(isContinuing)
                .help(tr("Poursuivre cette conversation dans Mirador, sans la fenêtre de \(opensIn)"))
            }
            if isCompact {
                ChatIconButton(label: tr("Ouvrir dans \(opensIn)"), systemImage: "arrow.up.forward.app") {
                    actions.openInCursor(selected.sessionId)
                }
            } else {
                HeaderFillButton(title: tr("Ouvrir dans \(opensIn)")) { actions.openInCursor(selected.sessionId) }
            }
        }
    }

    /// « Continuer dans Mirador » and « Reprendre dans … » while Claude works: what changes,
    /// before it does.
    private var confirmationAlerts: some ViewModifier {
        ConfirmationAlerts(
            confirmsContinue: $confirmsContinue,
            confirmsResume: $confirmsResume,
            opensIn: opensIn,
            resumeEditor: hosted?.editorName ?? opensIn,
            actions: actions.hosted
        )
    }

    private func title(_ text: String) -> some View {
        Text(text)
            .font(.system(size: 15, weight: .medium))
            .foregroundStyle(Palette.ink)
            .lineLimit(1)
            .truncationMode(.tail)
            .frame(minWidth: 96, alignment: .leading)
            .layoutPriority(1)
            .accessibilityAddTraits(.isHeader)
    }

    private func subtitle(_ text: String) -> some View {
        Text(text)
            .font(.system(size: 12))
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .truncationMode(.middle)
    }

    // MARK: Main

    @ViewBuilder
    private var main: some View {
        switch selection {
        case .new:
            ChatEmptyState(
                title: tr("Que doit faire Claude ?"),
                message: launchesInMirador
                    ? nil
                    : tr("La demande s’ouvre pré-remplie dans \(launchEditor) : l’envoi se fait là-bas."),
                showsMark: true
            )
        case .launched:
            if let launched {
                ChatThread(
                    sessionId: "launched",
                    messages: [ChatMessageView(id: "launched", role: .user, text: launched.text, detail: nil, at: launched.at)]
                )
            }
        case .session(let id):
            if !messages.isEmpty {
                // The previous conversation stays until the selected one is read: no blank
                // frame between the two; « Lecture… » covers it if the reading lasts.
                let shown = messagesSession ?? id
                ChatThread(
                    sessionId: shown, messages: messages,
                    canLoadOlder: canLoadOlder, isLoadingOlder: isLoadingOlder, onLoadOlder: onLoadOlder,
                    olderCount: olderCount,
                    runningLine: shown == id && selected?.state == .running ? tr("\(speaker) travaille…") : nil,
                    scrollRequest: scrollRequest, promptStep: promptStep, isFinding: find != nil, now: now
                )
                // One thread per conversation: each opens at its bottom, without scrolling there
                // (one scroll view for all of them left some away from their end).
                .id(shown)
                .transition(threadTransition)
                .overlay {
                    if isLoadingMessages {
                        ChatLoadingState(coversThread: true)
                            .id(id)
                    }
                }
            } else if isLoadingMessages {
                ChatLoadingState()
                    .id(id)
            } else {
                ChatEmptyState(
                    title: tr("Aucun message pour l’instant"),
                    message: tr("Les messages s’affichent ici dès que \(selected?.agentLabel ?? "Claude Code") les écrit."),
                    showsMark: false
                )
            }
        }
    }

    /// Who answers in the conversation selected.
    private var speaker: String { selected?.agentLabel ?? "Claude" }

    /// Messages above those read, from the count « Images et liens » keeps.
    private var olderCount: Int? {
        guard let links, links.complete else { return nil }
        let older = Int(clamping: links.messageCount) - messages.count
        return older > 0 ? older : nil
    }

    // MARK: Composer

    /// Échap in the field: the chat over the main window closes; its own window stays.
    private var escape: () -> Void { window == nil ? actions.close : {} }

    @ViewBuilder
    private var composerArea: some View {
        switch composer {
        case .newConversation(let pick):
            VStack(alignment: .leading, spacing: 10) {
                ChatComposerCard(
                    text: $draft,
                    placeholder: tr("Que doit faire Claude ? @ pour un fichier, / pour une commande"),
                    focusRequest: focusRequest,
                    isEditable: !pick.isLaunching,
                    tools: tools,
                    actions: actions.composer,
                    dictation: dictation,
                    accessory: AnyView(ChatProjectChip(
                        pick: pick, onPick: actions.pick, onPickNoWorkspace: actions.pickNoWorkspace
                    )),
                    onSubmit: actions.submit,
                    onEscape: escape
                ) {
                    ChatLaunchButton(
                        place: pick.launchPlace,
                        editorName: launchEditor,
                        help: launchHelp(pick),
                        isEnabled: canLaunch(pick),
                        isSending: pick.isLaunching,
                        pick: pick,
                        onChooseMirador: { actions.chooseLaunchPlace(.mirador) },
                        onChooseEditor: actions.chooseLaunchEditor,
                        onChooseFolder: actions.chooseFolder,
                        onChooseMode: actions.chooseMode,
                        action: actions.submit
                    )
                }
                if let folder = pick.folder, folder.isIsolated {
                    ChatCopyLine(
                        pick: folder, projectName: pick.current?.name ?? "", onChoose: actions.chooseFolder,
                        onOpenSettings: actions.openCopySettings)
                        .padding(.horizontal, 4)
                }
                if let mode = pick.pickedMode {
                    ChatModeLine(
                        option: mode, isInCopy: pick.folder?.isIsolated == true,
                        onReset: { actions.chooseMode(nil) })
                        .padding(.horizontal, 4)
                }
                if tools.issue != nil, let missing = tools.missingIssueTools {
                    LinearToolsLine(tools: missing)
                        .padding(.horizontal, 4)
                }
                if let issue = dictation?.issue {
                    DictationIssueLine(issue: issue, onAction: actions.composer.openDictationIssue)
                }
                if let composeError {
                    ComposeErrorLine(text: composeError)
                }
            }

        case .followUp(let isSending, let outcome):
            VStack(alignment: .leading, spacing: 8) {
                ChatComposerCard(
                    text: $draft,
                    placeholder: tr("Message de suivi, @ pour un fichier, / pour une commande"),
                    suggestion: replySuggestion,
                    focusRequest: focusRequest,
                    isEditable: !isSending,
                    tools: tools,
                    actions: actions.composer,
                    dictation: dictation,
                    onSubmit: actions.submit,
                    onEscape: escape
                ) {
                    ChatSendButton(
                        help: tr("Envoyer dans la conversation ouverte dans \(opensIn) (↩)"),
                        isEnabled: hasContent,
                        isSending: isSending,
                        action: actions.submit
                    )
                }
                if let issue = dictation?.issue {
                    DictationIssueLine(issue: issue, onAction: actions.composer.openDictationIssue)
                }
                if let composeError {
                    ComposeErrorLine(text: composeError)
                } else if let outcome {
                    OutcomeLine(outcome: outcome)
                        .padding(.horizontal, 4)
                }
            }

        case .followUpOff:
            HStack(alignment: .center, spacing: Theme.Space.s3) {
                Image(systemName: "info.circle")
                    .symbolRenderingMode(.hierarchical)
                    .foregroundStyle(Palette.ink3)
                    .accessibilityHidden(true)
                Text(tr("L’envoi dans une session ouverte passe par Réglages › Éditeurs › Message de suivi depuis Mirador."))
                    .font(.calloutText)
                    .lineSpacing(Theme.LineSpacing.small)
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Button(tr("Réglages"), action: actions.openSettings)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .fixedSize()
            }
            .padding(.vertical, 4)

        case .terminal:
            ChatInfoLine(
                systemImage: "terminal",
                text: tr("Session lancée dans un terminal : lecture seule depuis Mirador.")
            )

        case .readOnly(let agent):
            ChatInfoLine(systemImage: "eye", text: tr("Session \(agent) : lecture seule depuis Mirador."))

        case .hosted(let hosted):
            if let id = selection.sessionId, hosted.running {
                VStack(alignment: .leading, spacing: 8) {
                    ChatComposerCard(
                        text: $draft,
                        placeholder: hosted.dialog == nil
                            ? tr("Message à Claude, @ pour un fichier, / pour une commande")
                            : tr("Claude Code attend d’abord un choix, ci-dessus"),
                        suggestion: hosted.dialog == nil ? replySuggestion : nil,
                        focusRequest: focusRequest,
                        isEditable: !hosted.isSending,
                        tools: tools,
                        actions: actions.composer,
                        onSubmit: actions.submit,
                        onEscape: escape
                    ) {
                        ChatSendButton(
                            help: tr("Écrire dans la session lancée dans Mirador (↩)"),
                            isEnabled: hasContent && hosted.dialog == nil,
                            isSending: hosted.isSending,
                            action: actions.submit
                        )
                    }
                    ChatHostedControls(
                        state: hosted,
                        mode: hostedMode(id, hosted),
                        onInterrupt: { actions.hosted.interrupt(id) },
                        onStop: { actions.hosted.stop(id) }
                    )
                    if let composeError {
                        ComposeErrorLine(text: composeError)
                    }
                }
            } else if let id = selection.sessionId {
                ChatHostedStopped(
                    state: hosted,
                    onContinue: canContinueInMirador ? { actions.hosted.continueHere(id) } : nil,
                    onResume: { actions.hosted.resume(id) }
                )
            }

        case .launched:
            if let copy = launched?.copy {
                ChatCopyLaunchLine(copy: copy, actions: actions.copyLaunch)
            } else {
                HStack(spacing: Theme.Space.s2) {
                    BusyIndicator()
                    Text(tr("La conversation s’affiche ici dès l’envoi de la demande depuis \(launched?.editorName ?? tr("l’éditeur"))."))
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(.vertical, 6)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    /// The mode of the session running here, and the list that changes it.
    private func hostedMode(_ id: String, _ hosted: ChatHostedState) -> HostedModeMenu? {
        guard let selected, !permissionModes.isEmpty else { return nil }
        return HostedModeMenu(
            mode: selected.mode, label: selected.modeLabel, options: permissionModes,
            isWorking: selected.state == .running,
            isLocked: selected.state == .waiting || hosted.dialog != nil,
            onChoose: { actions.hosted.changeMode(id, $0) })
    }

    /// Text, or files going with the message.
    private var hasContent: Bool {
        !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !tools.attachments.isEmpty
    }

    /// What ↩ does, on « Lancer »: where Claude Code starts, and with what.
    private func launchHelp(_ pick: ChatProjectPick) -> String {
        let folder = pick.isNoWorkspace
            ? pick.noWorkspaceFolder ?? tr("le dossier libre")
            : pick.folder?.isIsolated == true ? tr("une copie de ce projet") : tr("ce projet")
        return pick.launchesInMirador
            ? tr("Claude Code démarre dans \(folder), sans éditeur, la demande pour premier message (↩)")
            : tr("\(launchEditor) s’ouvre dans \(folder), avec la demande pré-remplie (↩)")
    }

    private func canLaunch(_ pick: ChatProjectPick) -> Bool {
        (pick.selected != nil || pick.isNoWorkspace) && !pick.isLaunching && hasContent
            && pick.folder?.isReady != false
    }
}

extension ChatComposerMode {
    /// The composer's toolbar shows the model and the effort.
    var showsModel: Bool {
        switch self {
        case .newConversation, .followUp: true
        case .hosted(let state): state.running
        case .followUpOff, .terminal, .readOnly, .launched: false
        }
    }
}

// MARK: - Header pieces

/// « 1,2 M tokens », dotted: a click shows the context and what they would cost by the API.
struct ChatTokensButton: View {
    let tokens: SessionTokensView
    /// « 1,2 M » alone.
    var isShort = false
    @State private var isShowingCost = false
    @State private var isHovered = false

    var body: some View {
        Button { isShowingCost.toggle() } label: {
            Text(isShort && !tokens.totalShort.isEmpty ? tokens.totalShort : text)
                .font(.system(size: 12))
                .monospacedDigit()
                .foregroundStyle(Palette.ink2)
                .underline(pattern: .dot, color: Palette.ink3)
                .lineLimit(1)
                .padding(.horizontal, isShort ? 6 : 10)
                .settlesSmallText()
                .frame(height: 28)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(isHovered ? Palette.controlFill : .clear)
                )
                .contentShape(Rectangle())
                .fixedSize()
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(help)
        .accessibilityLabel("\(text). \(help)")
        .popover(isPresented: $isShowingCost, arrowEdge: .bottom) {
            TokenCostDetail(tokens: tokens)
        }
    }

    private var text: String { tokens.totalLabel }

    private var help: String {
        let words = tokens.contextLabel.map { tr("\($0.prefix(1).uppercased() + $0.dropFirst()) · équivalent en coût d’API") }
            ?? tr("Équivalent en coût d’API")
        return isShort ? "\(text) · \(words)" : words
    }
}

/// « +2,8 k −217 »: the lines Claude added and removed; a click lists the files.
private struct ChangesToggle: View {
    let changes: ConversationChangesView
    let isOn: Bool
    let action: () -> Void

    @Environment(\.chatSpeaker) private var speaker
    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Group {
                if changes.addedLabel.isEmpty, changes.removedLabel.isEmpty {
                    Text(files)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink)
                } else {
                    ChangeCounts(added: changes.addedLabel, removed: changes.removedLabel)
                }
            }
            .padding(.horizontal, 10)
            .settlesSmallText()
            .frame(height: 28)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(isOn || isHovered ? Palette.controlFillHover : Palette.controlFill)
            )
            .contentShape(Rectangle())
            .fixedSize()
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(isOn ? tr("Fermer les modifications") : tr("Fichiers modifiés par \(speaker) dans cette conversation"))
        .accessibilityLabel(tr("Modifications"))
        .accessibilityValue("\(files), \(changes.addedLabel) \(changes.removedLabel)")
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }

    private var files: String {
        let count = changes.files.count
        return tr(count, one: "\(count) fichier", other: "\(count) fichiers")
    }
}

/// « Images et liens 7 »: opens or folds the panel beside the thread.
private struct LinksToggle: View {
    let count: UInt32?
    let isOn: Bool
    /// The icon and the count only.
    var isCompact = false
    let action: () -> Void

    @Environment(\.chatSpeaker) private var speaker

    var body: some View {
        SidePanelToggle(
            title: tr("Images et liens"), count: count, isOn: isOn, isCompact: isCompact,
            help: isOn ? tr("Replier « Images et liens »") : tr("Afficher les images et les liens que \(speaker) a montrés"),
            action: action
        ) {
            Image(systemName: "link")
                .font(.system(size: 12))
        }
        .accessibilityLabel(tr("Images et liens"))
        .accessibilityValue(count.map { "\($0)" } ?? "")
    }
}

/// Fits (`ViewThatFits`) as soon as its narrowest does, rather than at the width it would like.
private struct FitsAtNarrowest: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let row = subviews.first else { return .zero }
        return row.sizeThatFits(ProposedViewSize(width: proposal.width ?? 0, height: proposal.height))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }
}

/// « Agents et tâches 3 »: opens or folds the panel. While something is at work, its symbol is
/// the open ring of what runs, in the accent, its count with it. The ring does not turn: in the
/// window, only « Claude travaille » moves (charter, « Mouvement »).
private struct TasksToggle: View {
    /// What is at work; nil: nothing.
    let atWork: TasksAtWorkView?
    let isOn: Bool
    var isCompact = false
    let action: () -> Void

    var body: some View {
        SidePanelToggle(
            title: tr("Agents et tâches"), count: atWork?.total, countInk: Palette.run, isOn: isOn,
            isCompact: isCompact, help: Self.words(atWork: atWork), action: action
        ) {
            if atWork != nil {
                StateGlyph(state: .running, size: 12)
            } else {
                Image(systemName: "square.stack")
                    .font(.system(size: 12))
            }
        }
        .accessibilityLabel(tr("Agents et tâches"))
        .accessibilityValue(atWork?.label ?? "")
    }

    /// « Agents et tâches : 3 agents, 1 commande ».
    static func words(atWork: TasksAtWorkView?) -> String {
        guard let atWork, !atWork.label.isEmpty else { return tr("Agents et tâches") }
        return tr("Agents et tâches : \(atWork.label)")
    }
}

/// A button of the header that opens or folds a panel beside the thread: a symbol, its title when
/// there is room, a count.
private struct SidePanelToggle<Symbol: View>: View {
    let title: String
    let count: UInt32?
    var countInk = Palette.ink3
    let isOn: Bool
    var isCompact = false
    let help: String
    let action: () -> Void
    @ViewBuilder let symbol: Symbol

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                symbol
                if !isCompact {
                    Text(title)
                }
                if let count {
                    Text("\(count)")
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(countInk)
                }
            }
            .font(.system(size: 12))
            .foregroundStyle(Palette.ink)
            .padding(.horizontal, 10)
            .settlesSmallText()
            .frame(height: 28)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(isOn || isHovered ? Palette.controlFillHover : Palette.controlFill)
            )
            .contentShape(Rectangle())
            .fixedSize()
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(help)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// « Ouvrir dans Cursor », on `fill`.
/// The questions asked before the conversation moves: « Continuer dans Mirador » (the editor's
/// tab stops), « Reprendre dans … » while Claude works (its turn ends).
private struct ConfirmationAlerts: ViewModifier {
    @Binding var confirmsContinue: String?
    @Binding var confirmsResume: String?
    /// The editor the conversation is in (« Cursor »).
    let opensIn: String
    /// The editor « Reprendre dans … » opens.
    let resumeEditor: String
    let actions: ChatHostedActions

    func body(content: Content) -> some View {
        content
            .alert(
                tr("Continuer dans Mirador ?"),
                isPresented: Binding(get: { confirmsContinue != nil }, set: { if !$0 { confirmsContinue = nil } })
            ) {
                Button(tr("Continuer dans Mirador")) {
                    if let id = confirmsContinue { actions.continueHere(id) }
                    confirmsContinue = nil
                }
                .keyboardShortcut(.defaultAction)
                Button(tr("Annuler"), role: .cancel) { confirmsContinue = nil }
            } message: {
                Text(tr("Claude Code s’arrête dans l’onglet de \(opensIn) et reprend la même conversation ici, où elle se suit et se poursuit. « Reprendre dans \(opensIn) » la lui rend. Elle continue quand Mirador quitte."))
            }
            .alert(
                tr("Reprendre dans \(resumeEditor) maintenant ?"),
                isPresented: Binding(get: { confirmsResume != nil }, set: { if !$0 { confirmsResume = nil } })
            ) {
                Button(tr("Interrompre et reprendre"), role: .destructive) {
                    if let id = confirmsResume { actions.resume(id) }
                    confirmsResume = nil
                }
                Button(tr("Annuler"), role: .cancel) { confirmsResume = nil }
            } message: {
                Text(tr("Claude travaille encore : arrêter la session dans Mirador interrompt son tour. La conversation reprend ensuite dans \(resumeEditor)."))
            }
    }
}

private struct HeaderFillButton: View {
    let title: String
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .padding(.horizontal, 12)
                .settlesSmallText()
                .frame(height: 28)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(isHovered ? Palette.controlFillHover : Palette.controlFill)
                )
                .contentShape(Rectangle())
                .fixedSize()
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
    }
}

// MARK: - Conversation list

/// The left column: the search and « + », the conversations waiting for the user, the recent
/// ones (the launched request still waiting on top) or « Signets », and Claude's usage at the
/// bottom.
private struct ChatConversationList: View {
    let conversations: [ConversationView]
    let hasLoaded: Bool
    let selection: ChatSelection
    let launched: LaunchedRequest?
    let usage: UsageView?
    let usageMissing: String?
    let now: Int64
    let onSelect: (ChatSelection) -> Void
    let onOpenIntegrations: () -> Void
    var tools = ChatListTools()
    var actions = ChatListActions()
    /// « Nouvelle conversation »: in place of the one shown, or in a tab of its own.
    let onNew: () -> Void
    /// In the menu under a narrow window's title.
    var isMenu = false
    /// The previews' conversation in « Renommer… ».
    var previewRenaming: String? = nil

    @Environment(\.chatStaticRendering) private var isStatic
    /// The result ↑ and ↓ moved to; the first one until then.
    @State private var highlightedMatch: String?
    /// « Renommer… » and « Épingler » (core `session_names`, `pins`).
    @Environment(\.sessionNaming) private var naming
    @State private var renaming = SessionRenaming()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ChatListHead(
                tools: tools, actions: actions, takesKeyboard: isMenu, isNew: selection == .new, onNew: onNew,
                onMove: moveHighlight, onSubmit: openHighlighted
            )

            list
                .frame(maxHeight: .infinity, alignment: .top)

            if let usage, !usage.windows.isEmpty {
                ChatUsage(usage: usage)
            } else if let usageMissing {
                ChatUsageMissing(text: usageMissing, onOpenIntegrations: onOpenIntegrations)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 16)
        .onChange(of: tools.matches) { highlightedMatch = nil }
        .onChange(of: conversations.map(\.title)) {
            renaming.received(Dictionary(conversations.map { ($0.sessionId, $0.title) }) { first, _ in first })
        }
    }

    // MARK: Over the results

    /// The result ↩ opens.
    private var highlighted: ConversationMatch? {
        let matches = tools.orderedMatches
        return matches.first { $0.conversation.sessionId == highlightedMatch } ?? matches.first
    }

    private func moveHighlight(_ delta: Int) -> Bool {
        let matches = tools.orderedMatches
        guard !tools.showsBookmarks, let highlighted,
              let index = matches.firstIndex(where: { $0.conversation.sessionId == highlighted.conversation.sessionId })
        else { return false }
        highlightedMatch = matches[min(max(index + delta, 0), matches.count - 1)].conversation.sessionId
        return true
    }

    private func openHighlighted() {
        guard !tools.isSearching, !tools.showsBookmarks, let highlighted else { return }
        actions.openMatch(highlighted)
    }

    /// « Épinglées », first whatever their state (a waiting one shows it by its shape).
    private var pinned: [ConversationView] {
        conversations.filter(\.pinned)
    }

    private var waiting: [ConversationView] {
        conversations.filter { $0.state == .waiting && !$0.pinned }
    }

    private var recent: [ConversationView] {
        conversations.filter { $0.state != .waiting && !$0.pinned }
    }

    @ViewBuilder
    private var list: some View {
        if tools.matches == nil, !tools.showsBookmarks, conversations.isEmpty, launched == nil {
            VStack(alignment: .leading, spacing: 4) {
                if hasLoaded {
                    Text(tr("Aucune conversation"))
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(Palette.ink2)
                    Text(tr("Les sessions Claude Code des éditeurs et des terminaux s’affichent ici."))
                        .font(.calloutText)
                        .lineSpacing(Theme.LineSpacing.small)
                        .foregroundStyle(Palette.ink3)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    BusyIndicator()
                }
            }
            .padding(.horizontal, 8)
            .padding(.top, 24)
        } else if isStatic {
            Color.clear
                .overlay(alignment: .top) {
                    rows.fixedSize(horizontal: false, vertical: true)
                }
                .clipped()
        } else {
            // The scroll bar runs in the column's right padding (12), not over the rows.
            ScrollViewReader { proxy in
                LaneScrollView(lane: 12) {
                    rows
                }
                .onChange(of: highlightedMatch) { _, id in if let id { proxy.scrollTo(id) } }
            }
        }
    }

    /// What a search found, the bookmarks, or the conversations.
    @ViewBuilder
    private var rows: some View {
        if tools.showsBookmarks {
            ChatBookmarkList(
                tools: tools, current: conversations.first { $0.sessionId == selection.sessionId }, now: now,
                actions: actions
            )
        } else if tools.matches != nil {
            ChatMatchList(
                tools: tools, selection: selection, highlighted: highlighted?.conversation.sessionId, now: now,
                actions: actions
            )
        } else {
            sections
        }
    }

    private var sections: some View {
        LazyVStack(alignment: .leading, spacing: 2) {
            if !pinned.isEmpty {
                SectionLabel(text: tr("Épinglées"), color: Palette.ink3)
                ForEach(pinned, id: \.sessionId) { row($0) }
            }
            if !waiting.isEmpty {
                SectionLabel(text: tr("En attente"), color: Palette.signalText)
                ForEach(waiting, id: \.sessionId) { row($0) }
            }
            SectionLabel(text: tr("Récentes"), color: Palette.ink3)
            if let launched {
                LaunchedRow(launched: launched, isSelected: selection == .launched) { onSelect(.launched) }
            }
            ForEach(recent, id: \.sessionId) { row($0) }
        }
        .padding(.bottom, Theme.Space.s2)
    }

    private func row(_ conversation: ConversationView) -> some View {
        ConversationRow(
            conversation: conversation,
            isSelected: selection == .session(conversation.sessionId),
            // The time of the user's last message: the one the list is ordered by (Claude's
            // activity does not move a row, so showing it read as out of order).
            timeLabel: timeAgo(nowMs: now, atMs: conversation.lastPromptAt > 0 ? conversation.lastPromptAt : conversation.lastActivityAt),
            naming: rowNaming(conversation),
            isBookmarked: tools.isBookmarked(conversation.sessionId),
            listActions: actions
        ) {
            onSelect(.session(conversation.sessionId))
        }
    }

    /// « Renommer… » in the row, « Épingler » from its menu.
    private func rowNaming(_ conversation: ConversationView) -> ConversationRowNaming {
        let id = conversation.sessionId
        let title = conversation.title
        return ConversationRowNaming(
            title: renaming.title(id, title),
            isRenaming: (renaming.sessionId ?? previewRenaming) == id,
            begin: { renaming.sessionId = id },
            commit: { name in renaming.end(id, written: naming.rename(id, name), was: title) },
            cancel: { renaming.end(id, written: nil, was: title) },
            setPinned: { naming.setPinned(id, $0) }
        )
    }
}

/// What a conversation's row needs for « Renommer… » and « Épingler ».
private struct ConversationRowNaming {
    /// The title shown: the name just typed until the list carries it.
    var title: String
    var isRenaming = false
    var begin: () -> Void = {}
    var commit: (String) -> Void = { _ in }
    var cancel: () -> Void = {}
    var setPinned: (Bool) -> Void = { _ in }
}

/// « En attente », « Récentes »: 12 medium, 24 pt above, 8 below.
struct SectionLabel: View {
    let text: String
    let color: Color

    var body: some View {
        Text(text)
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(color)
            .padding(.horizontal, 8)
            .padding(.top, 24)
            .padding(.bottom, 6)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A conversation: the shape of its state, its title, its callsign and time.
private struct ConversationRow: View {
    let conversation: ConversationView
    let isSelected: Bool
    let timeLabel: String
    var naming: ConversationRowNaming? = nil
    /// The conversation itself, not only an answer of it.
    var isBookmarked = false
    var listActions = ChatListActions()
    let onSelect: () -> Void

    @State private var isHovered = false

    private var title: String { naming?.title ?? conversation.title }

    var body: some View {
        Button(action: onSelect) {
            HStack(alignment: .top, spacing: 10) {
                StateGlyph(state: conversation.state, size: 11)
                    .frame(width: 12, height: 18)
                VStack(alignment: .leading, spacing: 1) {
                    HStack(spacing: 6) {
                        Text(title)
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                            .truncationMode(.tail)
                        Spacer(minLength: 0)
                        SessionMarks(pinned: conversation.pinned, bookmarked: marksBookmark && !showsBookmarkButton)
                        // The button's room.
                        if showsBookmarkButton { Color.clear.frame(width: 16, height: 1) }
                    }
                    // The field takes the title's place (over it, out of the button).
                    .opacity(naming?.isRenaming == true ? 0 : 1)
                    HStack(spacing: 8) {
                        Text(conversation.callsign.isEmpty ? conversation.workspaceName : conversation.callsign)
                            .font(.system(size: 11, design: .monospaced))
                            .lineLimit(1)
                        if let agent = conversation.agentLabel {
                            Text(agent)
                                .font(.system(size: 11))
                                .lineLimit(1)
                                .fixedSize()
                        }
                        if conversation.mode == .fullAccess {
                            // The mark alone: its words would leave no room for the callsign.
                            Image(systemName: "lock.open")
                                .font(.system(size: 9, weight: .semibold))
                                .foregroundStyle(Palette.ink2)
                                .help(tr("Accès complet"))
                        }
                        if conversation.hosted {
                            // Runs in Mirador (Sessions sans éditeur): the chat is its window.
                            Text("Mirador")
                                .font(.system(size: 11))
                                .lineLimit(1)
                                .fixedSize()
                        }
                        Spacer(minLength: 0)
                        Text(timeLabel)
                            .font(.system(size: 11))
                            .monospacedDigit()
                            .lineLimit(1)
                            .fixedSize()
                    }
                    .foregroundStyle(Palette.ink3)
                }
            }
            .padding(8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RowBackground(isSelected: isSelected, isHovered: isHovered))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(conversation.lastMessage ?? title)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(spokenLabel)
        .accessibilityValue(conversation.lastMessage ?? "")
        .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
        .overlay(alignment: .topLeading) { renameField }
        .overlay(alignment: .topTrailing) {
            if showsBookmarkButton {
                ChatIconButton(
                    label: isBookmarked ? tr("Retirer la conversation des signets") : tr("Ajouter la conversation aux signets"),
                    systemImage: isBookmarked ? "bookmark.fill" : "bookmark", size: 22
                ) { listActions.setConversationBookmark(conversation.sessionId, !isBookmarked) }
                .padding(.top, 6)
                .padding(.trailing, 4)
            }
        }
        .onHover { isHovered = $0 }
        .contextMenu {
            ChatOpenElsewhereMenu(conversation: conversation, actions: listActions)
            if listActions.openInTab != nil || listActions.openInWindow != nil { Divider() }
            namingMenu
            ChatBookmarkMenuItem(isBookmarked: isBookmarked) {
                listActions.setConversationBookmark(conversation.sessionId, $0)
            }
        }
    }

    private var showsBookmarkButton: Bool { isHovered && naming?.isRenaming != true }
    private var marksBookmark: Bool { conversation.bookmarked || isBookmarked }

    /// Title, workspace, pin, place, state and time, for VoiceOver.
    private var spokenLabel: String {
        var parts = [title, conversation.workspaceName]
        if conversation.pinned { parts.append(tr("épinglée")) }
        if conversation.hosted { parts.append(tr("dans Mirador")) }
        if let agent = conversation.agentLabel { parts.append(tr("Session \(agent)")) }
        if conversation.mode == .fullAccess { parts.append(tr("Accès complet")) }
        parts += [conversation.stateLabel, timeLabel]
        return parts.joined(separator: ", ")
    }

    @ViewBuilder
    private var renameField: some View {
        if let naming, naming.isRenaming {
            // Over the title: 8 of padding, the shape's 12 and 10 between.
            SessionRenameField(title: naming.title, onCommit: naming.commit, onCancel: naming.cancel)
                .padding(.leading, 26)
                .padding(.trailing, 4)
                .padding(.top, 5)
        }
    }

    @ViewBuilder
    private var namingMenu: some View {
        if let naming {
            SessionNamingMenu(
                isPinned: conversation.pinned, onRename: conversation.readOnly ? nil : naming.begin,
                onSetPinned: naming.setPinned
            )
        }
    }
}

/// The request just launched, until its session appears.
private struct LaunchedRow: View {
    let launched: LaunchedRequest
    let isSelected: Bool
    let onSelect: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: onSelect) {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: "arrow.up.forward")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(Palette.ink2)
                    .frame(width: 12, height: 18)
                VStack(alignment: .leading, spacing: 1) {
                    Text(launched.text)
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                    Text(launched.placeLabel)
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                }
            }
            .padding(8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RowBackground(isSelected: isSelected, isHovered: isHovered))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
    }
}

/// Selection (`sel` with a `line` ring) or hover of a row.
struct RowBackground: View {
    let isSelected: Bool
    var isHovered = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 8, style: .continuous)
        shape
            .fill(isSelected ? Palette.controlFill : (isHovered ? Palette.hover : .clear))
            .overlay { if isSelected { shape.strokeBorder(Palette.line, lineWidth: 1) } }
    }
}

// MARK: - Usage

/// Claude's usage windows, under a rule: each one's name, share and thin bar, as at the foot of
/// the window's sidebar (when each resets on hover). Hidden when the core does not know. A click
/// opens the usage page on claude.ai.
struct ChatUsage: View {
    let usage: UsageView

    @State private var isHovered = false

    var body: some View {
        Button { UsagePage.open(usage) } label: { content }
            .buttonStyle(.plain)
            .onHover { isHovered = $0 }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            ForEach(usage.windows, id: \.name) { window in
                VStack(alignment: .leading, spacing: 5) {
                    HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                        Text(window.name)
                            .foregroundStyle(isHovered ? Palette.ink : Palette.ink2)
                        Spacer(minLength: 0)
                        Text(window.percentLabel ?? window.usedPercent.map { tr("\(Int($0.rounded()))\u{a0}%") } ?? window.detail)
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundStyle(Palette.ink)
                    }
                    .font(.system(size: 12))
                    .lineLimit(1)
                    if let used = window.usedPercent {
                        UsageBar(fraction: used / 100)
                    }
                }
                .contentShape(Rectangle())
                // When it resets, and where the click goes.
                .help(tr("\(window.detail). Un clic ouvre l’usage sur claude.ai."))
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(window.name)
                .accessibilityValue(window.detail)
            }
        }
        .padding(.horizontal, 8)
        .padding(.top, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .overlay(alignment: .top) { Rectangle().fill(Palette.line).frame(height: 1) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Usage de Claude"))
    }
}

/// No usage yet: the core's sentence, and the way to « Connecter Claude Code ».
private struct ChatUsageMissing: View {
    let text: String
    let onOpenIntegrations: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(text)
                .font(.system(size: 11))
                .lineSpacing(Theme.LineSpacing.small)
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
            // A link, aligned with the text above it.
            Button(action: onOpenIntegrations) {
                Text(tr("Réglages › Outils d’IA"))
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(Palette.run)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .pointerStyle(.link)
        }
        .padding(.horizontal, 8)
        .padding(.top, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .overlay(alignment: .top) { Rectangle().fill(Palette.line).frame(height: 1) }
    }
}

// MARK: - Small pieces

/// Centered empty state of the thread.
private struct ChatEmptyState: View {
    let title: String
    let message: String?
    let showsMark: Bool

    var body: some View {
        VStack(spacing: Theme.Space.s2) {
            if showsMark {
                Mark(size: 36, tone: .mono, label: "Mirador")
                    .padding(.bottom, 6)
            }
            Text(title)
                .font(.headlineText)
                .foregroundStyle(Palette.ink)
            if let message {
                Text(message)
                    .font(.calloutText)
                    .lineSpacing(Theme.LineSpacing.small)
                    .foregroundStyle(Palette.ink2)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: 360)
        .padding(Theme.Space.s6)
        .accessibilityElement(children: .combine)
    }
}

/// What ↩ does, under the composer: 11 pt `ink-3`, the items 12 pt apart.
private struct ChatHelpLine: View {
    let items: [String]

    var body: some View {
        FlowLayout(spacing: 12, lineSpacing: 2) {
            ForEach(items, id: \.self) { item in
                Text(item)
                    .lineLimit(1)
            }
        }
        .font(.system(size: 11))
        .foregroundStyle(Palette.ink3)
        .padding(.horizontal, 4)
        .accessibilityElement(children: .combine)
    }
}

/// The message could not be put together: why, in red, where the help line was.
private struct ComposeErrorLine: View {
    let text: String

    var body: some View {
        Label {
            Text(text)
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: "exclamationmark.triangle")
                .symbolRenderingMode(.hierarchical)
        }
        .font(.system(size: 11))
        .foregroundStyle(Palette.danger)
        .padding(.horizontal, 4)
        .accessibilityElement(children: .combine)
    }
}

/// A one-line explanation in place of the composer.
private struct ChatInfoLine: View {
    let systemImage: String
    let text: String

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            Image(systemName: systemImage)
                .symbolRenderingMode(.hierarchical)
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            Text(text)
                .font(.calloutText)
                .foregroundStyle(Palette.ink2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, 6)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// « Lecture de la conversation… », only when the reading lasts: a quick one shows nothing
/// rather than a flash (nor runs its indicator). Over the previous conversation's thread, on
/// `paper` to hide it.
private struct ChatLoadingState: View {
    var coversThread = false
    @State private var isShown = false

    var body: some View {
        ZStack {
            if isShown {
                VStack(spacing: Theme.Space.s2) {
                    BusyIndicator(size: 14)
                    Text(tr("Lecture de la conversation…"))
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink3)
                }
                .frame(maxWidth: coversThread ? .infinity : nil, maxHeight: coversThread ? .infinity : nil)
                .background { if coversThread { Palette.paper } }
                .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.15), value: isShown)
        .task {
            try? await Task.sleep(for: .milliseconds(300))
            isShown = true
        }
    }
}

/// The thread as a panel opens or closes beside it: laid out once at its new width, it glides to its
/// place with the panel. Its width animated, every picture wrapped the text again, and the lazy stack
/// lost the rows in view: the whole conversation went blank for up to 130 ms.
private struct GlidesBesidePanel: ViewModifier {
    /// What the panel takes beside the thread; 0 without one.
    let panel: CGFloat
    /// The width they share.
    let room: CGFloat
    let gutter: CGFloat

    @State private var shift: CGFloat = 0
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        content
            // This change alone: what moves inside the thread keeps its own animations.
            .animation(nil, value: panel)
            .offset(x: shift)
            .onChange(of: panel) { old, new in
                guard !reduceMotion, room > 0 else { return }
                var still = Transaction()
                still.disablesAnimations = true
                withTransaction(still) { shift += margin(beside: old) - margin(beside: new) }
                withAnimation(.easeOut(duration: 0.2)) { shift = 0 }
            }
    }

    /// Where the thread's column starts: centered, or at the gutter when it takes all the width.
    private func margin(beside panel: CGFloat) -> CGFloat {
        max(gutter, (room - panel - ChatThread.maxWidth) / 2)
    }
}
