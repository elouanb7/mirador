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
                linearCount: Int((model as? any LinearModel)?.linear.board?.toLaunchCount ?? 0),
                actions: workspaceActions,
                usage: usage,
                sessionCount: model.snapshot.sessions.count,
                unsortedCount: model.snapshot.sessions.count { $0.workspaceId == nil && !$0.oneOff },
                hidesIdle: (model as? any SettingsModel)?.settings?.sidebarHideIdle ?? false,
                onJump: { state.jump(to: $0) }
            )
            .task { await pollUsage() }
            // The sidebar and the page live in their own AppKit views: the chat's veil does not
            // stop their hover effects, so they stop taking the pointer while the chat is open.
            .allowsHitTesting(!state.chat.isOpen)
            .navigationSplitViewColumnWidth(min: 200, ideal: Theme.Size.sidebarWidth, max: 300)
        } detail: {
            detail
                .allowsHitTesting(!state.chat.isOpen)
                .frame(minWidth: 560, maxWidth: .infinity, maxHeight: .infinity)
                .background { PageBackground() }
                .toolbar { toolbar }
                .toolbar(removing: .title)
                .navigationTitle(title)
        }
        .environment(\.linearModel, model as? any LinearModel)
        // « Couleur d'accent » for the system's controls too (menus, progress, text selection).
        .tint(Palette.run)
        .overlay { ChatLayer(model: model, state: state) }
        .sheet(isPresented: isSettingUp) { setupSheet }
        .overlay(alignment: .bottom) { toastLayer }
        .background { shortcuts }
        .onChange(of: state.chat.isOpen) { _, isOpen in
            if !isOpen, state.trimmedCommand.isEmpty {
                state.pickedWorkspace = nil
                state.picksNoWorkspace = false
            }
        }
        .onChange(of: model.lastError) { _, error in
            if let error { state.show(WindowToast(message: error, tone: .error), for: 6) }
        }
        .onChange(of: model.workspaces) { _, workspaces in
            // A hidden workspace leaves its page: back to the overview.
            if case .workspace(let id) = state.destination, !workspaces.contains(where: { $0.id == id }) {
                state.destination = .overview
            }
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
                    SettingsNavigation.prepare(.integrations, highlight: .claudeCode)
                    state.destination = .settings
                }
            )
        }
    }

    // MARK: Pages

    @ViewBuilder
    private var detail: some View {
        switch state.destination ?? .overview {
        case .overview:
            overview
        case .linear:
            LinearScreen(
                model: model as? any LinearModel,
                onOpenSettings: {
                    // The Linear key lives in Réglages › Clés API: open there, its row lit up.
                    SettingsNavigation.prepare(.apiKeys, highlight: .apiKey(.linear))
                    state.destination = .settings
                },
                onToast: { state.show(WindowToast(message: $0), for: 6) }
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

    /// Only while « Vignettes en direct » is off.
    private var showThumbnailsAction: (() -> Void)? {
        guard thumbnailsAreOff else { return nil }
        return { showThumbnails() }
    }

    private var title: String {
        switch state.destination ?? .overview {
        case .overview: "Vue d’ensemble"
        case .linear: "Linear"
        case .settings: "Réglages"
        case .workspace(let id): model.workspaces.first { $0.id == id }?.name ?? "Vue d’ensemble"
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
        }
        .sharedBackgroundVisibility(.hidden)

        ToolbarItem(placement: .principal) {
            CommandBarField(
                draft: state.commandText,
                isOpen: state.chat.isOpen,
                onOpen: { state.chat.open() }
            )
        }
        .sharedBackgroundVisibility(.hidden)

        ToolbarItem(placement: .primaryAction) {
            ToolbarCounters(snapshot: model.snapshot)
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
            allTags: model.workspaceTags.map(\.name)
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
                    ? "Session ponctuelle : hors de « Non classé ». Un clic droit dans Sessions l’y remet."
                    : "Session remise dans « Non classé »."))
            },
            keepFolder: { sessionId in
                var folder: String?
                withAnimation(.easeOut(duration: 0.2)) { folder = model.keepFolderOneOff(forSession: sessionId) }
                guard let folder else { return }
                state.show(WindowToast(message: "Sessions de \(folder) toujours ponctuelles. Réglages › Workspaces garde la liste."), for: 6)
            }
        )
    }

    /// « Masquer » : the toast says where the workspace can be shown again.
    private func hideWorkspace(_ id: Int64) {
        let name = model.workspaces.first { $0.id == id }?.name
        withAnimation(.easeOut(duration: 0.2)) { model.ignoreWorkspace(id) }
        if let name, model.lastError == nil {
            state.show(WindowToast(message: "« \(name) » est masqué. Réglages › Workspaces l’affiche de nouveau.", tone: .info))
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

    /// ⌘K: opens the chat, or closes it.
    private var shortcuts: some View {
        Button("Conversations avec Claude") {
            if state.chat.isOpen { state.chat.close() } else { state.chat.open() }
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

/// The counters at the right of the toolbar, as plain figures next to their shape: « ■ 2 en
/// attente », « ◌ 3 en cours », « ✓ 1 à relire ». Only the states that count.
struct ToolbarCounters: View {
    let snapshot: CoreSnapshot

    var body: some View {
        HStack(spacing: Theme.Space.s4) {
            counter(.waiting, count: snapshot.pending.count, word: "en attente")
            counter(.running, count: Int(snapshot.runningCount), word: "en cours")
            counter(.review, count: snapshot.sessions.count(where: { $0.state == .review }), word: "à relire")
        }
        .font(.system(size: 12))
        .foregroundStyle(Palette.ink2)
        .fixedSize()
    }

    @ViewBuilder
    private func counter(_ state: SessionState, count: Int, word: String) -> some View {
        if count > 0 {
            HStack(spacing: 6) {
                StateGlyph(state: state, size: 11)
                Text("\(count)")
                    .font(.system(size: 12, design: .monospaced))
                Text(word)
            }
            .accessibilityElement(children: .combine)
        }
    }
}
