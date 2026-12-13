import MiradorCore
import SwiftUI

// « Gérer les tags… » : a bubble with a field that finds or creates a tag, and the tags below it,
// ticked when the workspace carries them. The core filters them (case and accents aside, those
// starting with the text first), offers « Créer » when no tag is the same, and says when the
// workspace has as many tags as it can.

/// The tag picker of a workspace (a popover's content). A click or ↩ ticks or unticks a tag at
/// once; ↑ ↓ move the highlight; Échap closes.
struct TagPicker: View {
    /// The workspace's tags.
    let chosen: [String]
    /// Every tag in use, with how many workspaces carry it.
    let tags: [TagView]
    /// The workspace's new tags, after each click (the core cleans them).
    let onChange: ([String]) -> Void

    @State private var query: String
    /// The workspace's tags as ticked here: they change at the click, before the core answers.
    @State private var picked: [String]
    /// The row ↩ acts on: the first one as soon as something is typed.
    @State private var highlight: Int?
    @FocusState private var isFocused: Bool
    @Environment(\.dismiss) private var dismiss
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    static let width: CGFloat = 260
    /// About eight rows, then the list scrolls.
    private static let maxListHeight: CGFloat = 252
    private static let rowHeight: CGFloat = 30

    init(chosen: [String], tags: [TagView], query: String = "", onChange: @escaping ([String]) -> Void) {
        self.chosen = chosen
        self.tags = tags
        self.onChange = onChange
        _query = State(initialValue: query)
        _picked = State(initialValue: chosen)
        _highlight = State(initialValue: Self.firstHighlight(for: query))
    }

    var body: some View {
        let result = tagQuery(query: query, all: tags.map(\.name), chosen: picked)
        let rows = Self.rows(of: result)
        VStack(alignment: .leading, spacing: 0) {
            field(rows, full: result.full)
                .padding(10)
            if let fullLabel = result.fullLabel {
                Text(fullLabel)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .padding(.horizontal, 16)
                    .padding(.bottom, Theme.Space.s2)
            }
            if rows.isEmpty {
                Text(tr("Aucun tag pour l’instant. Un nom tapé ici crée le premier."))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.horizontal, 16)
                    .padding(.bottom, 14)
            } else {
                list(rows, full: result.full)
            }
        }
        .frame(width: Self.width, alignment: .leading)
        .onAppear { isFocused = true }
        .onChange(of: query) { _, text in highlight = Self.firstHighlight(for: text) }
        // The core's answer (or a change made elsewhere) wins over what was ticked here.
        .onChange(of: chosen) { _, tags in picked = tags }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Tags du workspace"))
    }

    // MARK: Field

    private var prompt: String { tr("Rechercher ou créer un tag") }

    /// A tag icon then the text, in the look of the window's fields; focused as the bubble opens.
    private func field(_ rows: [Row], full: Bool) -> some View {
        HStack(spacing: Theme.Space.s2) {
            Image(systemName: "tag")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            if drawsFieldsAsText {
                // The renderer cannot draw a text field.
                Text(query.isEmpty ? prompt : query)
                    .font(.system(size: 13))
                    .foregroundStyle(query.isEmpty ? Palette.ink3 : Palette.ink)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(prompt, text: $query, prompt: Text(prompt).foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                    .focused($isFocused)
                    .onSubmit { submit(rows, full: full) }
                    .onKeyPress(.downArrow) {
                        move(by: 1, count: rows.count)
                        return .handled
                    }
                    .onKeyPress(.upArrow) {
                        move(by: -1, count: rows.count)
                        return .handled
                    }
                    .onExitCommand { dismiss() }
                    .accessibilityLabel(prompt)
            }
            if !query.isEmpty {
                Button {
                    query = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
                .buttonStyle(.plain)
                .help(tr("Effacer"))
                .accessibilityLabel(tr("Effacer la recherche"))
            }
        }
        .padding(.leading, 10)
        .padding(.trailing, 8)
        .frame(height: Theme.Size.controlMd)
        // The previews draw it as it opens: focused.
        .fieldChrome(isFocused: isFocused || drawsFieldsAsText)
        .onTapGesture { isFocused = true }
    }

    // MARK: List

    /// A tag of the list, or « Créer « … » » at its end.
    private enum Row: Identifiable {
        case tag(TagChoiceView)
        case create(name: String, label: String)

        var id: String {
            switch self {
            case .tag(let item): "tag/\(item.name)"
            case .create(let name, _): "create/\(name)"
            }
        }
    }

    private static func rows(of result: TagQueryView) -> [Row] {
        var rows = result.items.map(Row.tag)
        if let name = result.create {
            rows.append(.create(name: name, label: result.createLabel ?? name))
        }
        return rows
    }

    @ViewBuilder
    private func list(_ rows: [Row], full: Bool) -> some View {
        let height = min(CGFloat(rows.count) * Self.rowHeight + 6, Self.maxListHeight)
        if drawsScrollsAsClips {
            // The renderer cannot draw a scroll view: the top of the list, clipped.
            listRows(rows, full: full)
                .frame(height: height, alignment: .top)
                .clipped()
        } else {
            ScrollViewReader { proxy in
                ScrollView { listRows(rows, full: full) }
                    .scrollIndicators(.automatic)
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(height: height)
                    .onChange(of: highlight) { _, index in
                        guard let index, rows.indices.contains(index) else { return }
                        proxy.scrollTo(rows[index].id)
                    }
            }
        }
    }

    private func listRows(_ rows: [Row], full: Bool) -> some View {
        VStack(spacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                PopupRow(isSelected: index == highlight, isEnabled: isEnabled(row, full: full), action: { activate(row) }) {
                    rowContent(row)
                }
                .id(row.id)
            }
        }
        .padding(.horizontal, 6)
        .padding(.bottom, 6)
    }

    @ViewBuilder
    private func rowContent(_ row: Row) -> some View {
        switch row {
        case .tag(let item):
            HStack(spacing: Theme.Space.s2) {
                Image(systemName: "checkmark")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(Palette.ink)
                    .frame(width: 12)
                    .opacity(item.chosen ? 1 : 0)
                    .accessibilityHidden(true)
                Text(item.name)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.tail)
                Spacer(minLength: Theme.Space.s2)
                if let tag = tag(named: item.name) {
                    Text("\(tag.count)")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundStyle(Palette.ink3)
                        .accessibilityLabel(tag.countLabel)
                }
            }
            .accessibilityElement(children: .combine)
            .accessibilityValue(item.chosen ? tr("Coché") : tr("Non coché"))
        case .create(_, let label):
            HStack(spacing: Theme.Space.s2) {
                Image(systemName: "plus")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(Palette.ink2)
                    .frame(width: 12)
                    .accessibilityHidden(true)
                Text(label)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Spacer(minLength: 0)
            }
        }
    }

    private func tag(named name: String) -> TagView? {
        tags.first { WorkspaceTags.same($0.name, name) }
    }

    // MARK: Doing

    /// Nothing is lit until something is typed: ↩ in an empty field does nothing.
    private static func firstHighlight(for query: String) -> Int? {
        query.trimmingCharacters(in: .whitespaces).isEmpty ? nil : 0
    }

    /// A full workspace can still lose a tag, not take one more.
    private func isEnabled(_ row: Row, full: Bool) -> Bool {
        switch row {
        case .tag(let item): item.chosen || !full
        case .create: !full
        }
    }

    private func move(by step: Int, count: Int) {
        guard count > 0 else { return }
        guard let current = highlight else {
            highlight = step > 0 ? 0 : count - 1
            return
        }
        highlight = min(max(0, current + step), count - 1)
    }

    /// ↩ : the lit row; then the field empties for the next tag.
    private func submit(_ rows: [Row], full: Bool) {
        guard let highlight, rows.indices.contains(highlight), isEnabled(rows[highlight], full: full) else { return }
        activate(rows[highlight])
        query = ""
    }

    private func activate(_ row: Row) {
        switch row {
        case .tag(let item):
            if WorkspaceTags.contains(picked, item.name) {
                picked.removeAll { WorkspaceTags.same($0, item.name) }
            } else {
                picked.append(item.name)
            }
        case .create(let name, _):
            picked.append(name)
            query = ""
        }
        onChange(picked)
    }
}

/// « Ajouter un tag » on a workspace's page, or « + » after its tags: the picker in a bubble
/// under it. The page's « ··· › Tags › Gérer les tags… » opens the same bubble.
struct TagPickerButton: View {
    let workspace: WorkspaceView
    let actions: WorkspaceActions
    @Binding var isPresented: Bool

    var body: some View {
        Button {
            isPresented.toggle()
        } label: {
            if workspace.tags.isEmpty {
                Label(tr("Ajouter un tag"), systemImage: "plus")
            } else {
                Image(systemName: "plus")
                    .font(.system(size: 10, weight: .semibold))
            }
        }
        .buttonStyle(.window(.quiet, size: .sm))
        .fixedSize()
        // Alone, its « + » lines up with the cell's label.
        .padding(.leading, workspace.tags.isEmpty ? -6 : 0)
        .help(tr("Les tags rangent les workspaces par usage (Freelance, Perso…) et filtrent la vue d’ensemble et la barre latérale."))
        .accessibilityLabel(workspace.tags.isEmpty ? tr("Ajouter un tag") : tr("Tags"))
        .popover(isPresented: $isPresented, arrowEdge: .bottom) {
            TagPicker(chosen: workspace.tags, tags: actions.tags) { actions.setTags(workspace.id, $0) }
        }
    }
}

extension View {
    /// The workspace's right-click menu (sidebar, overview); its « Gérer les tags… » opens the
    /// tag picker on this view, where the menu came from.
    func workspaceMenu(_ workspace: WorkspaceView, actions: WorkspaceActions, arrowEdge: Edge = .trailing) -> some View {
        modifier(WorkspaceMenu(workspace: workspace, actions: actions, arrowEdge: arrowEdge))
    }
}

private struct WorkspaceMenu: ViewModifier {
    let workspace: WorkspaceView
    let actions: WorkspaceActions
    let arrowEdge: Edge

    @State private var isPickingTags = false

    func body(content: Content) -> some View {
        content
            .contextMenu {
                WorkspaceContextMenu(workspace: workspace, actions: actions) { isPickingTags = true }
            }
            .popover(isPresented: $isPickingTags, arrowEdge: arrowEdge) {
                TagPicker(chosen: workspace.tags, tags: actions.tags) { actions.setTags(workspace.id, $0) }
            }
    }
}
