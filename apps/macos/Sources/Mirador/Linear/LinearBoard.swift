import MiradorCore
import SwiftUI

/// The columns side by side, one per state shown, at a fixed width: the board scrolls sideways,
/// each column down. A card carried over a column its team has changes state.
struct LinearBoard: View {
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    /// The issue whose detail is open.
    let opened: String?
    let actions: LinearActions

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips
    @State private var drag = LinearDragState()

    static let columnWidth: CGFloat = 304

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
            LinearDragScroll(axis: .horizontal, drag: drag) { columns }
                .modifier(LinearDragSurface(drag: drag, board: board, axis: .horizontal, onMove: actions.move) { issue in
                    LinearIssueCard(issue: issue, workspaces: workspaces, picked: picks[issue.id])
                })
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
                    opened: opened,
                    actions: actions,
                    drag: drag
                )
                .frame(width: Self.columnWidth)
                .frame(maxHeight: .infinity, alignment: .top)
            }
        }
        .padding(.horizontal, Theme.Space.s6)
        .padding(.bottom, Theme.Space.s4)
        .frame(maxHeight: .infinity, alignment: .top)
    }
}

/// A column, on a wash of its state's color: Linear's state (its mark, its name, how many issues
/// are read), then its issues, which scroll; at the end, the next page, read as it shows (« Voir
/// plus » again after).
private struct LinearBoardColumn: View {
    let column: LinearColumnView
    let board: LinearBoardView
    let workspaces: [WorkspaceView]
    let picks: [String: Int64]
    let opened: String?
    let actions: LinearActions
    let drag: LinearDragState

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips
    @Environment(\.colorScheme) private var colorScheme

    private static let padding: CGFloat = 6
    /// Between the cards and the column's sides: a thin scroll bar (11 pt from the edge) fits in it.
    static let lane: CGFloat = 12

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            LinearColumnHeader(column: column) { actions.hideColumn(column.key) }
                .padding(.leading, Self.lane)
            Group {
                if drawsScrollsAsClips {
                    cards
                } else {
                    // The bar runs in its own lane, to the column's edge, not over the cards.
                    LaneScrollView(lane: Self.lane) { cards }
                        .scrollContentBackground(.hidden)
                        .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(LinearDragState.space)) } action: {
                            drag.viewports[column.key] = $0
                        }
                }
            }
            .padding(.horizontal, Self.lane - Self.padding)
        }
        .padding(Self.padding)
        .background(
            RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                .fill(Color(tint: column.color).opacity(colorScheme == .dark ? 0.09 : 0.07))
        )
        .modifier(LinearDropZone(key: column.key, color: Color(tint: column.color), drag: drag))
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
                    isOpened: opened == issue.id,
                    moves: board.moves(for: issue),
                    actions: actions
                )
                .modifier(LinearIssuePlace(id: issue.id, column: column.key, drag: drag))
            }
            if column.more, !column.issues.isEmpty {
                LinearMoreRow(isLoading: column.loading) { actions.loadMore(column.key) }
            }
        }
        .padding(.bottom, Theme.Space.s1)
    }
}

/// A state's mark, its name and how many issues are read (« 50+ » while more wait in Linear);
/// under the pointer, the way to hide its column.
struct LinearColumnHeader: View {
    let column: LinearColumnView
    let onHide: () -> Void

    @State private var isHovered = false

    var body: some View {
        HStack(alignment: .center, spacing: Theme.Space.s2) {
            LinearStateIcon(kind: column.kind, color: column.color, size: 13)
            Text(column.title)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
            Text(column.more ? "\(column.issues.count)+" : "\(column.issues.count)")
                .font(.system(size: 11, weight: .medium))
                .monospacedDigit()
                .foregroundStyle(Palette.ink2)
                .padding(.horizontal, 7)
                .frame(height: 18)
                .background(Capsule().fill(Color(tint: column.color).opacity(0.18)))
            Spacer(minLength: 0)
            if isHovered {
                ChatIconButton(label: tr("Masquer la colonne"), systemImage: "eye.slash", size: 24, action: onHide)
            }
        }
        .frame(height: 28)
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .contextMenu { Button(tr("Masquer la colonne"), systemImage: "eye.slash", action: onHide) }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// A column without issues: « Lecture… » while its first page comes, then why it is empty.
struct LinearColumnEmpty: View {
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
        .padding(.horizontal, 6)
        .settlesSmallText()
        .frame(minHeight: 28)
    }
}

/// The end of a column with more issues in Linear: its next page is read once it shows; « Voir
/// plus » asks again.
struct LinearMoreRow: View {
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
        .settlesSmallText()
        .frame(maxWidth: .infinity, minHeight: 32)
        .onAppear {
            if !isLoading, !drawsScrollsAsClips { action() }
        }
    }
}
