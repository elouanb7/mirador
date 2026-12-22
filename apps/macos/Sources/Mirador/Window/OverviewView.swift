import MiradorCore
import SwiftUI

/// « Vue d’ensemble », the control tower: what waits for the user (one strip per request, most
/// recent first), the day's timeline (« Journée »), the sessions of the last days in a table,
/// the editor windows of the workspaces (live thumbnails), every workspace in a compact list,
/// and the sessions no workspace covers (« Non classé »; the one-off ones are not there). Long
/// lists go by pages, so the page keeps a size one can take in at a glance.
struct OverviewView: View {
    let pending: [RequestView]
    let pendingLabel: String
    let workspaces: [WorkspaceView]
    let sessions: [SessionView]
    /// For durations and « il y a 4 min ».
    var now: Int64 = currentTimeMs()
    var isDetecting = false
    let onRequest: (RequestView, RequestAction) -> Void
    let onOpenWorkspace: (Int64) -> Void
    var onOpenSession: (String) -> Void = { _ in }
    /// A session's row: its conversation in the chat (⌘K).
    var onOpenConversation: (String) -> Void = { _ in }
    let onDetect: () -> Void
    /// Right click on a workspace: pin, open in Cursor, hide.
    var workspaceActions = WorkspaceActions()
    /// « Créer un workspace » on a session of « Non classé » (its id).
    var onCreateWorkspace: (String) -> Void = { _ in }
    /// « Ponctuelle » on a session no workspace covers, and back.
    var oneOffActions = OneOffActions()
    /// Set when « Vignettes en direct » is off: a button in the section turns it on.
    var onShowThumbnails: (() -> Void)?
    /// « Journée »: the core's timeline of the day; no section without a row.
    var day: DayTimelineView?
    /// The section the sidebar asked for.
    var jump: OverviewJump?
    /// Once scrolled to: the jump is forgotten, so coming back to the page does not scroll again.
    var onJumped: () -> Void = {}
    /// The page of each long list, kept by the window (`WindowState`); the page's own otherwise.
    var pages: Binding<ListPages>?

    /// The filters of the workspaces, kept between launches (the text is not).
    @AppStorage("overview.filter.state") private var stateFilter = OverviewStateFilter.all
    /// A client's name; "" for every client, `OverviewView.noClient` for those without one.
    @AppStorage("overview.filter.client") private var clientFilter = ""
    /// Shared with the sidebar.
    @AppStorage(WorkspaceTagFilter.key) private var tagFilter = ""
    @State private var textFilter = ""
    @State private var width: CGFloat = 1100
    /// The tallest the list of workspaces has been since the page opened. It keeps that room under
    /// a filter that shortens it: a page suddenly shorter would scroll on its own.
    @State private var tallestList: CGFloat = 0
    @State private var ownPages = ListPages()
    /// « Renommer… » and « Épingler » on a session (core `session_names`, `pins`).
    @Environment(\.sessionNaming) private var naming
    @State private var renaming = SessionRenaming()
    /// The previews' session in « Renommer… ».
    var previewRenaming: String? = nil

    static let noClient = "\u{0}none"

    /// Rows a page of each list holds.
    private enum PageSize {
        static let pending: UInt32 = 4
        static let sessions: UInt32 = 10
        static let workspaces: UInt32 = 12
        static let unsorted: UInt32 = 6
    }

    private var listPages: Binding<ListPages> { pages ?? $ownPages }

    var body: some View {
        ScrollViewReader { proxy in
            WindowPage {
                EmptyView()
            } content: {
                content
            }
            .task(id: jump) {
                guard let jump else { return }
                // After the page's first layout when it was just opened.
                try? await Task.sleep(for: .milliseconds(60))
                withAnimation(.easeOut(duration: 0.25)) {
                    proxy.scrollTo(jump.anchor, anchor: .top)
                }
                onJumped()
            }
        }
    }

    /// The page without its scroll view, for the previews.
    var pageBody: some View {
        WindowPage {
            EmptyView()
        } content: {
            content
        }
        .pageBody
        // As tall as in the scroll view: the list's `minHeight` would let the window squeeze it.
        .fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder
    private var content: some View {
        VStack(alignment: .leading, spacing: 40) {
            PlanAlertNote()
            if !pending.isEmpty {
                pendingSection
                    .id(OverviewAnchor.pending)
            }
            if let day, !day.rows.isEmpty {
                DaySection(day: day, width: width, onOpenWorkspace: onOpenWorkspace, pages: listPages)
            }
            if !sessions.isEmpty {
                sessionsSection
                    .id(OverviewAnchor.sessions)
            }
            workspacesSection
            unsortedSection
                .id(OverviewAnchor.unsorted)
        }
        .padding(.top, Theme.Space.s4)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }

    // MARK: En attente

    private var pendingSection: some View {
        let page = listPages.wrappedValue.slice(pending, list: "pending", size: PageSize.pending)
        return ControlSection(title: tr("En attente"), count: pending.count) {
            HStack(spacing: Theme.Space.s3) {
                if let oldest = pending.map(\.receivedAt).min() {
                    Text(tr("La plus ancienne \(timeAgo(nowMs: now, atMs: oldest))"))
                }
                pageControl(page.slice, list: "pending")
            }
        } content: {
            RequestGrid(
                requests: page.items,
                workspaces: workspaces,
                sessions: sessions,
                now: now,
                onRequest: onRequest,
                onOpenWorkspace: onOpenWorkspace
            )
        }
    }

    // MARK: Sessions

    private var sessionsSection: some View {
        let page = listPages.wrappedValue.slice(sortedSessions, list: "sessions", size: PageSize.sessions)
        return ControlSection(title: tr("Sessions"), count: sessions.count) {
            pageControl(page.slice, list: "sessions")
        } content: {
            // The row opens the conversation; the callsign, its workspace. A right click on a
            // session without a workspace: « Ponctuelle », a workspace for its folder.
            ControlTable(rows: page.items, onSelect: { session in
                if !isRenaming(session) { onOpenConversation(session.sessionId) }
            }, note: {
                AnyView(SessionRowNotes(sessionId: $0.sessionId, leading: StripTab.width, proposesNextTask: true))
            }) { session in
                sessionCells(session)
            } menu: { session in
                SessionNamingMenu(
                    isPinned: session.pinned,
                    onRename: session.readOnly ? nil : { renaming.sessionId = session.sessionId },
                    onSetPinned: { naming.setPinned(session.sessionId, $0) }
                )
                if session.workspaceId == nil {
                    Divider()
                    UnsortedSessionMenu(session: session, actions: oneOffActions, onCreateWorkspace: onCreateWorkspace)
                }
            }
        }
        .onChange(of: sessions.map(\.title)) {
            renaming.received(Dictionary(sessions.map { ($0.sessionId, $0.title) }) { first, _ in first })
        }
    }

    private func isRenaming(_ session: SessionView) -> Bool {
        (renaming.sessionId ?? previewRenaming) == session.sessionId
    }

    /// The session's title, its pin and its bookmark; a field while « Renommer… ».
    @ViewBuilder
    private func titleLine(_ session: SessionView) -> some View {
        if isRenaming(session) {
            SessionRenameField(
                title: sessionTitle(session),
                onCommit: { name in
                    renaming.end(session.sessionId, written: naming.rename(session.sessionId, name), was: session.title)
                },
                onCancel: { renaming.end(session.sessionId, written: nil, was: session.title) }
            )
        } else {
            Text(sessionTitle(session))
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
            SessionMarks(pinned: session.pinned, bookmarked: session.bookmarked)
        }
    }

    /// The core's order: what waits first, then by the user's last message (Claude's activity
    /// does not move a row).
    private var sortedSessions: [SessionView] { sessions }

    /// The columns that fit: the action, cost, duration and editor go first when narrow.
    private var showsWideColumns: Bool { width >= 980 }
    private var showsMediumColumns: Bool { width >= 760 }

    @ViewBuilder
    private func sessionCells(_ session: SessionView) -> some View {
        let isWaiting = session.state == .waiting
        let callsign = CallsignCell(text: session.callsign.isEmpty ? "—" : session.callsign, isWaiting: isWaiting)
        if let workspaceId = session.workspaceId {
            Button { onOpenWorkspace(workspaceId) } label: {
                callsign.contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .pointerStyle(.link)
            .help(tr("Ouvrir la page du workspace"))
        } else {
            callsign
        }
        // « Ponctuelle » and the tool's name go before the summary, whose end may be cut, not
        // after the title; after the title when there is no summary column.
        HStack(spacing: Theme.Space.s2) {
            titleLine(session)
            if !showsWideColumns {
                if let agent = session.agentLabel { AgentMark(name: agent) }
                if session.mode == .fullAccess { FullAccessMark() }
                if session.oneOff { OneOffMark() }
            }
        }
        .padding(.horizontal, Theme.Space.s4)
        .frame(maxWidth: .infinity, alignment: .leading)
        if showsWideColumns {
            HStack(spacing: Theme.Space.s2) {
                if let agent = session.agentLabel { AgentMark(name: agent) }
                if session.mode == .fullAccess { FullAccessMark() }
                if session.oneOff { OneOffMark() }
                Text(session.summary ?? "")
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(1)
            }
            .padding(.horizontal, Theme.Space.s3)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        HStack(spacing: Theme.Space.s2) {
            StateGlyph(state: session.state, size: 11)
            Text(session.stateLabel)
                .font(.system(size: 12))
                .foregroundStyle(isWaiting ? Palette.signalText : (session.state == .idle ? Palette.ink3 : Palette.ink2))
                .lineLimit(1)
        }
        .padding(.horizontal, Theme.Space.s3)
        .frame(width: 112, alignment: .leading)
        figure(session.tokens?.totalShort ?? "—", width: 72, ink: Palette.ink)
        if showsMediumColumns {
            figure(session.tokens?.costShort ?? "—", width: 112, ink: Palette.ink2)
            figure(session.elapsedLabel(now: now), width: 84, ink: Palette.ink2)
        }
        if showsWideColumns {
            Text(session.hostName ?? session.opensIn)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .padding(.horizontal, Theme.Space.s3)
                .frame(width: 88, alignment: .leading)
        }
    }

    private func figure(_ text: String, width: CGFloat, ink: Color) -> some View {
        Text(text)
            .font(.system(size: 12, design: .monospaced))
            .foregroundStyle(ink)
            .lineLimit(1)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: width, alignment: .trailing)
    }

    /// The session's own title (the name just written until the core carries it); from an
    /// older core, the session part of « Projet · session », else the whole label.
    private func sessionTitle(_ session: SessionView) -> String {
        if !session.title.isEmpty { return renaming.title(session.sessionId, session.title) }
        let split = WindowWords.split(label: session.label, knownNames: workspaces.map(\.name))
        return split.session ?? session.label
    }

    // MARK: Workspaces

    /// The editor windows, the filters, then the list. The filters act on the list alone, under
    /// them: nothing above them moves, they stay under the pointer from one choice to the next.
    private var workspacesSection: some View {
        let page = listPages.wrappedValue.slice(shownWorkspaces, list: "workspaces", size: PageSize.workspaces)
        let windows = tiles(of: Array(orderedWorkspaces.prefix(Int(PageSize.workspaces))))
        return ControlSection(title: tr("Workspaces"), count: workspaces.isEmpty ? nil : workspaces.count) {
            HStack(spacing: Theme.Space.s3) {
                if let onShowThumbnails, !workspaces.isEmpty {
                    Button(action: onShowThumbnails) {
                        Label(tr("Afficher les fenêtres des éditeurs"), systemImage: "macwindow")
                    }
                    .buttonStyle(.window(.quiet, size: .sm))
                    .help(tr("Une vignette de la fenêtre de l’éditeur de chaque workspace, rafraîchie quand Mirador est visible. Demande l’autorisation d’enregistrer l’écran."))
                } else if !windows.isEmpty {
                    Text(tr("Vignettes en direct des fenêtres ouvertes"))
                }
                pageControl(page.slice, list: "workspaces")
            }
            // The pages' arrows come and go with the filters: the header keeps their height.
            .frame(minHeight: Theme.Size.controlSm)
        } content: {
            if workspaces.isEmpty {
                emptyWorkspaces
            } else {
                VStack(alignment: .leading, spacing: Theme.Space.s4) {
                    if !windows.isEmpty {
                        tileGrid(windows)
                    }
                    filterBar
                    VStack(spacing: 0) {
                        if page.items.isEmpty {
                            noMatch
                        } else {
                            workspaceTable(page.items)
                        }
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { tallestList = max(tallestList, $0) }
                    .frame(minHeight: tallestList, alignment: .top)
                }
            }
        }
        .onChange(of: filterKey) { listPages.wrappedValue.reset("workspaces") }
    }

    /// The filters together: another choice goes back to the first page.
    private var filterKey: String {
        [stateFilter.rawValue, clientFilter, tagFilter, textFilter].joined(separator: "\u{1}")
    }

    /// The control of a list's pages, in its section's header.
    private func pageControl(_ slice: PageSlice, list: String) -> some View {
        PageControl(slice: slice) { page in
            withAnimation(.easeOut(duration: 0.15)) {
                listPages.wrappedValue.show(page, of: list)
            }
        }
    }

    private var emptyWorkspaces: some View {
        HStack(spacing: Theme.Space.s3) {
            VStack(alignment: .leading, spacing: 2) {
                Text(tr("Aucun workspace pour l’instant"))
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.ink)
                Text(tr("Mirador les trouve dans les dossiers récents de Cursor et de Claude Code."))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
            }
            Spacer(minLength: Theme.Space.s3)
            DetectButton(isDetecting: isDetecting, action: onDetect)
        }
        .padding(Theme.Space.s4)
        .controlPanel()
    }

    private var noMatch: some View {
        HStack(spacing: Theme.Space.s3) {
            Text(tr("Les filtres cachent tous les workspaces."))
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink2)
            Spacer(minLength: Theme.Space.s3)
            Button(tr("Effacer les filtres"), action: clearFilters)
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
        }
        .padding(Theme.Space.s4)
        .controlPanel()
    }

    /// Among these workspaces, those whose editor window has a live picture, in the same order.
    private func tiles(of workspaces: [WorkspaceView]) -> [WorkspaceView] {
        let service = ThumbnailService.shared
        guard service.isEnabled else { return [] }
        return workspaces.filter { service.thumbnails[$0.id] != nil }
    }

    private func tileGrid(_ tiles: [WorkspaceView]) -> some View {
        CardGrid(minimumWidth: 220, spacing: Theme.Space.s4) {
            ForEach(tiles, id: \.id) { workspace in
                WorkspaceTile(workspace: workspace, actions: workspaceActions) { onOpenWorkspace(workspace.id) }
            }
        }
    }

    private func workspaceTable(_ rows: [WorkspaceView]) -> some View {
        ControlTable(rows: rows, rowHeight: 52, onSelect: { onOpenWorkspace($0.id) }) { workspace in
            workspaceCells(workspace)
        }
    }

    @ViewBuilder
    private func workspaceCells(_ workspace: WorkspaceView) -> some View {
        CallsignCell(text: workspace.callsign, isWaiting: workspace.state == .waiting)
            .workspaceMenu(workspace, actions: workspaceActions)
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: Theme.Space.s2) {
                Text(workspace.name)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                if workspace.pinned {
                    Image(systemName: "pin.fill")
                        .font(.system(size: 9))
                        .foregroundStyle(Palette.ink3)
                        .accessibilityLabel(tr("Épinglé"))
                }
            }
            if let client = workspace.client, !client.isEmpty {
                Text(client)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
            }
        }
        .padding(.horizontal, Theme.Space.s4)
        .frame(maxWidth: .infinity, alignment: .leading)
        if showsMediumColumns {
            Text(workspace.foldersLabel.isEmpty ? workspace.reposLabel : workspace.foldersLabel)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .truncationMode(.middle)
                .padding(.horizontal, Theme.Space.s3)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        VStack(alignment: .leading, spacing: Theme.Space.s1) {
            HStack(spacing: Theme.Space.s2) {
                StateGlyph(state: workspace.state, size: 11)
                Text(workspace.badgeLabel)
                    .font(.system(size: 12))
                    .foregroundStyle(workspace.state == .waiting ? Palette.signalText : Palette.ink2)
                    .lineLimit(1)
            }
            // « En cours » of its newest STATUS.md under its state's word, not its glyph: the
            // gauge and « 3/7 »; a click shows every task under way and its steps (TaskProgress.swift).
            let tasks = workspace.overviewTasks
            if !tasks.isEmpty {
                TaskProgressButton(tasks: tasks, isInRow: true)
                    .padding(.leading, StateGlyph.box(for: 11) + Theme.Space.s2)
            }
        }
        .padding(.horizontal, Theme.Space.s3)
        .frame(width: 124, alignment: .leading)
        if showsWideColumns {
            Text(sessionCount(of: workspace))
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
                .padding(.horizontal, Theme.Space.s3)
                .frame(width: 120, alignment: .leading)
            Text(workspace.activityLabel)
                .font(.system(size: 12).monospacedDigit())
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .padding(.horizontal, Theme.Space.s3)
                .frame(width: 120, alignment: .leading)
        }
        EditorIconButton(
            editorName: workspace.editorName,
            bundleIdentifier: workspace.editorBundleIdentifier,
            isOpen: ThumbnailService.shared.openWorkspaces.contains(workspace.id)
        ) { workspaceActions.open(workspace.id) }
            .fixedSize()
            .padding(.leading, Theme.Space.s2)
            .padding(.trailing, Theme.Space.s3)
    }

    /// « 2 sessions », « Aucune session ».
    private func sessionCount(of workspace: WorkspaceView) -> String {
        let count = sessions.count { $0.workspaceId == workspace.id }
        if count == 0 { return tr("Aucune session") }
        return tr(count, one: "\(count) session", other: "\(count) sessions")
    }

    /// What waits first, then what runs, then what an editor window shows, then the rest; the
    /// core's order within each (the pinned ones, then the user's last message). The core
    /// decides (`overview_order`); the app only knows which windows are open.
    private var orderedWorkspaces: [WorkspaceView] {
        let open = ThumbnailService.shared.openWorkspaces
        let items = workspaces.map { workspace in
            OverviewOrderItem(
                waits: workspace.waitingCount > 0 || workspace.state == .waiting,
                runs: workspace.runningCount > 0,
                open: open.contains(workspace.id)
            )
        }
        return overviewOrder(items: items).compactMap { index in
            workspaces.indices.contains(Int(index)) ? workspaces[Int(index)] : nil
        }
    }

    // MARK: Filters

    /// State, tag, client and text, over the list of workspaces.
    @ViewBuilder
    private var filterBar: some View {
        if workspaces.count > 4 {
            HStack(spacing: Theme.Space.s2) {
                // The states some workspace is in, whatever the other filters: « En cours 0 » under
                // a client, rather than a segment less and the others moved.
                SegmentedControl(
                    label: tr("État"),
                    options: OverviewStateFilter.allCases
                        .filter { filter in
                            filter == stateFilter || workspaces.contains { filter.matches($0.state) }
                        }
                        .map { filter in (filter, filter.title(count: filter == .all ? nil : count(of: filter))) },
                    selection: stateFilter
                ) { stateFilter = $0 }
                if !tags.isEmpty {
                    tagMenu
                }
                if !clients.isEmpty {
                    clientMenu
                }
                Spacer(minLength: Theme.Space.s2)
                OverviewTextFilter(text: $textFilter)
            }
        }
    }

    private var tagMenu: some View {
        Menu {
            TagFilterMenuItems(tags: tags, filter: $tagFilter)
        } label: {
            Label(WorkspaceTagFilter.label(tagFilter), systemImage: "tag")
        }
        .menuStyle(.button)
        .buttonStyle(.window(tagFilter.isEmpty ? .secondary : .accent, size: .sm))
        .fixedSize()
        .help(tr("Filtrer par tag (la barre latérale suit)"))
    }

    /// The tags of every workspace, by name.
    private var tags: [String] {
        WorkspaceTags.merged(workspaces.flatMap(\.tags))
    }

    private var clientMenu: some View {
        Menu {
            Button(tr("Tous les clients")) { clientFilter = "" }
            Divider()
            ForEach(clients, id: \.self) { client in
                Button(client) { clientFilter = client }
            }
            if workspaces.contains(where: { clientName($0) == nil }) {
                Divider()
                Button(tr("Sans client")) { clientFilter = Self.noClient }
            }
        } label: {
            Label(clientLabel, systemImage: "person.2")
        }
        .menuStyle(.button)
        .buttonStyle(.window(clientFilter.isEmpty ? .secondary : .accent, size: .sm))
        .fixedSize()
        .help(tr("Filtrer par client"))
    }

    private var clientLabel: String {
        switch clientFilter {
        case "": tr("Tous les clients")
        case Self.noClient: tr("Sans client")
        default: clientFilter
        }
    }

    /// The clients of the workspaces, by name.
    private var clients: [String] {
        Array(Set(workspaces.compactMap(clientName)))
            .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    private func clientName(_ workspace: WorkspaceView) -> String? {
        guard let client = workspace.client?.trimmingCharacters(in: .whitespaces), !client.isEmpty else { return nil }
        return client
    }

    private func count(of filter: OverviewStateFilter) -> Int {
        workspaces.count { filter.matches($0.state) && matchesClient($0) && WorkspaceTagFilter.matches($0, tagFilter) }
    }

    private func matchesClient(_ workspace: WorkspaceView) -> Bool {
        switch clientFilter {
        case "": true
        case Self.noClient: clientName(workspace) == nil
        default: clientName(workspace) == clientFilter
        }
    }

    /// Every word typed starts a word of the name, the client or a folder; case and accents
    /// ignored.
    private func matchesText(_ workspace: WorkspaceView) -> Bool {
        let words = Self.fold(textFilter).split(whereSeparator: \.isWhitespace)
        guard !words.isEmpty else { return true }
        let haystack = Self.fold(([workspace.name, workspace.client ?? "", workspace.reposLabel] + workspace.folders).joined(separator: " "))
        return words.allSatisfy { haystack.contains($0) }
    }

    private static func fold(_ text: String) -> String {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
    }

    private var shownWorkspaces: [WorkspaceView] {
        orderedWorkspaces.filter {
            stateFilter.matches($0.state) && matchesClient($0) && WorkspaceTagFilter.matches($0, tagFilter) && matchesText($0)
        }
    }

    private func clearFilters() {
        stateFilter = .all
        clientFilter = ""
        tagFilter = ""
        textFilter = ""
    }

    // MARK: Non classé

    /// Sessions of the last days in a folder no workspace covers, but the one-off ones.
    private var unsortedSessions: [SessionView] {
        sessions.filter { $0.workspaceId == nil && !$0.oneOff }
    }

    /// « Non classé » : a strip per session, its folder as callsign, a way to make a workspace
    /// of it, or to leave it aside (« Ponctuelle »).
    @ViewBuilder
    private var unsortedSection: some View {
        if !unsortedSessions.isEmpty {
            let page = listPages.wrappedValue.slice(unsortedSessions, list: "unsorted", size: PageSize.unsorted)
            ControlSection(title: tr("Non classé"), count: unsortedSessions.count) {
                pageControl(page.slice, list: "unsorted")
            } content: {
                VStack(alignment: .leading, spacing: Theme.Space.s3) {
                    ForEach(page.items, id: \.sessionId) { session in
                        unsortedStrip(session)
                    }
                    HelpText(tr("Ces sessions tournent dans un dossier qu’aucun workspace ne couvre. Le nouveau workspace prend le dépôt git du dossier. Une session ponctuelle quitte cette liste sans workspace ; ses demandes arrivent toujours dans l’encoche."))
                }
            }
        }
    }

    private func unsortedStrip(_ session: SessionView) -> some View {
        Strip(
            tab: StripTab(callsign: session.callsign, tone: .quiet),
            contentPadding: EdgeInsets(top: Theme.Space.s3, leading: 20, bottom: Theme.Space.s3, trailing: 20)
        ) {
            HStack(spacing: Theme.Space.s4) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: Theme.Space.s2) {
                        Text(sessionTitle(session))
                            .font(.system(size: 13, weight: .medium))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                        if let agent = session.agentLabel { AgentMark(name: agent) }
                        if session.mode == .fullAccess { FullAccessMark() }
                    }
                    Text(unsortedLine(session))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Spacer(minLength: Theme.Space.s3)
                oneOffMenu(session)
                Button(tr("Créer un workspace")) { onCreateWorkspace(session.sessionId) }
                    .buttonStyle(.window(.secondary, size: .sm))
                    .fixedSize()
                    .help(tr("Créer un workspace pour ce dossier"))
            }
        }
    }

    /// « Ponctuelle ▾ » : this session only, or every session of its folder.
    private func oneOffMenu(_ session: SessionView) -> some View {
        Menu {
            Button(tr("Cette session seulement")) { oneOffActions.setOneOff(session.sessionId, true) }
            Button(tr("Toujours ponctuel dans ce dossier")) { oneOffActions.keepFolder(session.sessionId) }
        } label: {
            HStack(spacing: 5) {
                Text(tr("Ponctuelle"))
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .semibold))
            }
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.window(.secondary, size: .sm))
        .fixedSize()
        .help(tr("Sortir cette session de « Non classé » sans créer de workspace"))
        .accessibilityLabel(tr("Ponctuelle"))
    }

    /// « ~/scripts · Ghostty · En cours · 0,2 M tokens ».
    private func unsortedLine(_ session: SessionView) -> String {
        var parts = [session.folder]
        if let host = session.hostName { parts.append(host) }
        parts.append(session.stateLabel)
        if let tokens = session.tokens { parts.append(tokens.totalLabel) }
        return parts.joined(separator: " · ")
    }
}

/// « Ponctuelle » on a session no workspace covers (core `one_off`): out of « Non classé »
/// without a workspace; its requests still reach the notch.
struct OneOffActions {
    /// « Marquer ponctuelle » (true) or « Remettre dans Non classé » (false).
    var setOneOff: (String, Bool) -> Void = { _, _ in }
    /// « Toujours ponctuel dans ce dossier ».
    var keepFolder: (String) -> Void = { _ in }
}

/// The right-click menu of a session without a workspace.
struct UnsortedSessionMenu: View {
    let session: SessionView
    let actions: OneOffActions
    let onCreateWorkspace: (String) -> Void

    var body: some View {
        if session.oneOff {
            Button(tr("Remettre dans Non classé"), systemImage: "tray") {
                actions.setOneOff(session.sessionId, false)
            }
        } else {
            Button(tr("Marquer ponctuelle"), systemImage: "checkmark.circle") {
                actions.setOneOff(session.sessionId, true)
            }
            Button(tr("Toujours ponctuel dans ce dossier"), systemImage: "folder") {
                actions.keepFolder(session.sessionId)
            }
        }
        Divider()
        Button(tr("Créer un workspace pour ce dossier"), systemImage: "folder.badge.plus") {
            onCreateWorkspace(session.sessionId)
        }
    }
}

/// « Ponctuelle » beside a session's title: no workspace, on purpose.
struct OneOffMark: View {
    var body: some View {
        Text(tr("Ponctuelle"))
            .font(.system(size: 11, weight: .medium))
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .padding(.horizontal, 7)
            .frame(height: 18)
            .background(Capsule().strokeBorder(Palette.line, lineWidth: 1))
            .fixedSize()
    }
}

/// The requests as strips, one under the other, fading out once answered.
struct RequestGrid: View {
    let requests: [RequestView]
    let workspaces: [WorkspaceView]
    /// For each request's figures.
    var sessions: [SessionView] = []
    var now: Int64 = currentTimeMs()
    /// Links each strip's title to its workspace page (overview only).
    var linksToWorkspace = true
    let onRequest: (RequestView, RequestAction) -> Void
    let onOpenWorkspace: (Int64) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            ForEach(requests, id: \.id) { request in
                strip(for: request)
                    .transition(.opacity)
            }
        }
        .animation(.easeOut(duration: 0.2), value: requests.map(\.id))
    }

    private func strip(for request: RequestView) -> some View {
        let workspace = request.workspaceId.flatMap { id in workspaces.first { $0.id == id } }
        return WindowRequestCard(
            request: request,
            client: workspace?.client,
            session: sessions.first { $0.sessionId == request.sessionId },
            now: now,
            onSelectWorkspace: linksToWorkspace ? workspace.map { found in { onOpenWorkspace(found.id) } } : nil,
            onAction: { onRequest(request, $0) }
        )
    }
}

/// « Détecter les workspaces » : reads the editors' recent folders again.
struct DetectButton: View {
    let isDetecting: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            if isDetecting {
                HStack(spacing: 6) {
                    BusyIndicator()
                    Text(tr("Lecture…"))
                }
            } else {
                Label(tr("Détecter les workspaces"), systemImage: "arrow.clockwise")
            }
        }
        .buttonStyle(.window(.secondary, size: .sm))
        .disabled(isDetecting)
        .fixedSize()
    }
}

/// The state filter of the overview's cards.
enum OverviewStateFilter: String, CaseIterable {
    case all, running, review, idle, error

    func matches(_ state: SessionState) -> Bool {
        switch self {
        case .all: true
        case .running: state == .running
        case .review: state == .review
        case .idle: state == .idle
        case .error: state == .error
        }
    }

    /// « En cours 3 ».
    func title(count: Int?) -> String {
        let word = switch self {
        case .all: tr("Tous")
        case .running: tr("En cours")
        case .review: tr("À relire")
        case .idle: tr("Au repos")
        case .error: tr("Erreur")
        }
        return count.map { "\(word) \($0)" } ?? word
    }
}

/// The overview's text filter: a small capsule field.
private struct OverviewTextFilter: View {
    @Binding var text: String
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @FocusState private var isFocused: Bool

    private var prompt: String { tr("Filtrer") }

    var body: some View {
        HStack(spacing: 5) {
            Image(systemName: "line.3.horizontal.decrease")
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(Palette.ink3)
            if drawsFieldsAsText {
                Text(text.isEmpty ? prompt : text)
                    .font(.calloutText)
                    .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(prompt, text: $text, prompt: Text(prompt).foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink)
                    .focused($isFocused)
                    .onExitCommand { text = "" }
                    .accessibilityLabel(tr("Filtrer les workspaces"))
            }
            if !text.isEmpty {
                Button {
                    text = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                }
                .buttonStyle(.plain)
                .help(tr("Effacer"))
                .accessibilityLabel(tr("Effacer le filtre"))
            }
        }
        .padding(.horizontal, 9)
        .settlesSmallText()
        .frame(width: 180, height: 28)
        .background(Capsule().fill(isFocused ? Palette.card : Palette.controlFill))
        .overlay {
            if isFocused {
                Capsule().strokeBorder(Palette.focusRing, lineWidth: 1)
            }
        }
        .onOutsideClick { isFocused = false }
    }
}

