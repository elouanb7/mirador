import AppKit
import MiradorCore
import SwiftUI

/// What a click on the Linear page does. The previews leave them empty.
struct LinearActions {
    /// An issue no workspace took: the user picks one (issue id, workspace id).
    var pick: (String, Int64) -> Void = { _, _ in }
    /// « Lancer avec Claude » (issue, workspace): the new task's field opens with its request;
    /// without a workspace, it is picked there.
    var launch: (LinearIssueView, Int64?) -> Void = { _, _ in }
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
    /// A click on an issue (its id): its detail, at the right of the page.
    var open: (String) -> Void = { _ in }
    /// Back to the issue open before a parent or a sub-issue.
    var openPrevious: () -> Void = {}
    var closeDetail: () -> Void = {}
    /// « Masquer la colonne » (its key).
    var hideColumn: (String) -> Void = { _ in }
    /// An issue dropped in another column, or « Passer en » (issue, column key): Linear too.
    var move: (LinearIssueView, String) -> Void = { _, _ in }
    /// Another priority, another person (issue, the option's id): Linear too.
    var setPriority: (LinearIssueView, String) -> Void = { _, _ in }
    var assign: (LinearIssueView, String) -> Void = { _, _ in }
    /// « Nouvelle issue ».
    var newIssue: () -> Void = {}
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
    var shown = LinearShownPreference.everything
    /// The issue whose detail shows at the right.
    var opened: LinearOpenedIssue? = nil
    var actions = LinearActions()
    @ViewBuilder var web: () -> Web

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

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
            Group {
                switch layout {
                case .web:
                    web()
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                case .board:
                    boardPage
                case .list:
                    listPage
                        .onScrollGeometryChange(for: Bool.self) { geometry in
                            geometry.contentOffset.y + geometry.contentInsets.top > 1
                        } action: { _, scrolled in
                            isScrolled = scrolled
                        }
                        .onDisappear { isScrolled = false }
                }
            }
            .frame(maxHeight: .infinity, alignment: .top)
            .overlay(alignment: .trailing) { detail }
        }
        .background(layout == .web ? Palette.paper : .clear)
        // Beside the cards, the page: a click there closes the detail.
        .contentShape(Rectangle())
        .onTapGesture { if opened != nil { actions.closeDetail() } }
        .animation(reduceMotion ? .easeOut(duration: 0.12) : .snappy(duration: 0.26), value: opened == nil)
    }

    /// The issue in full, over the right of the board or of the list.
    @ViewBuilder
    private var detail: some View {
        if layout != .web, let opened {
            LinearDetailPanel(
                opened: opened,
                workspaces: workspaces,
                picked: picks[opened.id],
                moves: (opened.issue ?? opened.detail?.issue).flatMap { board?.moves(for: $0) } ?? [],
                actions: actions
            )
            .padding(10)
            .transition(reduceMotion ? .opacity : .move(edge: .trailing).combined(with: .opacity))
            .background {
                Button(tr("Fermer (Échap)"), action: actions.closeDetail)
                    .keyboardShortcut(.cancelAction)
                    .opacity(0)
                    .accessibilityHidden(true)
            }
        }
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
        .overlay(alignment: .trailing) { detail }
    }

    /// The header where `WindowPage` puts it, above what scrolls.
    private var headerBar: some View {
        header
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, Theme.Space.s2)
            .padding(.horizontal, Theme.Space.s6)
            .padding(.bottom, Theme.Space.s3)
    }

    /// The filters, then the columns over the rest of the page: they scroll sideways, each one
    /// down on its own.
    @ViewBuilder
    private var boardPage: some View {
        if let board, board.connected {
            VStack(alignment: .leading, spacing: 0) {
                controls(board)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 22 - Theme.Space.s3)
                    .padding(.horizontal, Theme.Space.s6)
                    .padding(.bottom, Theme.Space.s4)
                if board.columns.isEmpty, !board.columnOptions.isEmpty {
                    noColumn
                } else {
                    LinearBoard(
                        board: board, workspaces: workspaces, picks: picks, opened: opened?.id,
                        actions: actions)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                }
            }
            .frame(maxHeight: .infinity, alignment: .top)
        } else {
            emptyState
                .padding(.horizontal, Theme.Space.s6)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    /// The list, its filters scrolling with it; the top padding completes the 22 pt of a page's
    /// sections.
    @ViewBuilder
    private var listPage: some View {
        if let board, board.connected {
            LinearList(
                board: board, workspaces: workspaces, picks: picks, opened: opened?.id,
                actions: actions
            ) {
                VStack(alignment: .leading, spacing: 0) {
                    controls(board)
                    if board.columns.isEmpty, !board.columnOptions.isEmpty { noColumn }
                }
                .padding(.top, 22 - Theme.Space.s3)
            }
        } else {
            emptyState
                .padding(.horizontal, Theme.Space.s6)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    /// Every column hidden.
    private var noColumn: some View {
        VStack(spacing: 10) {
            Text(tr("Toutes les colonnes sont masquées."))
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink2)
            Button(tr("Tout afficher")) {
                var next = shown
                next.hiddenColumns = []
                actions.show(next)
            }
            .buttonStyle(.window(.secondary))
        }
        .frame(maxWidth: .infinity, minHeight: 240)
    }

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
                Button(action: actions.newIssue) {
                    Label(tr("Nouvelle issue"), systemImage: "plus")
                }
                .buttonStyle(.window(.secondary))
                .fixedSize()
                .help(tr("Écrire une issue et la créer dans Linear."))
                Button(action: actions.addKey) {
                    Text(tr("Ajouter un workspace Linear"))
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
        .frame(minHeight: LinearHeader.row)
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

/// The header of the page, as tall whatever it shows.
enum LinearHeader {
    static let row: CGFloat = 30
    /// With its margins and the line under it.
    static let height = Theme.Space.s2 + row + Theme.Space.s3 + 0.5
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
