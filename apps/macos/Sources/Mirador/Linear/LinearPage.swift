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
    var openSettings: () -> Void = {}
}

/// The Linear page (charter: « tableau ou liste, contrôle segmenté »): the issues labelled
/// « claude » in three columns, « À lancer », « Avec Claude », « En review », or in one list,
/// or Linear itself (`web`). Every word comes from the core.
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

    /// The issues scrolled under the header: the line that closes it shows.
    @State private var isScrolled = false

    var body: some View {
        // One header for the three layouts, outside the branch below: a selector rebuilt along
        // with the embedded Linear would show up already on « Linear » instead of sliding to it.
        VStack(alignment: .leading, spacing: 0) {
            headerBar
            Rectangle()
                .fill(Palette.line)
                .frame(height: 0.5)
                .opacity(layout == .web || isScrolled ? 1 : 0)
            if layout == .web {
                web()
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                ScrollView {
                    issues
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

    /// The page without its scroll view, for the previews.
    var pageBody: some View {
        VStack(alignment: .leading, spacing: 0) {
            headerBar
            issues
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

    /// The board or the list; the top padding completes the 22 pt of a page's sections.
    private var issues: some View {
        VStack(alignment: .leading, spacing: 22) {
            content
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
            // Before the selector: it comes and goes without moving it.
            if isConnected, layout != .web {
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

    @ViewBuilder
    private var content: some View {
        if let board, board.connected {
            if let error = board.error {
                LinearNotice(text: error)
            }
            LinearFilterBar(board: board, shown: shown, onChange: actions.show)
            if layout == .list {
                LinearList(board: board, workspaces: workspaces, picks: picks, launching: launching, actions: actions)
            } else {
                LinearBoard(board: board, workspaces: workspaces, picks: picks, launching: launching, actions: actions)
            }
            Text(tr("« Lancer avec Claude » ouvre le workspace dans son éditeur avec la demande pré-remplie, et passe l’issue en In Progress dans Linear."))
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .frame(maxWidth: 640, alignment: .leading)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 2)
        } else {
            LinearEmptyState(
                title: board?.emptyTitle ?? tr("Aucune clé Linear enregistrée."),
                message: board?.emptyMessage
                    ?? tr("La clé personnelle Linear s’enregistre dans Réglages › Clés API."),
                onOpenSettings: actions.openSettings
            )
        }
    }
}

// MARK: - Board

/// The columns side by side, each a title and its count, then its issues as strips on panels;
/// « À lancer » a little wider. Issues in review are dimmed: Claude is done with them.
private struct LinearBoard: View {
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let launching: Set<String>
    let actions: LinearActions

    var body: some View {
        WeightedColumns(weights: board.columns.indices.map { $0 == 0 ? 1.3 : 1 }, spacing: Theme.Space.s4) {
            ForEach(Array(board.columns.enumerated()), id: \.element.column) { index, column in
                VStack(alignment: .leading, spacing: Theme.Space.s2) {
                    HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                        Text(column.title)
                            .font(.system(size: 13, weight: .medium))
                            .foregroundStyle(index == 0 ? Palette.ink : Palette.ink2)
                        Text("\(column.issues.count)")
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundStyle(Palette.ink3)
                    }
                    .frame(height: 24)
                    .padding(.horizontal, 4)
                    .accessibilityElement(children: .combine)
                    .accessibilityAddTraits(.isHeader)

                    if column.issues.isEmpty {
                        Text(column.emptyLabel)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink3)
                            .padding(.horizontal, 4)
                    }
                    ForEach(column.issues, id: \.id) { issue in
                        LinearIssueCard(
                            issue: issue,
                            workspaces: workspaces,
                            picked: picks[issue.id],
                            isLaunching: launching.contains(issue.id),
                            actions: actions
                        )
                    }
                }
                .frame(maxWidth: .infinity, alignment: .topLeading)
            }
        }
    }
}

/// Columns side by side, top-aligned, sharing the width by weight (« À lancer » 1.3, the
/// others 1).
private struct WeightedColumns: Layout {
    let weights: [CGFloat]
    var spacing: CGFloat

    private func widths(for total: CGFloat, count: Int) -> [CGFloat] {
        let shares = (0..<count).map { $0 < weights.count ? weights[$0] : 1 }
        let sum = max(shares.reduce(0, +), 1)
        let room = max(total - spacing * CGFloat(max(count - 1, 0)), 0)
        return shares.map { room * $0 / sum }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let total = proposal.width ?? 900
        let columns = widths(for: total, count: subviews.count)
        let height = zip(subviews, columns)
            .map { $0.sizeThatFits(ProposedViewSize(width: $1, height: nil)).height }
            .max() ?? 0
        return CGSize(width: total, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var x = bounds.minX
        for (subview, width) in zip(subviews, widths(for: bounds.width, count: subviews.count)) {
            subview.place(at: CGPoint(x: x, y: bounds.minY), proposal: ProposedViewSize(width: width, height: nil))
            x += width + spacing
        }
    }
}

/// An issue on the board, as a strip on a panel: its identifier in a sunken cell and Linear's
/// state, then the title, the workspace it goes to (a menu to change it), where it stands, and
/// « Lancer avec Claude » or the way to its session or pull request.
struct LinearIssueCard: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    var picked: Int64?
    var isLaunching = false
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
                Text(issue.stateLabel)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .padding(.horizontal, 10)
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
                FlowLayout(spacing: Theme.Space.s2, lineSpacing: Theme.Space.s2) {
                    LinearWorkspaceChip(
                        issue: issue,
                        workspaces: workspaces,
                        picked: picked,
                        onPick: { actions.pick(issue.id, $0) }
                    )
                    LinearIssueStatus(issue: issue)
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
        .opacity(issue.column == .inReview ? 0.72 : 1)
        .contextMenu { LinearIssueMenu(issue: issue, actions: actions) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(issue.identifier), \(issue.title)")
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
/// « Session attendue », « PR #12 »). Nothing in « À lancer ».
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

    /// The session's state; « Session attendue » at rest; a review done (check).
    private var state: SessionState {
        switch issue.column {
        case .inReview: .review
        case .withClaude, .toLaunch: issue.sessionState ?? .idle
        }
    }
}

/// What an issue offers: « Lancer avec Claude » in ink (blocked until a workspace is chosen), or
/// the way to its session or its pull request.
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
        if issue.canLaunch {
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

/// Right click on an issue.
private struct LinearIssueMenu: View {
    let issue: LinearIssueView
    let actions: LinearActions

    var body: some View {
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

/// The same issues in one table, « À lancer » first: the identifier in a sunken cell, the title,
/// the column, the workspace's callsign, the action.
private struct LinearList: View {
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let launching: Set<String>
    let actions: LinearActions

    private var issues: [LinearIssueView] { board.columns.flatMap(\.issues) }

    var body: some View {
        if issues.isEmpty {
            SettingsPanel {
                SettingsPanelNote(text: board.columns.first?.emptyLabel ?? tr("Aucune issue à lancer."))
            }
        } else {
            ControlTable(rows: issues, rowHeight: 48) { issue in
                Group { cells(of: issue) }
                    .contextMenu { LinearIssueMenu(issue: issue, actions: actions) }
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
                Text(columnTitle(of: issue))
                    .font(.system(size: 12))
                    .foregroundStyle(issue.column == .toLaunch ? Palette.ink : Palette.ink2)
                    .lineLimit(1)
                    .padding(.horizontal, Theme.Space.s3)
                    .frame(width: 112, alignment: .leading)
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

    private func columnTitle(of issue: LinearIssueView) -> String {
        board.columns.first { $0.column == issue.column }?.title ?? issue.stateLabel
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

/// Without a key (`.mi-closed`): what is missing, and where to fix it.
private struct LinearEmptyState: View {
    let title: String
    let message: String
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
            Button(action: onOpenSettings) {
                Label(tr("Ouvrir les réglages"), systemImage: "gearshape")
            }
            .buttonStyle(.window(.accent))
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

/// « Linear » under « Vue d'ensemble » (icon in accent); the number of issues to launch in
/// `ink-3` (`.mi-side-num`): nothing waits on the user there, so no signal color.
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
