import AppKit
import MiradorCore
import SwiftUI

/// The main window: the glass sidebar, the page, and the unified toolbar (symbol and title of
/// the page, the command bar, the counters). Reads the model and hands plain values to the pages.
struct MainWindowView<Model: WindowModel>: View {
    let model: Model
    @Bindable var state: WindowState

    /// « Masqués » in Réglages, read off the main thread whenever the registry changes.
    @State private var setAside: [WorkspaceView] = []
    /// The plan's usage, for « Forfait Claude » in the sidebar.
    @State private var usage: UsageView?

    var body: some View {
        NavigationSplitView {
            SidebarView(
                selection: $state.destination,
                workspaces: model.workspaces,
                pendingCount: model.snapshot.pending.count,
                reviewCount: model.snapshot.sessions.count { $0.state == .review },
                linearCount: Int((model as? any LinearModel)?.linear.board?.toLaunchCount ?? 0),
                validationCount: (model as? any WrapUpModel)?.wrapUp.leftCount ?? 0,
                actions: workspaceActions,
                usage: usage,
                sessionCount: model.snapshot.sessions.count,
                unsortedCount: model.snapshot.sessions.count { $0.workspaceId == nil && !$0.oneOff },
                hidesIdle: (model as? any SettingsModel)?.settings?.sidebarHideIdle ?? false,
                onJump: { state.jump(to: $0) }
            )
            // Rebuilt whole when « Langue » changes: no row keeps a word of the old one.
            .id(Localizer.shared.language)
            // Read again at once in the new language, then every minute.
            .task(id: Localizer.shared.language) { await pollUsage() }
            // The sidebar and the page live in their own AppKit views: the chat's veil does not
            // stop their hover effects, so they stop taking the pointer while the chat is open.
            .allowsHitTesting(!state.chat.isOverWindow)
            .navigationSplitViewColumnWidth(min: 200, ideal: Theme.Size.sidebarWidth, max: 300)
        } detail: {
            detail
                .allowsHitTesting(!state.chat.isOverWindow)
                .frame(minWidth: 560, maxWidth: .infinity, maxHeight: .infinity)
                // Under the toolbar too: macOS 27 no longer runs the page there on its own.
                .background { PageBackground().ignoresSafeArea() }
                // What scrolls under the transparent toolbar goes under the page's own colour.
                .overlay { ToolbarBackdrop() }
                .toolbar { toolbar }
                .toolbar(removing: .title)
                // macOS 27 gives the toolbar its own darker band: the page runs under it, as before.
                .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
                .navigationTitle(title)
        }
        .environment(\.linearModel, model as? any LinearModel)
        .environment(\.isolationModel, model as? any IsolationModel)
        // « Couleur d'accent » for the system's controls too (menus, progress, text selection).
        .tint(Palette.run)
        .overlay { ChatLayer(model: model, state: state) }
        .sheet(isPresented: isSettingUp) { setupSheet }
        .sheet(item: $state.newIssue) { newIssueSheet($0) }
        .overlay(alignment: .bottom) { toastLayer }
        .background { shortcuts }
        .onChange(of: state.chat.isOpen) { _, isOpen in
            if !isOpen { state.forgetPickWithoutDraft() }
        }
        .onChange(of: model.lastError) { _, error in
            // What failed may have been asked from the detached chat: said there too.
            if let error { state.show(WindowToast(message: error, tone: .error), for: 6) }
        }
        .onChange(of: model.workspaces) { _, workspaces in
            // A hidden workspace leaves its page: back to the overview.
            if case .workspace(let id) = state.destination, !workspaces.contains(where: { $0.id == id }) {
                state.destination = .overview
            }
        }
        // « Renommer… » and « Épingler » on every row of a session, the chat's too.
        .environment(\.sessionNaming, SessionNamingActions(model: model))
        // The queued tasks and the alerts, on the rows of the sessions, the pages and the chat.
        .environment(\.taskQueue, TaskQueueActions(model: model, state: state))
        .environment(\.sessionAlerts, SessionAlertActions(model: model))
        .environment(\.terminalModel, model as? any TerminalModel)
        // The issues assigned to the user, in their workspace's queue, and « Créer une issue ».
        .environment(\.linearToLaunch, linearToLaunch)
        .environment(\.writeLinearIssue, writesIssues ? { state.newIssue = $0 } : nil)
        // « Tags » in Réglages › Workspaces.
        .environment(\.tagSettings, tagSettings)
    }

    /// The core renames or deletes a tag everywhere; a refused name shows under its field.
    private var tagSettings: TagSettingsActions {
        let tagModel = model as? any TagModel
        return TagSettingsActions(
            tags: model.workspaceTags,
            setTags: { id, tags in model.setWorkspaceTags(id, tags) },
            rename: { name, newName in tagModel?.renameTag(name, to: newName) },
            delete: { name in tagModel?.deleteTag(name) }
        )
    }

    // MARK: Linear

    private var linear: (any LinearModel)? { model as? any LinearModel }

    /// A Linear key is saved, and its teams are read.
    private var writesIssues: Bool {
        linear?.linear.board?.connected == true && linear?.linear.connections.isEmpty == false
    }

    private var linearToLaunch: LinearToLaunch {
        LinearToLaunch(
            issues: linear?.linear.assigned ?? [],
            launch: { launchIssue($0.id, in: $0.workspaceId) },
            open: { issue in
                guard let linear else { return }
                if linear.linear.layout == .web { linear.linear.layout = .board }
                linear.linear.open(issue.id, isWithin: false)
                state.destination = .linear
                Task { await linear.readLinearDetail(issue.id) }
            })
    }

    /// « Lancer avec Claude »: its request in the new task's field, for the user to send.
    private func launchIssue(_ id: String, in workspaceId: Int64?) {
        guard let task = linear?.linearIssueTask(id) else { return }
        state.startTask(for: task, in: workspaceId ?? task.workspaceId)
    }

    @ViewBuilder
    private func newIssueSheet(_ seed: LinearNewIssueSeed) -> some View {
        if let linear {
            LinearNewIssueSheet(
                seed: seed,
                source: LinearNewIssueSource(
                    choices: { linear.linearNewIssueChoices(workspaceId: seed.workspaceId, team: $0) },
                    projects: { await linear.linearNewIssueProjects(team: $0, workspaceId: seed.workspaceId) },
                    create: { await linear.createLinearIssue($0) }),
                onDone: { issue, launches in
                    state.newIssue = nil
                    if launches {
                        launchIssue(issue.id, in: seed.workspaceId ?? issue.workspaceId)
                    } else {
                        state.show(WindowToast(message: tr("\(issue.identifier) est créée dans Linear : \(issue.title)")), for: 6)
                    }
                },
                onCancel: { state.newIssue = nil })
        }
    }

    // MARK: First setup

    /// The first launch: until the setup is done or skipped.
    private var isSettingUp: Binding<Bool> {
        Binding(
            get: { (model as? any SettingsModel)?.settings?.setupDone == false },
            set: { _ in }
        )
    }

    @ViewBuilder
    private var setupSheet: some View {
        if let settingsModel = model as? any SettingsModel, let settings = settingsModel.settings {
            SetupSheet(
                settings: settings,
                loadEditors: { await settingsModel.loadEditors() },
                onDone: { settingsModel.updateSettings($0) },
                onConnect: { next in
                    settingsModel.updateSettings(next)
                    SettingsNavigation.prepare(.aiTools, highlight: .claudeCode)
                    state.destination = .settings
                },
                loadStatusRule: { settingsModel.statusRule() },
                installClaudeRules: { settingsModel.installClaudeRules($0) }
            )
        }
    }

    // MARK: Pages

    @ViewBuilder
    private var detail: some View {
        switch state.destination ?? .overview {
        case .overview:
            overview
        case .wrapUp:
            if let wrapUpModel = model as? any WrapUpModel {
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    WrapUpScreen(
                        model: wrapUpModel,
                        now: Int64(context.date.timeIntervalSince1970 * 1000),
                        onReply: reply,
                        onOpenWorkspace: { state.destination = .workspace($0) })
                }
            } else {
                overview
            }
        case .activity:
            if let recapModel = model as? any RecapModel {
                RecapScreen(model: recapModel, onOpenWorkspace: { state.destination = .workspace($0) })
            } else {
                overview
            }
        case .review:
            if let reviewModel = model as? any ReviewModel & PublishModel {
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    ReviewScreen(
                        model: reviewModel,
                        now: Int64(context.date.timeIntervalSince1970 * 1000),
                        takesMessages: canReceiveMessage,
                        onWriteMessage: writeReviewMessage,
                        onAskText: { write($0, in: $1.sessionId) },
                        onOpenConversation: openConversation)
                }
            } else {
                overview
            }
        case .linear:
            LinearScreen(
                model: linear,
                onLaunch: launchIssue,
                onOpenSession: { id in
                    // Mirador runs it: its conversation is here.
                    let runsHere = model.snapshot.sessions.first { $0.sessionId == id }?.hosted == true
                    if runsHere { openConversation(id) } else { openSession(id) }
                },
                onOpenSettings: {
                    // The Linear key lives in Réglages › Clés API: open there, its row lit up.
                    SettingsNavigation.prepare(.apiKeys, highlight: .apiKey(.linear))
                    state.destination = .settings
                },
                onToast: { state.show($0, for: 6) }
            )
        case .workspace(let id):
            if let workspace = model.workspaces.first(where: { $0.id == id }) {
                TimelineView(.periodic(from: .now, by: 30)) { context in
                    WorkspacePage(
                        workspace: workspace,
                        requests: model.requests(inWorkspace: id),
                        sessions: model.sessions(inWorkspace: id),
                        workspaces: model.workspaces,
                        now: Int64(context.date.timeIntervalSince1970 * 1000),
                        onRequest: perform,
                        onOpenSession: openSession,
                        onNewSession: { state.startSession(in: id) },
                        onOpenConversation: openConversation,
                        onOpenWorkspace: { openWorkspace(id) },
                        onTogglePin: { model.setWorkspacePinned(id, !workspace.pinned) },
                        onHide: { hideWorkspace(id) },
                        actions: workspaceActions,
                        day: model.workspaceTimeline(id, now: Int64(context.date.timeIntervalSince1970 * 1000))
                    )
                }
                .id(id)
            } else {
                overview
            }
        case .settings:
            SettingsPage(
                model: model as? any SettingsModel,
                workspaces: model.workspaces,
                setAside: setAside,
                isDetecting: state.isDetecting,
                onValidate: { model.validateWorkspace($0) },
                onIgnore: { id in withAnimation(.easeOut(duration: 0.2)) { model.ignoreWorkspace(id) } },
                onRestore: { id in withAnimation(.easeOut(duration: 0.2)) { model.restoreWorkspace(id) } },
                onDetect: detectWorkspaces,
                onSetPinned: { id, pinned in withAnimation(.easeOut(duration: 0.2)) { model.setWorkspacePinned(id, pinned) } }
            )
            .task(id: model.workspaces) { setAside = await model.setAsideWorkspaces() }
        }
    }

    private var overview: some View {
        TimelineView(.periodic(from: .now, by: 30)) { context in
            overviewPage(now: Int64(context.date.timeIntervalSince1970 * 1000))
        }
    }

    private func overviewPage(now: Int64) -> some View {
        OverviewView(
            pending: model.snapshot.pending,
            pendingLabel: model.snapshot.pendingLabel,
            workspaces: model.workspaces,
            sessions: model.snapshot.sessions,
            now: now,
            isDetecting: state.isDetecting,
            onRequest: perform,
            onOpenWorkspace: { state.destination = .workspace($0) },
            onOpenSession: openSession,
            onOpenConversation: openConversation,
            onDetect: detectWorkspaces,
            workspaceActions: workspaceActions,
            onCreateWorkspace: createWorkspace,
            oneOffActions: oneOffActions,
            onShowThumbnails: showThumbnailsAction,
            day: model.dayTimeline(now: now),
            jump: state.overviewJump,
            onJumped: { state.overviewJump = nil },
            pages: $state.overviewPages
        )
    }

    /// A session's conversation in the chat (⌘K).
    private func openConversation(_ sessionId: String) {
        state.chat.open(.session(sessionId))
    }

    /// « Répondre » on an item to validate: a draft that quotes it, in the conversation last active
    /// in that folder when it can take a message, else in a new one in the workspace. The user
    /// writes the rest and sends it.
    private func reply(to item: ValidationItemView, in group: ValidationGroupView) {
        let draft = validationReplyDraft(text: item.text)
        if let id = group.replySessionId, canReceiveMessage(id) {
            write(draft, in: id)
        } else {
            startSession(with: draft, in: group.workspaceId)
        }
    }

    /// « Préparer le message » of « À relire »: the comments as a draft in the conversation when it
    /// can take a message, else in a new one in its workspace. The user reads it and sends it.
    private func writeReviewMessage(_ comments: [ReviewCommentView], for session: SessionView, request: String?) {
        if canReceiveMessage(session.sessionId) {
            write(reviewCommentsMessage(comments: comments, request: nil), in: session.sessionId)
        } else {
            startSession(with: reviewCommentsMessage(comments: comments, request: request), in: session.workspaceId)
        }
    }

    /// Adds to the conversation's draft, and shows it.
    private func write(_ draft: String, in sessionId: String) {
        let written = state.chat.store.drafts[sessionId] ?? ""
        state.chat.store.drafts[sessionId] = written.isEmpty ? draft : written + "\n\n" + draft
        openConversation(sessionId)
    }

    /// Adds to the request of a new conversation, and shows it; without a workspace, the project
    /// is to pick.
    private func startSession(with draft: String, in workspaceId: Int64?) {
        state.commandText = state.trimmedCommand.isEmpty ? draft : state.commandText + "\n\n" + draft
        if let workspaceId {
            state.startSession(in: workspaceId)
        } else {
            state.chat.open(.new)
        }
    }

    /// Mirador runs the conversation, or the editor shows it and takes its messages.
    private func canReceiveMessage(_ sessionId: String) -> Bool {
        if state.chat.hosted[sessionId]?.running == true { return true }
        guard let session = model.snapshot.sessions.first(where: { $0.sessionId == sessionId }), !session.readOnly
        else { return false }
        return session.hosted || (session.inEditor && (model as? any ChatModel)?.followUpEnabled == true)
    }

    /// Only while « Vignettes en direct » is off.
    private var showThumbnailsAction: (() -> Void)? {
        guard thumbnailsAreOff else { return nil }
        return { showThumbnails() }
    }

    private var title: String {
        switch state.destination ?? .overview {
        case .overview: tr("Vue d’ensemble")
        case .activity: (model as? any RecapModel)?.recap.view?.title ?? tr("Activité")
        case .review: tr("À relire")
        case .linear: "Linear"
        case .wrapUp: tr("Suivi")
        case .settings: tr("Réglages")
        case .workspace(let id): model.workspaces.first { $0.id == id }?.name ?? tr("Vue d’ensemble")
        }
    }

    /// The day under « Vue d’ensemble »; the client of a workspace.
    private var subtitle: String? {
        switch state.destination ?? .overview {
        case .overview: dayLabel(atMs: currentTimeMs())
        case .workspace(let id): model.workspaces.first { $0.id == id }?.client
        default: nil
        }
    }

    // MARK: Toolbar

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .navigation) {
            ToolbarTitle(title: title, subtitle: subtitle)
                // macOS 27 sets the first item 4 pt from the sidebar: the title lines up with the
                // page's own title (24 pt in).
                .padding(.leading, Theme.Space.s4)
        }
        .sharedBackgroundVisibility(.hidden)

        ToolbarItem(placement: .principal) {
            CommandBarField(
                draft: state.commandText,
                isOpen: state.chat.isOverWindow,
                onOpen: { state.chat.open() }
            )
        }
        .sharedBackgroundVisibility(.hidden)

        ToolbarItem(placement: .primaryAction) {
            ToolbarCounters(snapshot: model.snapshot)
                // macOS 27 puts the last item against the window's edge.
                .padding(.trailing, Theme.Space.s4)
        }
        .sharedBackgroundVisibility(.hidden)
    }

    /// The core's last reading of the plan's usage, every minute while the window lives.
    private func pollUsage() async {
        guard let chat = model as? any ChatModel else { return }
        while !Task.isCancelled {
            usage = await chat.usage()
            try? await Task.sleep(for: .seconds(60))
        }
    }

    // MARK: Actions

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

    private func openSession(_ sessionId: String) {
        Task { await model.openSession(sessionId) }
    }

    private func openWorkspace(_ id: Int64) {
        Task { await model.openWorkspace(id) }
    }

    private var workspaceActions: WorkspaceActions {
        WorkspaceActions(
            open: { openWorkspace($0) },
            setPinned: { id, pinned in withAnimation(.easeOut(duration: 0.2)) { model.setWorkspacePinned(id, pinned) } },
            hide: { hideWorkspace($0) },
            setTags: { id, tags in model.setWorkspaceTags(id, tags) },
            tags: model.workspaceTags
        )
    }

    private var thumbnailsAreOff: Bool {
        (model as? any SettingsModel)?.settings?.liveThumbnails == false
    }

    /// Turns « Vignettes en direct » on from the overview; the permission prompt comes with this
    /// click, as in Réglages.
    private func showThumbnails() {
        guard let settingsModel = model as? any SettingsModel, var settings = settingsModel.settings else { return }
        let allowed = ScreenRecording.request()
        settings.liveThumbnails = true
        settingsModel.updateSettings(settings)
        if !allowed {
            state.show(WindowToast(message: ScreenRecording.missingMessage, tone: .info), for: 8)
        }
    }

    /// « Créer un workspace pour ce dossier » : opens the new workspace's page.
    private func createWorkspace(forSession sessionId: String) {
        Task {
            if let id = await model.createWorkspace(forSession: sessionId) {
                state.destination = .workspace(id)
            }
        }
    }

    /// « Ponctuelle » on a session no workspace covers; the toast says how to undo it.
    private var oneOffActions: OneOffActions {
        OneOffActions(
            setOneOff: { sessionId, oneOff in
                withAnimation(.easeOut(duration: 0.2)) { model.setSessionOneOff(sessionId, oneOff) }
                guard model.lastError == nil else { return }
                state.show(WindowToast(message: oneOff
                    ? tr("Session ponctuelle : hors de « Non classé ». Un clic droit dans Sessions l’y remet.")
                    : tr("Session remise dans « Non classé ».")))
            },
            keepFolder: { sessionId in
                var folder: String?
                withAnimation(.easeOut(duration: 0.2)) { folder = model.keepFolderOneOff(forSession: sessionId) }
                guard let folder else { return }
                state.show(WindowToast(message: tr("Sessions de \(folder) toujours ponctuelles. Réglages › Workspaces garde la liste.")), for: 6)
            }
        )
    }

    /// « Masquer » : the toast says where the workspace can be shown again.
    private func hideWorkspace(_ id: Int64) {
        let name = model.workspaces.first { $0.id == id }?.name
        withAnimation(.easeOut(duration: 0.2)) { model.ignoreWorkspace(id) }
        if let name, model.lastError == nil {
            state.show(WindowToast(message: tr("« \(name) » est masqué. Réglages › Workspaces l’affiche de nouveau."), tone: .info))
        }
    }

    private func detectWorkspaces() {
        guard !state.isDetecting else { return }
        state.isDetecting = true
        Task {
            await model.detectWorkspaces()
            state.isDetecting = false
        }
    }

    // MARK: Overlays

    private var toastLayer: some View {
        ZStack {
            if let toast = state.toast {
                ToastView(toast: toast)
                    .id(toast.id)
                    .transition(.opacity.combined(with: .move(edge: .bottom)))
            }
        }
        .padding(.bottom, 22)
        .padding(.horizontal, Theme.Space.s6)
        .animation(.easeOut(duration: 0.2), value: state.toast)
    }

    /// ⌘K: opens the chat over the window, or closes it.
    private var shortcuts: some View {
        Button(tr("Conversations avec Claude")) {
            if state.chat.isOverWindow { state.chat.close() } else { state.chat.open() }
        }
        .keyboardShortcut("k", modifiers: .command)
        .opacity(0)
        .frame(width: 0, height: 0)
        .accessibilityHidden(true)
    }
}

/// Title of the page at the left of the toolbar, and its quiet line: « Vue d’ensemble  lundi 7
/// décembre ».
struct ToolbarTitle: View {
    let title: String
    var subtitle: String?

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
            Text(title)
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
            if let subtitle, !subtitle.isEmpty {
                Text(subtitle)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
            }
        }
        .padding(.horizontal, 4)
        .fixedSize()
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// The page's background under the toolbar, over what scrolls there: the toolbar is transparent
/// (no band of its own), so without it the rows would run under the title and the counters.
/// It fades out over its last points, as the system's scroll edge; glass stops square (a mask
/// does not reach the blur behind the window).
struct ToolbarBackdrop: View {
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    /// The fade under the toolbar: no more than the pages' top margin (`WindowPage`), so a page
    /// at rest is never dimmed.
    private static let fade: CGFloat = Theme.Space.s2

    var body: some View {
        GeometryReader { proxy in
            let top = proxy.safeAreaInsets.top
            if top > 0 {
                backdrop(top: top)
                    .frame(height: top + Self.fade)
                    .frame(maxHeight: .infinity, alignment: .top)
            }
        }
        .ignoresSafeArea(edges: .top)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    @ViewBuilder
    private func backdrop(top: CGFloat) -> some View {
        if Surfaces.isGlass(reduceTransparency: reduceTransparency) {
            PageBackground()
                .frame(height: top)
                .frame(maxHeight: .infinity, alignment: .top)
        } else {
            LinearGradient(
                stops: [
                    .init(color: Palette.paper, location: 0),
                    .init(color: Palette.paper, location: top / (top + Self.fade)),
                    .init(color: Palette.paper.opacity(0), location: 1),
                ],
                startPoint: .top,
                endPoint: .bottom
            )
        }
    }
}

/// The counters at the right of the toolbar, as plain figures next to their shape: « ■ 2 en
/// attente », « ◌ 3 en cours », « ✓ 1 à relire ». Only the states that count.
struct ToolbarCounters: View {
    let snapshot: CoreSnapshot

    var body: some View {
        HStack(spacing: Theme.Space.s4) {
            counter(.waiting, count: snapshot.pending.count, words: trKey("{0} en attente"))
            counter(.running, count: Int(snapshot.runningCount), words: trKey("{0} en cours"))
            counter(.review, count: snapshot.sessions.count(where: { $0.state == .review }), words: trKey("{0} à relire"))
        }
        .font(.system(size: 12))
        .foregroundStyle(Palette.ink2)
        .fixedSize()
    }

    @ViewBuilder
    private func counter(_ state: SessionState, count: Int, words: String) -> some View {
        if count > 0 {
            // The figure in mono where the language puts it in `words` (« {0} en attente »).
            let parts = tr(key: words).components(separatedBy: "{0}").map { $0.trimmingCharacters(in: .whitespaces) }
            HStack(spacing: 6) {
                StateGlyph(state: state, size: 11)
                if let before = parts.first, !before.isEmpty {
                    Text(before)
                }
                Text("\(count)")
                    .font(.system(size: 12, design: .monospaced))
                if parts.count > 1, !parts[1].isEmpty {
                    Text(parts[1])
                }
            }
            .accessibilityElement(children: .combine)
        }
    }
}
