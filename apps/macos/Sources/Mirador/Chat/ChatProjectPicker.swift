import MiradorCore
import SwiftUI

/// « Autre projet » under a new conversation: every other workspace in a short list that
/// scrolls, filtered as one types (a native menu ran the whole height of the screen).
/// ↑↓ move, ↩ chooses, Échap closes; a click chooses too.
struct ChatOtherProjectButton: View {
    let projects: [WorkspaceChoice]
    let onPick: (Int64) -> Void

    @State private var isOpen = false
    @State private var isHovered = false

    var body: some View {
        Button { isOpen.toggle() } label: {
            HStack(spacing: 4) {
                Text(tr("Autre projet"))
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .bold))
                    .accessibilityHidden(true)
            }
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(Palette.ink)
            .padding(.horizontal, 8)
            .frame(height: 24)
            .background(
                Capsule().fill(isOpen ? Palette.controlFillHover : (isHovered ? Palette.controlFill : .clear))
            )
            .contentShape(Capsule())
            .fixedSize()
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .popover(isPresented: $isOpen, arrowEdge: .bottom) {
            ChatProjectList(projects: projects) { id in
                isOpen = false
                onPick(id)
            }
        }
        .accessibilityLabel(tr("Autre projet"))
        .accessibilityHint(tr("Choisir un autre projet dans la liste"))
    }
}

/// The list of « Autre projet »: a filter field, then the projects (name, client on the right).
struct ChatProjectList: View {
    let projects: [WorkspaceChoice]
    let onChoose: (Int64) -> Void

    @State private var query: String
    @State private var selected = 0
    @FocusState private var isFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    /// About nine rows, then the list scrolls.
    static let maxListHeight: CGFloat = 296
    private static let rowHeight: CGFloat = 30
    private static let width: CGFloat = 280

    init(projects: [WorkspaceChoice], query: String = "", onChoose: @escaping (Int64) -> Void) {
        self.projects = projects
        self.onChoose = onChoose
        _query = State(initialValue: query)
    }

    private var shown: [WorkspaceChoice] {
        let text = query.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return projects }
        return projects.filter {
            $0.name.localizedStandardContains(text) || ($0.client?.localizedStandardContains(text) ?? false)
        }
    }

    var body: some View {
        let rows = shown
        VStack(spacing: 0) {
            filterField(rows)
            Rectangle().fill(Palette.line).frame(height: 1)
            if rows.isEmpty {
                Text(tr("Aucun projet pour « \(query) »"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                list(rows)
            }
        }
        .frame(width: Self.width)
        .onAppear { isFocused = true }
        .onChange(of: query) { selected = 0 }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Projets"))
    }

    // MARK: Filter

    private func filterField(_ rows: [WorkspaceChoice]) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            if drawsFieldsAsText {
                // The renderer cannot draw a text field.
                Text(query.isEmpty ? tr("Filtrer") : query)
                    .font(.system(size: 13))
                    .foregroundStyle(query.isEmpty ? Palette.ink3 : Palette.ink)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                field(rows)
            }
        }
        .padding(.horizontal, 16)
        .frame(height: 36)
    }

    private func field(_ rows: [WorkspaceChoice]) -> some View {
        TextField(tr("Filtrer"), text: $query)
            .textFieldStyle(.plain)
            .font(.system(size: 13))
            .focused($isFocused)
            .onSubmit { choose(in: rows) }
            .onKeyPress(.downArrow) {
                move(by: 1, count: rows.count)
                return .handled
            }
            .onKeyPress(.upArrow) {
                move(by: -1, count: rows.count)
                return .handled
            }
            .accessibilityLabel(tr("Filtrer les projets"))
    }

    // MARK: List

    @ViewBuilder
    private func list(_ rows: [WorkspaceChoice]) -> some View {
        let height = min(CGFloat(rows.count) * Self.rowHeight + 12, Self.maxListHeight)
        if drawsScrollsAsClips {
            // The renderer cannot draw a scroll view: the top of the list, clipped.
            listRows(rows)
                .frame(height: height, alignment: .top)
                .clipped()
        } else {
            ScrollViewReader { proxy in
                ScrollView { listRows(rows) }
                    .scrollIndicators(.automatic)
                    .frame(height: height)
                    .onChange(of: selected) { _, index in
                        guard rows.indices.contains(index) else { return }
                        proxy.scrollTo(rows[index].id)
                    }
            }
        }
    }

    private func listRows(_ rows: [WorkspaceChoice]) -> some View {
        LazyVStack(spacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.element.id) { index, project in
                PopupRow(isSelected: index == selected, isEnabled: true, action: { onChoose(project.id) }) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(project.name)
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                            .truncationMode(.tail)
                            .layoutPriority(1)
                        Spacer(minLength: 8)
                        if let client = project.client, !client.isEmpty {
                            Text(client)
                                .font(.system(size: 11))
                                .foregroundStyle(Palette.ink3)
                                .lineLimit(1)
                                .truncationMode(.tail)
                        }
                    }
                }
                .id(project.id)
                .accessibilityLabel(project.client.map { "\(project.name), \($0)" } ?? project.name)
            }
        }
        .padding(6)
    }

    private func move(by step: Int, count: Int) {
        guard count > 0 else { return }
        selected = min(max(0, selected + step), count - 1)
    }

    private func choose(in rows: [WorkspaceChoice]) {
        guard rows.indices.contains(selected) else { return }
        onChoose(rows[selected].id)
    }
}
