import AppKit
import MiradorCore
import SwiftUI

/// What a click on the Linear page does. The previews leave them empty.
struct LinearActions {
    /// An issue no workspace took: the user picks one (issue id, workspace id).
    var pick: (String, Int64) -> Void = { _, _ in }
    /// « Lancer avec Claude » (issue, workspace).
    var launch: (LinearIssueView, Int64) -> Void = { _, _ in }
    /// « Ouvrir dans Cursor » on the session linked to an issue.
    var openSession: (String) -> Void = { _ in }
    /// The issue in the embedded Linear.
    var showInLinear: (String) -> Void = { _ in }
    /// A pull request, or the issue, in the default browser.
    var openInBrowser: (String) -> Void = { _ in }
    var refresh: () -> Void = {}
    /// Other filters, another order.
    var show: (LinearShown) -> Void = { _ in }
    /// The end of a column (its key) was reached: its next page.
    var loadMore: (String) -> Void = { _ in }
    /// An issue dropped in another column, or « Passer en » (issue, column key): Linear too.
    var move: (LinearIssueView, String) -> Void = { _, _ in }
    /// « Ajouter un workspace Linear »: the dialog for its key.
    var addKey: () -> Void = {}
    var openSettings: () -> Void = {}
}

/// The Linear page (charter: « tableau ou liste, contrôle segmenté »): the issues of the Linear
/// workspaces read, one column per state as in Linear (each scrolls on its own and reads its next
/// page at its end), or in one list by state, or Linear itself (`web`). An issue dropped in another
/// column changes state in Linear. Every word comes from the core.
struct LinearPage<Web: View>: View {
    /// nil until the core has started.
    let board: LinearBoardView?
    @Binding var layout: LinearLayout
    let workspaces: [WorkspaceView]
    var picks: [String: Int64] = [:]
    var launching: Set<String> = []
    var shown = LinearShownPreference.everything
    var actions = LinearActions()
    @ViewBuilder var web: () -> Web

    /// The list scrolled under the header: the line that closes it shows.
    @State private var isScrolled = false

    var body: some View {
        // One header for the three layouts, outside the branch below: a selector rebuilt along
        // with the embedded Linear would show up already on « Linear » instead of sliding to it.
        VStack(alignment: .leading, spacing: 0) {
            headerBar
            Rectangle()
                .fill(Palette.line)
                .frame(height: 0.5)
                .opacity(layout == .web || (layout == .list && isScrolled) ? 1 : 0)
            switch layout {
            case .web:
                web()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            case .board:
                boardPage
            case .list:
                ScrollView {
                    listPage
                }
                .scrollContentBackground(.hidden)
                .onScrollGeometryChange(for: Bool.self) { geometry in
                    geometry.contentOffset.y + geometry.contentInsets.top > 1
                } action: { _, scrolled in
                    isScrolled = scrolled
                }
                .onDisappear { isScrolled = false }
            }
        }
        .background(layout == .web ? Palette.paper : .clear)
    }

    /// The page without its list's scroll view, for the previews (the columns draw as clips there).
    var pageBody: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerBar
            if layout == .list {
                // At its own height, as in its scroll view.
                listPage
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                boardPage
            }
        }
    }

    /// The header where `WindowPage` puts it, above what scrolls.
    private var headerBar: some View {
        header
            .frame(maxWidth: Self.maxWidth, alignment: .leading)
            .padding(.top, Theme.Space.s2)
            .padding(.horizontal, Theme.Space.s6)
            .padding(.bottom, Theme.Space.s3)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// The filters, then the columns over the rest of the page: they scroll sideways, each one
    /// down on its own.
    @ViewBuilder
    private var boardPage: some View {
        if let board, board.connected {
            VStack(alignment: .leading, spacing: 0) {
                controls(board)
                    .frame(maxWidth: Self.maxWidth, alignment: .leading)
                    .padding(.top, 22 - Theme.Space.s3)
                    .padding(.horizontal, Theme.Space.s6)
                    .padding(.bottom, Theme.Space.s4)
                    .frame(maxWidth: .infinity, alignment: .leading)
                LinearBoard(
                    board: board, workspaces: workspaces, picks: picks, launching: launching, actions: actions)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            }
            .frame(maxHeight: .infinity, alignment: .top)
        } else {
            emptyState
                .padding(.horizontal, Theme.Space.s6)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    /// The list; the top padding completes the 22 pt of a page's sections.
    private var listPage: some View {
        VStack(alignment: .leading, spacing: 22) {
            if let board, board.connected {
                controls(board)
                LinearList(board: board, workspaces: workspaces, picks: picks, launching: launching, actions: actions)
            } else {
                emptyState
            }
        }
        .frame(maxWidth: Self.maxWidth, alignment: .leading)
        .padding(.top, 22 - Theme.Space.s3)
        .padding(.horizontal, Theme.Space.s6)
        .padding(.bottom, 28)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    /// As `WindowPage`.
    private static var maxWidth: CGFloat { 1600 }

    private var isConnected: Bool { board?.connected ?? false }

    /// The toolbar already says « Linear »: here, what the page shows and how.
    private var header: some View {
        HStack(alignment: .center, spacing: Theme.Space.s3) {
            if let subtitle = board?.subtitle, !subtitle.isEmpty {
                Text(subtitle)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            Spacer(minLength: Theme.Space.s3)
            // Before the selector: they come and go without moving it.
            if isConnected, layout != .web {
                Button(action: actions.addKey) {
                    Label(tr("Ajouter un workspace Linear"), systemImage: "plus")
                }
                .buttonStyle(.window(.secondary))
                .fixedSize()
                .help(tr("La clé personnelle d’un autre workspace Linear : ses issues s’ajoutent à cette page."))
                Button(action: actions.refresh) {
                    if board?.syncing == true {
                        BusyIndicator(size: 12)
                    } else {
                        Image(systemName: "arrow.clockwise")
                            .font(.system(size: 13))
                    }
                }
                .buttonStyle(.window(.secondary))
                .disabled(board?.syncing == true)
                .help(tr("Relire les issues dans Linear."))
                .accessibilityLabel(tr("Actualiser"))
            }
            SegmentedControl(
                label: tr("Affichage"),
                options: LinearLayout.allCases.map { ($0, $0.title) },
                selection: layout
            ) { layout = $0 }
        }
        .frame(minHeight: 30)
    }

    /// A reading that failed, then the filters.
    private func controls(_ board: LinearBoardView) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            if let error = board.error {
                LinearNotice(text: error)
            }
            LinearFilterBar(board: board, shown: shown, onChange: actions.show)
        }
    }

    private var emptyState: some View {
        LinearEmptyState(
            title: board?.emptyTitle ?? tr("Aucune clé Linear enregistrée."),
            message: board?.emptyMessage
                ?? tr("La clé personnelle Linear s’enregistre dans Réglages › Clés API."),
            onAddKey: board == nil ? nil : actions.addKey,
            onOpenSettings: actions.openSettings
        )
    }
}

// MARK: - Board

/// A column an issue can go to, for « Passer en ».
struct LinearMove: Hashable {
    let key: String
    let title: String
}

extension LinearIssueView {
    /// Done or canceled: dimmed, nothing to launch.
    var isClosed: Bool { stateKind == .completed || stateKind == .canceled }

    /// Under way in Linear: « Lancer avec Claude » moves to its menu.
    var isStarted: Bool { stateKind == .started }
}

extension LinearBoardView {
    /// The columns `issue` can go to, in the board's order, its own left out.
    func moves(for issue: LinearIssueView) -> [LinearMove] {
        columns
            .filter { $0.key != issue.column && issue.columns.contains($0.key) }
            .map { LinearMove(key: $0.key, title: $0.title) }
    }

    func issue(id: String) -> LinearIssueView? {
        for column in columns {
            if let issue = column.issues.first(where: { $0.id == id }) { return issue }
        }
        return nil
    }
}

/// The columns side by side, one per state as in Linear, at a fixed width: the board scrolls
/// sideways, each column down. A card dropped on a column its team has changes state.
private struct LinearBoard: View {
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let launching: Set<String>
    let actions: LinearActions

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips
    /// The issue being dragged (its id), set when the drag starts. Only read while a column is
    /// under the pointer: a drag let go elsewhere leaves it, the next one replaces it.
    @State private var dragged: String?
    /// The column under the pointer during a drag.
    @State private var target: String?

    static let columnWidth: CGFloat = 288

    var body: some View {
        if drawsScrollsAsClips {
            // Previews: the columns past the page's width are cut, as the scroll view would.
            Color.clear
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .overlay(alignment: .topLeading) {
                    columns.fixedSize(horizontal: true, vertical: false)
                }
                .clipped()
        } else {
            ScrollView(.horizontal) {
                columns
            }
            .scrollContentBackground(.hidden)
        }
    }

    private var columns: some View {
        HStack(alignment: .top, spacing: Theme.Space.s3) {
            ForEach(board.columns, id: \.key) { column in
                LinearBoardColumn(
                    column: column,
                    board: board,
                    workspaces: workspaces,
                    picks: picks,
                    launching: launching,
                    actions: actions,
                    dropState: dropState(of: column),
                    onDrag: { dragged = $0 }
                )
                .frame(width: Self.columnWidth)
                .frame(maxHeight: .infinity, alignment: .top)
                .modifier(LinearColumnDrop(isEnabled: !drawsScrollsAsClips) { ids in
                    drop(ids.first, on: column)
                } onTarget: { inside in
                    if inside {
                        target = column.key
                    } else if target == column.key {
                        target = nil
                    }
                })
            }
        }
        .padding(.horizontal, Theme.Space.s6)
        .padding(.bottom, Theme.Space.s4)
        .frame(maxHeight: .infinity, alignment: .top)
    }

    private func dropState(of column: LinearColumnView) -> LinearBoardColumn.DropState {
        guard target == column.key, let id = dragged, let issue = board.issue(id: id),
              issue.column != column.key
        else { return .none }
        return issue.columns.contains(column.key) ? .accepts : .refuses
    }

    private func drop(_ id: String?, on column: LinearColumnView) -> Bool {
        target = nil
        dragged = nil
        guard let id, let issue = board.issue(id: id), issue.column != column.key,
              issue.columns.contains(column.key)
        else { return false }
        actions.move(issue, column.key)
        return true
    }
}

/// A column: Linear's state (its mark, its name, how many issues are read), then its issues,
/// which scroll; at the end, the next page, read as it shows (« Voir plus » again after).
private struct LinearBoardColumn: View {
    enum DropState {
        case none
        /// A card of a team that has this state is over it.
        case accepts
        /// Over it, but the card's team has no such state.
        case refuses
    }

    let column: LinearColumnView
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let launching: Set<String>
    let actions: LinearActions
    let dropState: DropState
    let onDrag: (String) -> Void

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            LinearColumnHeader(column: column)
                .padding(.horizontal, 4)
            if drawsScrollsAsClips {
                cards
            } else {
                ScrollView(.vertical) {
                    cards
                }
                .scrollIndicators(.automatic)
                .scrollContentBackground(.hidden)
            }
        }
        .padding(4)
        .background {
            let shape = RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
            switch dropState {
            case .none:
                Color.clear
            case .accepts:
                shape.fill(Palette.runSoft)
                    .overlay(shape.strokeBorder(Palette.run, lineWidth: 1.5))
            case .refuses:
                shape.strokeBorder(Palette.line, style: StrokeStyle(lineWidth: 1, dash: [4, 3]))
            }
        }
        .animation(.easeOut(duration: 0.12), value: dropState)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(column.title)
    }

    private var cards: some View {
        LazyVStack(alignment: .leading, spacing: Theme.Space.s2) {
            if column.issues.isEmpty {
                LinearColumnEmpty(column: column)
            }
            ForEach(column.issues, id: \.id) { issue in
                LinearIssueCard(
                    issue: issue,
                    workspaces: workspaces,
                    picked: picks[issue.id],
                    isLaunching: launching.contains(issue.id),
                    moves: board.moves(for: issue),
                    actions: actions
                )
                .modifier(LinearCardDrag(id: issue.id, isEnabled: !drawsScrollsAsClips, onStart: onDrag))
            }
            if column.more, !column.issues.isEmpty {
                LinearMoreRow(isLoading: column.loading) { actions.loadMore(column.key) }
            }
        }
        .padding(.bottom, Theme.Space.s2)
    }
}

/// A card picked up: its issue's id goes with it. Not in the previews (the renderer cannot draw
/// a drag source).
private struct LinearCardDrag: ViewModifier {
    let id: String
    let isEnabled: Bool
    let onStart: (String) -> Void

    func body(content: Content) -> some View {
        if isEnabled {
            content.onDrag {
                onStart(id)
                return NSItemProvider(object: id as NSString)
            }
        } else {
            content
        }
    }
}

/// A column a card can be dropped on. Not in the previews (the renderer cannot draw a drop
/// target).
private struct LinearColumnDrop: ViewModifier {
    let isEnabled: Bool
    let onDrop: ([String]) -> Bool
    let onTarget: (Bool) -> Void

    func body(content: Content) -> some View {
        if isEnabled {
            content.dropDestination(for: String.self) { ids, _ in
                onDrop(ids)
            } isTargeted: { inside in
                onTarget(inside)
            }
        } else {
            content
        }
    }
}

/// A state's mark, its name and how many issues are read (« 50+ » while more wait in Linear).
private struct LinearColumnHeader: View {
    let column: LinearColumnView

    var body: some View {
        HStack(alignment: .center, spacing: Theme.Space.s2) {
            LinearStateIcon(kind: column.kind)
            Text(column.title)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
            Text(column.more ? "\(column.issues.count)+" : "\(column.issues.count)")
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink3)
            Spacer(minLength: 0)
        }
        .frame(height: 28)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// A column without issues: « Lecture… » while its first page comes, then why it is empty.
private struct LinearColumnEmpty: View {
    let column: LinearColumnView

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            if column.loading {
                BusyIndicator(size: 11)
            }
            Text(column.emptyLabel)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
        }
        .padding(.horizontal, 4)
        .frame(height: 28)
    }
}

/// The end of a column with more issues in Linear: its next page is read once it shows; « Voir
/// plus » asks again.
private struct LinearMoreRow: View {
    let isLoading: Bool
    let action: () -> Void

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            if isLoading {
                BusyIndicator(size: 11)
                Text(tr("Lecture…"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
            } else {
                Button(tr("Voir plus"), action: action)
                    .buttonStyle(.window(.quiet, size: .sm))
                    .fixedSize()
            }
        }
        .frame(maxWidth: .infinity, minHeight: 32)
        .onAppear {
            if !isLoading, !drawsScrollsAsClips { action() }
        }
    }
}

/// Linear's mark for a kind of state: dashed for the backlog, empty to do, half full under way,
/// a check once done, a cross when canceled.
struct LinearStateIcon: View {
    let kind: LinearStateKind
    var size: CGFloat = 12

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: size, weight: .medium))
            .foregroundStyle(color)
            .frame(width: size + 2, height: size + 2)
            .accessibilityHidden(true)
    }

    private var symbol: String {
        switch kind {
        case .triage: "arrow.left.arrow.right.circle"
        case .backlog: "circle.dashed"
        case .unstarted: "circle"
        case .started: "circle.lefthalf.filled"
        case .completed: "checkmark.circle.fill"
        case .canceled: "xmark.circle.fill"
        case .other: "circle"
        }
    }

    private var color: Color {
        switch kind {
        case .triage, .unstarted: Palette.ink2
        case .backlog, .canceled, .other: Palette.ink3
        case .started: Palette.run
        case .completed: Palette.done
        }
    }
}

/// An issue on the board, as a strip on a panel: its identifier in a sunken cell and who it is
/// assigned to, then the title, its labels, the workspace it goes to (a menu to change it), where
/// it stands, and « Lancer avec Claude » or the way to its session or pull request. Done and
/// canceled issues are dimmed.
struct LinearIssueCard: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    var picked: Int64?
    var isLaunching = false
    /// « Passer en »: the columns it can go to.
    var moves: [LinearMove] = []
    var actions = LinearActions()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                Text(issue.identifier)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink2)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .background { SunkenFill() }
                if let assignee = issue.assigneeName {
                    Label(assignee, systemImage: "person")
                        .labelStyle(.titleAndIcon)
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .padding(.horizontal, 10)
                }
                Spacer(minLength: 0)
            }
            .fixedSize(horizontal: false, vertical: true)
            Rectangle().fill(Palette.line).frame(height: 1)

            VStack(alignment: .leading, spacing: 10) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(issue.title)
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(3)
                        .fixedSize(horizontal: false, vertical: true)
                    LinearIssueFacts(issue: issue)
                }
                if !issue.labels.isEmpty {
                    LinearLabelChips(labels: issue.labels)
                }
                if !issue.isClosed {
                    FlowLayout(spacing: Theme.Space.s2, lineSpacing: Theme.Space.s2) {
                        LinearWorkspaceChip(
                            issue: issue,
                            workspaces: workspaces,
                            picked: picked,
                            onPick: { actions.pick(issue.id, $0) }
                        )
                        LinearIssueStatus(issue: issue)
                    }
                }
                LinearIssueAction(
                    issue: issue,
                    workspaces: workspaces,
                    picked: picked,
                    isLaunching: isLaunching,
                    actions: actions
                )
            }
            .padding(Theme.Space.s3)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .controlPanel()
        .opacity(issue.isClosed ? 0.72 : 1)
        .contextMenu {
            LinearIssueMenu(issue: issue, picked: picked, isLaunching: isLaunching, moves: moves, actions: actions)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(issue.identifier), \(issue.title)")
    }
}

/// An issue's labels, as Linear shows them: small outlined chips.
private struct LinearLabelChips: View {
    let labels: [String]

    var body: some View {
        FlowLayout(spacing: 4, lineSpacing: 4) {
            ForEach(labels, id: \.self) { label in
                Text(label)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(1)
                    .padding(.horizontal, 7)
                    .frame(height: 18)
                    .background(Capsule().strokeBorder(Palette.line, lineWidth: 1))
            }
        }
    }
}

/// The workspace an issue goes to, as a chip: its callsign, and a menu to send it elsewhere
/// (« Choisir un workspace », outlined, when none took it). Why this one shows on hover.
private struct LinearWorkspaceChip: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    let picked: Int64?
    let onPick: (Int64) -> Void

    /// The user's choice wins over the core's route.
    private var chosen: WorkspaceView? {
        guard let id = picked ?? issue.workspaceId else { return nil }
        return workspaces.first { $0.id == id }
    }

    private var others: [WorkspaceView] {
        let suggested = Set(issue.choices.map(\.id))
        return workspaces
            .filter { !suggested.contains($0.id) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    var body: some View {
        if issue.canLaunch {
            Menu {
                if !issue.choices.isEmpty {
                    Section(tr("Suggérés")) {
                        ForEach(issue.choices, id: \.id) { choice in
                            Button(choice.name) { onPick(choice.id) }
                        }
                    }
                }
                Section(tr("Workspaces")) {
                    ForEach(others, id: \.id) { workspace in
                        Button(workspace.name) { onPick(workspace.id) }
                    }
                }
            } label: {
                chip
            }
            .menuStyle(.button)
            .buttonStyle(.plain)
            .menuIndicator(.hidden)
            .fixedSize()
            .help(chosen == nil ? tr("Un workspace est à choisir d’abord.") : issue.routeLabel)
            .accessibilityLabel(tr("Workspace de \(issue.identifier)"))
        } else if chosen != nil || issue.workspaceName != nil {
            chip
                .help(issue.routeLabel)
        }
    }

    private var chip: some View {
        let shape = RoundedRectangle(cornerRadius: 6, style: .continuous)
        return HStack(spacing: 6) {
            if let chosen {
                CallsignText(chosen.callsign)
                    .foregroundStyle(Palette.ink)
            } else if let name = issue.workspaceName {
                Text(name)
                    .foregroundStyle(Palette.ink)
            } else {
                Text(tr("Choisir un workspace"))
                    .foregroundStyle(Palette.ink2)
            }
            if issue.canLaunch {
                Image(systemName: "chevron.down")
                    .font(.system(size: 9, weight: .semibold))
                    .foregroundStyle(Palette.ink2)
            }
        }
        .font(.system(size: 12))
        .padding(.horizontal, Theme.Space.s2)
        .frame(height: 26)
        .background {
            if chosen == nil && issue.workspaceName == nil {
                shape.strokeBorder(Palette.line, lineWidth: 1)
            } else {
                shape.fill(Palette.controlFill)
            }
        }
        .contentShape(shape)
    }
}

/// Where an issue stands, after its workspace: its session's state and its words (« En cours »,
/// « Session attendue », « PR #12 »). Nothing before Claude.
private struct LinearIssueStatus: View {
    let issue: LinearIssueView

    var body: some View {
        if let label = issue.statusLabel {
            HStack(spacing: 6) {
                StateGlyph(state: state, size: 11)
                Text(label)
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(1)
            }
            .font(.system(size: 12))
            .frame(height: 26)
            .fixedSize()
            .accessibilityElement(children: .combine)
        }
    }

    /// The session's state; a pull request without a session is a review (check); « Session
    /// attendue » at rest.
    private var state: SessionState {
        if let state = issue.sessionState { return state }
        return issue.pullRequestUrl != nil ? .review : .idle
    }
}

/// What an issue offers: « Lancer avec Claude » in ink (blocked until a workspace is chosen), or
/// the way to its session or its pull request. An issue already under way in Linear keeps
/// « Lancer avec Claude » in its menu, except over the embedded Linear.
struct LinearIssueAction: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    var picked: Int64?
    var isLaunching = false
    var actions = LinearActions()
    /// The embedded Linear's bar: the workspace chip goes with the button there.
    var prominent = false

    /// The user's choice wins over the core's route.
    private var target: Int64? { picked ?? issue.workspaceId }

    var body: some View {
        if issue.canLaunch, prominent || !issue.isStarted {
            HStack(spacing: Theme.Space.s2) {
                if prominent {
                    LinearWorkspaceChip(
                        issue: issue,
                        workspaces: workspaces,
                        picked: picked,
                        onPick: { actions.pick(issue.id, $0) }
                    )
                }
                Button {
                    if let target { actions.launch(issue, target) }
                } label: {
                    if isLaunching {
                        Label { Text(tr("Lancement…")) } icon: { BusyIndicator(size: 11) }
                    } else {
                        Text(tr("Lancer avec Claude"))
                    }
                }
                .buttonStyle(.window(target == nil ? .secondary : .ink, size: .sm))
                .disabled(target == nil || isLaunching)
                .help(target == nil
                      ? tr("Un workspace est à choisir d’abord.")
                      : tr("Ouvre le workspace dans son éditeur, la demande pré-remplie, et passe l’issue en In Progress."))
                .fixedSize()
            }
        } else if let sessionId = issue.sessionId {
            Button(tr("Ouvrir la session")) { actions.openSession(sessionId) }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
        } else if let url = issue.pullRequestUrl {
            Button(tr("Voir la PR")) { actions.openInBrowser(url) }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
        }
    }
}

/// Right click on an issue: « Lancer avec Claude », « Passer en » another state, then Linear,
/// the session, the pull request.
private struct LinearIssueMenu: View {
    let issue: LinearIssueView
    var picked: Int64?
    var isLaunching = false
    let moves: [LinearMove]
    let actions: LinearActions

    private var target: Int64? { picked ?? issue.workspaceId }

    var body: some View {
        if issue.canLaunch {
            Button(tr("Lancer avec Claude")) {
                if let target { actions.launch(issue, target) }
            }
            .disabled(target == nil || isLaunching)
        }
        if !moves.isEmpty {
            Menu(tr("Passer en")) {
                ForEach(moves, id: \.self) { move in
                    Button(move.title) { actions.move(issue, move.key) }
                }
            }
        }
        if issue.canLaunch || !moves.isEmpty {
            Divider()
        }
        Button(tr("Ouvrir dans Linear")) { actions.showInLinear(issue.url) }
        Button(tr("Ouvrir dans le navigateur")) { actions.openInBrowser(issue.url) }
        if let sessionId = issue.sessionId {
            Button(tr("Ouvrir la session")) { actions.openSession(sessionId) }
        }
        if let url = issue.pullRequestUrl {
            Button(tr("Voir la PR")) { actions.openInBrowser(url) }
        }
        Divider()
        Button(tr("Copier l’identifiant")) {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(issue.identifier, forType: .string)
        }
    }
}

// MARK: - List

extension LinearIssueView: Identifiable {}

/// The same issues in tables, one per state in the board's order, under the state's mark and
/// name: the identifier in a sunken cell, the title, who it is assigned to, the workspace's
/// callsign, the action. « Voir plus » under a state with more issues in Linear.
private struct LinearList: View {
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let launching: Set<String>
    let actions: LinearActions

    /// The states with issues, or still being read.
    private var columns: [LinearColumnView] {
        board.columns.filter { !$0.issues.isEmpty || $0.loading }
    }

    var body: some View {
        if columns.isEmpty {
            SettingsPanel {
                SettingsPanelNote(text: board.columns.first?.emptyLabel ?? tr("Aucune issue."))
            }
        } else {
            VStack(alignment: .leading, spacing: 22) {
                ForEach(columns, id: \.key) { column in
                    VStack(alignment: .leading, spacing: Theme.Space.s2) {
                        LinearColumnHeader(column: column)
                            .padding(.horizontal, 4)
                        if column.issues.isEmpty {
                            LinearColumnEmpty(column: column)
                        } else {
                            ControlTable(rows: column.issues, rowHeight: 48) { issue in
                                cells(of: issue)
                            } menu: { issue in
                                LinearIssueMenu(
                                    issue: issue,
                                    picked: picks[issue.id],
                                    isLaunching: launching.contains(issue.id),
                                    moves: board.moves(for: issue),
                                    actions: actions
                                )
                            }
                            .opacity(column.kind == .completed || column.kind == .canceled ? 0.72 : 1)
                        }
                        if column.more, !column.issues.isEmpty {
                            LinearMoreRow(isLoading: column.loading) { actions.loadMore(column.key) }
                        }
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func cells(of issue: LinearIssueView) -> some View {
        CallsignCell(text: issue.identifier, width: 96)
        VStack(alignment: .leading, spacing: 2) {
            Text(issue.title)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.tail)
            LinearIssueFacts(issue: issue)
        }
        .padding(.horizontal, Theme.Space.s4)
        .frame(minWidth: 200, maxWidth: .infinity, alignment: .leading)
        .layoutPriority(1)
        Text(issue.assigneeName ?? "—")
            .font(.system(size: 12))
            .foregroundStyle(Palette.ink2)
            .lineLimit(1)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: 128, alignment: .leading)
        Text(callsign(of: issue))
            .font(.system(size: 12, design: .monospaced))
            .foregroundStyle(Palette.ink2)
            .lineLimit(1)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: 160, alignment: .leading)
            .help(issue.routeLabel)
        // A fixed column, even when the issue offers nothing.
        ZStack(alignment: .trailing) {
            Color.clear.frame(height: 1)
            LinearIssueAction(
                issue: issue,
                workspaces: workspaces,
                picked: picks[issue.id],
                isLaunching: launching.contains(issue.id),
                actions: actions
            )
        }
        .frame(width: 176, alignment: .trailing)
        .padding(.trailing, Theme.Space.s4)
    }

    /// The workspace's callsign, the user's choice first; « — » while none.
    private func callsign(of issue: LinearIssueView) -> String {
        guard let id = picks[issue.id] ?? issue.workspaceId,
              let workspace = workspaces.first(where: { $0.id == id }) else {
            return issue.workspaceName ?? "—"
        }
        return workspace.callsign
    }
}

// MARK: - States

/// Without a key (`.mi-closed`): what is missing; « Ajouter une clé Linear » opens the dialog for
/// it, « Ouvrir les réglages » the keys.
private struct LinearEmptyState: View {
    let title: String
    let message: String
    /// nil without the core.
    let onAddKey: (() -> Void)?
    let onOpenSettings: () -> Void

    var body: some View {
        VStack(spacing: 10) {
            Image(systemName: "checklist")
                .symbolRenderingMode(.hierarchical)
                .font(.system(size: 34, weight: .regular))
                .foregroundStyle(Palette.run)
                .padding(.bottom, 4)
            Text(title)
                .font(.system(size: 17, weight: .semibold))
                .foregroundStyle(Palette.ink)
            Text(message)
                .font(.bodyText)
                .lineSpacing(Theme.LineSpacing.body)
                .foregroundStyle(Palette.ink2)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 420)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: Theme.Space.s2) {
                if let onAddKey {
                    Button(action: onAddKey) {
                        Label(tr("Ajouter une clé Linear"), systemImage: "key")
                    }
                    .buttonStyle(.window(.accent))
                }
                Button(action: onOpenSettings) {
                    Label(tr("Ouvrir les réglages"), systemImage: "gearshape")
                }
                .buttonStyle(.window(onAddKey == nil ? .accent : .secondary))
            }
            .padding(.top, 4)
        }
        .frame(maxWidth: .infinity, minHeight: 460)
    }
}

/// The last reading failed: a short sentence above the issues it kept.
struct LinearNotice: View {
    let text: String

    var body: some View {
        Label {
            Text(text)
                .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: "exclamationmark.triangle")
                .symbolRenderingMode(.hierarchical)
        }
        .font(.calloutText)
        .foregroundStyle(Palette.danger)
        .padding(.vertical, Theme.Space.s2)
        .padding(.horizontal, Theme.Space.s3)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.dangerSoft))
    }
}

// MARK: - Sidebar

/// « Linear » under « Vue d'ensemble » (icon in accent); the number of the user's issues still to
/// do, Claude not on them, in `ink-3` (`.mi-side-num`): nothing waits on the user there, so no
/// signal color.
struct SidebarLinearRow: View {
    let count: Int

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            Label {
                Text("Linear")
            } icon: {
                Image(systemName: "checklist")
                    .foregroundStyle(Palette.ink2)
            }
            Spacer(minLength: 0)
            if count > 0 {
                Text("\(count)")
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(count > 0 ? tr("Linear, \(count) à lancer") : "Linear")
    }
}
