import MiradorCore
import SwiftUI

extension LinearIssueView: Identifiable {}

/// The same issues in rows of one height, one group per state shown, under the state's mark and
/// name. A row carried over another state changes state, its click opens its detail.
struct LinearList<Head: View>: View {
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let launching: Set<String>
    /// The issue whose detail is open.
    let opened: String?
    let actions: LinearActions
    /// What scrolls with the list, above it.
    @ViewBuilder let head: Head

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips
    @State private var drag = LinearDragState()
    @State private var width: CGFloat = 1200

    var body: some View {
        if drawsScrollsAsClips {
            groups
        } else {
            LinearDragScroll(axis: .vertical, drag: drag) { groups }
                .modifier(LinearDragSurface(drag: drag, board: board, axis: .vertical, onMove: actions.move) { issue in
                    LinearIssueRow(
                        issue: issue, workspaces: workspaces, picked: picks[issue.id], room: room,
                        isFirst: true, isLast: true)
                })
        }
    }

    private var room: LinearIssueRow.Room {
        width >= 1080 ? .wide : width >= 820 ? .medium : .narrow
    }

    private var groups: some View {
        VStack(alignment: .leading, spacing: 0) {
            head
                .padding(.bottom, 18)
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(board.columns, id: \.key) { column in
                    LinearListGroup(
                        column: column, board: board, workspaces: workspaces, picks: picks, launching: launching,
                        opened: opened, room: room, actions: actions, drag: drag)
                }
            }
        }
        .frame(maxWidth: 1600, alignment: .leading)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .padding(.horizontal, Theme.Space.s6)
        .padding(.bottom, 28)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A state's header, then its issues in one panel; « Voir plus » under a state with more issues
/// in Linear. Empty, its header stays: an issue can be dropped on it.
private struct LinearListGroup: View {
    let column: LinearColumnView
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let launching: Set<String>
    let opened: String?
    let room: LinearIssueRow.Room
    let actions: LinearActions
    let drag: LinearDragState

    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        LazyVStack(alignment: .leading, spacing: 0) {
            LinearColumnHeader(column: column) { actions.hideColumn(column.key) }
                .padding(.horizontal, 10)
                .padding(.vertical, 3)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(Color(tint: column.color).opacity(colorScheme == .dark ? 0.12 : 0.09))
                )
                .padding(.bottom, 6)
            if column.issues.isEmpty, column.loading {
                LinearColumnEmpty(column: column)
                    .padding(.horizontal, 4)
            }
            ForEach(column.issues) { issue in
                LinearIssueRow(
                    issue: issue,
                    workspaces: workspaces,
                    picked: picks[issue.id],
                    isLaunching: launching.contains(issue.id),
                    isOpened: opened == issue.id,
                    room: room,
                    isFirst: issue.id == column.issues.first?.id,
                    isLast: issue.id == column.issues.last?.id,
                    moves: board.moves(for: issue),
                    actions: actions
                )
                .modifier(LinearIssuePlace(id: issue.id, column: column.key, drag: drag, radius: 6))
            }
            if column.more, !column.issues.isEmpty {
                LinearMoreRow(isLoading: column.loading) { actions.loadMore(column.key) }
            }
        }
        .modifier(LinearDropZone(key: column.key, color: Color(tint: column.color), drag: drag))
        .padding(.bottom, 16)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(column.title)
    }
}

/// An issue in a row: its priority, its identifier, its title, its labels, then its project, when
/// it is due, who has it, its workspace and what it offers. The columns keep their width; the
/// least useful go when the page is narrow.
struct LinearIssueRow: View {
    enum Room: Equatable {
        case narrow, medium, wide
    }

    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    var picked: Int64?
    var isLaunching = false
    var isOpened = false
    let room: Room
    let isFirst: Bool
    let isLast: Bool
    var moves: [LinearMove] = []
    var actions = LinearActions()

    @State private var isHovered = false

    static let height: CGFloat = 44

    var body: some View {
        HStack(spacing: 0) {
            LinearPriorityIcon(priority: issue.priority, label: issue.priorityLabel)
                .padding(.trailing, 8)
            Text(issue.identifier)
                .font(.system(size: 12, weight: .medium, design: .monospaced))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .frame(width: 78, alignment: .leading)
            Text(issue.title)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(issue.isClosed ? Palette.ink2 : Palette.ink)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: .infinity, alignment: .leading)
            if !issue.labels.isEmpty {
                LinearLabelLine(labels: issue.labels, most: room == .narrow ? 1 : 2, isFixed: true)
                    .padding(.leading, 12)
            }
            if room == .wide {
                project
                    .frame(width: 148, alignment: .leading)
                    .padding(.leading, 16)
            }
            if room != .narrow {
                Group {
                    if let due = issue.dueLabel {
                        LinearDueChip(label: due, isOverdue: issue.overdue)
                    } else {
                        Color.clear
                    }
                }
                .frame(width: 150, alignment: .leading)
                .padding(.leading, 12)
            }
            LinearAssigneeBadge(person: issue.assignee)
                .padding(.horizontal, 12)
            HStack(spacing: 6) {
                Spacer(minLength: 0)
                LinearWorkspaceChip(
                    issue: issue, workspaces: workspaces, picked: picked, isSmall: true,
                    onPick: { actions.pick(issue.id, $0) })
                LinearCardAction(
                    issue: issue, picked: picked, isLaunching: isLaunching, isHovered: isHovered, actions: actions)
            }
            .frame(width: 252, alignment: .trailing)
        }
        .padding(.horizontal, 14)
        .frame(height: Self.height)
        .background {
            shape.fill(Palette.panel)
                .overlay { if isHovered || isOpened { shape.fill(isOpened ? Palette.runSoft : Palette.hover) } }
                .overlay(shape.strokeBorder(isOpened ? Palette.run : Palette.panelEdge, lineWidth: 1))
        }
        // Two rows share their edge.
        .padding(.top, isFirst ? 0 : -1)
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .onTapGesture { actions.open(issue.id) }
        .contextMenu {
            LinearIssueMenu(issue: issue, picked: picked, isLaunching: isLaunching, moves: moves, actions: actions)
        }
        .help(issue.title)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(issue.identifier), \(issue.title)")
        .accessibilityAction(named: tr("Voir le détail")) { actions.open(issue.id) }
    }

    /// One panel for the group: its corners are the first row's and the last's.
    private var shape: UnevenRoundedRectangle {
        let top: CGFloat = isFirst ? 10 : 0
        let bottom: CGFloat = isLast ? 10 : 0
        return UnevenRoundedRectangle(
            topLeadingRadius: top, bottomLeadingRadius: bottom, bottomTrailingRadius: bottom, topTrailingRadius: top,
            style: .continuous)
    }

    private var project: some View {
        let name = issue.projectName ?? issue.teamName
        let color = issue.projectName == nil ? issue.teamColor : issue.projectColor
        return HStack(spacing: 5) {
            TintDot(color: Color(tint: color ?? ""), size: 7)
            Text(name)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
                .truncationMode(.tail)
        }
        .help(name)
    }
}
