import MiradorCore
import SwiftUI

/// The workspaces an issue can go to, in a short list that scrolls (a native menu ran the whole
/// height of the screen): the one it goes to, the likeliest, then the others, the latest used
/// first. A field narrows them by name, client or folder; ↑↓ move, ↩ chooses, Échap closes.
struct LinearWorkspaceList: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    /// Where the issue goes now.
    let chosen: Int64?
    let onChoose: (Int64) -> Void

    @State private var query: String
    @State private var selected = 0
    @FocusState private var isFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    private static let width: CGFloat = 320
    private static let maxListHeight: CGFloat = 320

    init(
        issue: LinearIssueView, workspaces: [WorkspaceView], chosen: Int64?, query: String = "",
        onChoose: @escaping (Int64) -> Void
    ) {
        self.issue = issue
        self.workspaces = workspaces
        self.chosen = chosen
        self.onChoose = onChoose
        _query = State(initialValue: query)
    }

    private struct Group {
        let title: String
        let workspaces: [WorkspaceView]
    }

    /// Nothing typed: the choices by how likely they are. Else one list, names that begin with
    /// the words first.
    private var groups: [Group] {
        let byActivity = workspaces.sorted { $0.sidebarRank < $1.sidebarRank }
        let words = query.trimmingCharacters(in: .whitespaces)
        guard words.isEmpty else {
            let found = byActivity.filter { workspace in
                [workspace.name, workspace.client ?? "", workspace.callsign, workspace.foldersLabel]
                    .contains { $0.localizedStandardContains(words) }
            }
            let start = { (workspace: WorkspaceView) in
                workspace.name.range(of: words, options: [.caseInsensitive, .diacriticInsensitive, .anchored]) != nil
            }
            return [Group(title: tr("Workspaces"), workspaces: found.filter(start) + found.filter { !start($0) })]
        }
        let current = workspaces.filter { $0.id == chosen }
        let suggested = issue.choices.compactMap { choice in
            workspaces.first { $0.id == choice.id && $0.id != chosen }
        }
        let placed = Set((current + suggested).map(\.id))
        return [
            Group(title: tr("Choisi pour cette issue"), workspaces: current),
            Group(title: tr("Suggérés"), workspaces: suggested),
            Group(title: tr("Derniers utilisés"), workspaces: byActivity.filter { !placed.contains($0.id) }),
        ]
    }

    var body: some View {
        let groups = groups.filter { !$0.workspaces.isEmpty }
        let rows = groups.flatMap(\.workspaces)
        VStack(spacing: 0) {
            field(rows)
            Rectangle().fill(Palette.line).frame(height: 1)
            if rows.isEmpty {
                Text(tr("Aucun workspace pour « \(query) »"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else if drawsScrollsAsClips {
                list(groups, rows)
            } else {
                ScrollViewReader { proxy in
                    ScrollView { list(groups, rows) }
                        .scrollBounceBehavior(.basedOnSize)
                        .frame(maxHeight: Self.maxListHeight)
                        .fixedSize(horizontal: false, vertical: true)
                        .onChange(of: selected) { _, index in
                            guard rows.indices.contains(index) else { return }
                            proxy.scrollTo(rows[index].id)
                        }
                }
            }
        }
        .frame(width: Self.width)
        .onAppear { isFocused = true }
        .onChange(of: query) { selected = 0 }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Workspace de \(issue.identifier)"))
    }

    // MARK: Field

    private func field(_ rows: [WorkspaceView]) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            if drawsFieldsAsText {
                Text(query.isEmpty ? tr("Rechercher un workspace") : query)
                    .font(.system(size: 13))
                    .foregroundStyle(query.isEmpty ? Palette.ink3 : Palette.ink)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(tr("Rechercher un workspace"), text: $query)
                    .textFieldStyle(.plain)
                    .font(.system(size: 13))
                    .focused($isFocused)
                    .onSubmit { if rows.indices.contains(selected) { onChoose(rows[selected].id) } }
                    .onKeyPress(.downArrow) { move(by: 1, count: rows.count) }
                    .onKeyPress(.upArrow) { move(by: -1, count: rows.count) }
            }
        }
        .padding(.horizontal, 16)
        .frame(height: 38)
    }

    private func move(by step: Int, count: Int) -> KeyPress.Result {
        if count > 0 { selected = min(max(0, selected + step), count - 1) }
        return .handled
    }

    // MARK: Rows

    private func list(_ groups: [Group], _ rows: [WorkspaceView]) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(groups.enumerated()), id: \.offset) { place, group in
                Text(group.title)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(Palette.ink3)
                    .padding(.horizontal, 10)
                    .padding(.top, place == 0 ? 4 : 10)
                    .padding(.bottom, 2)
                    .accessibilityAddTraits(.isHeader)
                ForEach(group.workspaces, id: \.id) { workspace in
                    PopupRow(
                        isSelected: rows.indices.contains(selected) && rows[selected].id == workspace.id,
                        isEnabled: true, action: { onChoose(workspace.id) }
                    ) {
                        row(workspace)
                    }
                    .id(workspace.id)
                }
            }
        }
        .padding(6)
    }

    /// Its name over what tells it from the others: its client and folders; when it was last
    /// used, or ✓ on the one the issue goes to.
    private func row(_ workspace: WorkspaceView) -> some View {
        HStack(spacing: Theme.Space.s2) {
            VStack(alignment: .leading, spacing: 1) {
                Text(workspace.name)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.ink)
                let detail = detail(of: workspace)
                if !detail.isEmpty {
                    Text(detail)
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                }
            }
            .lineLimit(1)
            .truncationMode(.tail)
            Spacer(minLength: Theme.Space.s2)
            if workspace.id == chosen {
                Image(systemName: "checkmark")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Palette.ink)
                    .accessibilityLabel(tr("choisi"))
            } else if workspace.activityLabel != "—" {
                Text(workspace.activityLabel)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .fixedSize()
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// « Atelier Nord · portail · studio ». Folders named as the workspace say nothing more.
    private func detail(of workspace: WorkspaceView) -> String {
        let folders = workspace.foldersLabel.localizedCaseInsensitiveCompare(workspace.name) == .orderedSame
            ? nil : workspace.foldersLabel
        return [workspace.client, folders].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }
}
