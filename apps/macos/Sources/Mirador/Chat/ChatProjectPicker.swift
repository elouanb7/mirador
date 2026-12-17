import MiradorCore
import SwiftUI

/// The project of a new conversation, in the composer's toolbar after the microphone: its name,
/// « Sans workspace », or « Projet à choisir » in orange when it is the user's turn (the
/// projects were found, none is chosen). A click opens the list: the projects found for the
/// request, every other one, « Sans workspace », and « Dans une copie isolée » when there is a
/// project.
struct ChatProjectChip: View {
    let pick: ChatProjectPick
    let onPick: (Int64) -> Void
    let onPickNoWorkspace: () -> Void
    let onChooseFolder: (ChatFolderChoice) -> Void

    @State private var isOpen = false
    @State private var isHovered = false
    @Environment(\.chatIsNarrow) private var isNarrow

    /// The name shows whole up to this width (then it is cut): the model, the effort and the
    /// titles of the buttons give way before it does.
    private var titleWidth: CGFloat { isNarrow ? 100 : 180 }

    var body: some View {
        Button { isOpen.toggle() } label: { label }
            .buttonStyle(.plain)
            .disabled(pick.isLaunching)
            .onHover { isHovered = $0 }
            .popover(isPresented: $isOpen, arrowEdge: .top) {
                ChatProjectMenu(
                    pick: pick,
                    onPick: { id in
                        isOpen = false
                        onPick(id)
                    },
                    onPickNoWorkspace: {
                        isOpen = false
                        onPickNoWorkspace()
                    },
                    onChooseFolder: { choice in
                        isOpen = false
                        onChooseFolder(choice)
                    }
                )
            }
            .help(help)
            .accessibilityLabel(tr("Projet de la demande"))
            .accessibilityValue(title)
            .accessibilityHint(tr("Choisir le projet, ou une copie isolée"))
    }

    private var label: some View {
        HStack(spacing: 5) {
            if pick.isSearching {
                BusyIndicator(size: 10)
            } else {
                Image(systemName: symbol)
                    .font(.system(size: 11))
                    .foregroundStyle(pick.needsChoice ? Palette.signalText : Palette.ink3)
                    .accessibilityHidden(true)
            }
            Text(title)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(minWidth: min(Self.width(of: title), titleWidth), maxWidth: titleWidth, alignment: .leading)
                .fixedSize()
            Image(systemName: "chevron.down")
                .font(.system(size: 8, weight: .bold))
                .accessibilityHidden(true)
        }
        .font(.system(size: 12))
        .foregroundStyle(color)
        .padding(.horizontal, 8)
        .frame(height: 28)
        .background(
            RoundedRectangle(cornerRadius: 7, style: .continuous)
                .fill(isOpen ? Palette.controlFillHover : (isHovered ? Palette.controlFill : .clear))
        )
        .contentShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
    }

    private var title: String {
        if pick.isNoWorkspace { return tr("Sans workspace") }
        if let current = pick.current { return current.name }
        if pick.isSearching { return tr("Recherche…") }
        if !pick.hasQuery { return tr("Projet") }
        if pick.choices.isEmpty { return tr("Aucun projet trouvé") }
        return tr("Projet à choisir")
    }

    private var symbol: String {
        if pick.isNoWorkspace { return "tray" }
        if pick.folder?.isIsolated == true { return "arrow.triangle.branch" }
        return "folder"
    }

    /// Orange only when the user has to choose: it is their turn.
    private var color: Color {
        if pick.needsChoice { return Palette.signalText }
        return pick.current != nil || pick.isNoWorkspace ? Palette.ink : Palette.ink2
    }

    private var help: String {
        if pick.isNoWorkspace {
            let folder = pick.noWorkspaceFolder ?? tr("le dossier de Réglages › Workspaces")
            return tr("Une session ponctuelle, dans \(folder), hors de tout workspace")
        }
        if let current = pick.current {
            return pick.isPicked
                ? tr("\(current.name), choisi : un clic pour changer de projet")
                : tr("\(current.name), détecté d’après la demande : un clic pour changer de projet")
        }
        if pick.isSearching { return tr("Recherche du projet…") }
        if !pick.hasQuery { return tr("Le projet se détecte à la saisie ; un clic pour le choisir") }
        return tr("Projet à choisir")
    }

    private static func width(of text: String) -> CGFloat {
        ceil((text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: 12)]).width)
    }
}

/// The list the project's button opens: a filter, the projects found for the request, the
/// others, then « Sans workspace » and « Dans une copie isolée ».
struct ChatProjectMenu: View {
    let pick: ChatProjectPick
    let onPick: (Int64) -> Void
    let onPickNoWorkspace: () -> Void
    let onChooseFolder: (ChatFolderChoice) -> Void

    var body: some View {
        let others = pick.all.filter { choice in !pick.choices.contains { $0.id == choice.id } }
        ChatProjectList(
            projects: others,
            suggested: pick.choices,
            checked: pick.isNoWorkspace ? nil : pick.selected,
            footer: AnyView(footer),
            onChoose: onPick
        )
    }

    private var footer: some View {
        VStack(spacing: 0) {
            PopupRow(isSelected: false, isEnabled: true, action: onPickNoWorkspace) {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(tr("Sans workspace"))
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                    Spacer(minLength: 8)
                    if let folder = pick.noWorkspaceFolder {
                        Text(folder)
                            .font(.system(size: 11))
                            .foregroundStyle(Palette.ink3)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    ProjectCheck(isOn: pick.isNoWorkspace)
                }
            }
            .help(tr("Une session ponctuelle, hors de tout workspace"))
            if let folder = pick.folder, pick.selected != nil, !pick.isNoWorkspace {
                let isRepository = folder.sources?.isEmpty != true
                PopupRow(isSelected: false, isEnabled: isRepository, action: {
                    var choice = folder.choice
                    choice.isIsolated.toggle()
                    onChooseFolder(choice)
                }) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(tr("Dans une copie isolée"))
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                        Spacer(minLength: 8)
                        if !isRepository {
                            Text(tr("pas un dépôt git"))
                                .font(.system(size: 11))
                                .foregroundStyle(Palette.ink3)
                                .lineLimit(1)
                        }
                        ProjectCheck(isOn: folder.isIsolated)
                    }
                }
                .help(isRepository
                    ? tr("La session travaille dans une copie du projet, sur sa propre branche : plusieurs sessions avancent en même temps sans toucher aux mêmes fichiers. Les copies se gèrent sur la page du workspace.")
                    : tr("Ce projet n’est pas un dépôt git : une copie isolée part d’un dépôt."))
            }
        }
        .padding(6)
    }
}

/// ✓ at the end of the row chosen.
private struct ProjectCheck: View {
    let isOn: Bool

    var body: some View {
        Image(systemName: "checkmark")
            .font(.system(size: 11, weight: .semibold))
            .foregroundStyle(Palette.ink2)
            .opacity(isOn ? 1 : 0)
            .accessibilityHidden(!isOn)
    }
}

/// The project's list: a filter field, the projects found for the request (« Pour cette
/// demande »), the others (name, client on the right; ✓ on the one chosen), then `footer`.
struct ChatProjectList: View {
    let projects: [WorkspaceChoice]
    /// Found for the request, shown first while nothing is typed in the filter.
    var suggested: [WorkspaceChoice] = []
    /// The project chosen: ✓.
    var checked: Int64? = nil
    /// Under the list: « Sans workspace », « Dans une copie isolée ».
    var footer: AnyView? = nil
    let onChoose: (Int64) -> Void

    @State private var query: String
    @State private var selected = 0
    @FocusState private var isFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    /// About nine rows, then the list scrolls.
    static let maxListHeight: CGFloat = 296
    private static let rowHeight: CGFloat = 30
    private static let headingHeight: CGFloat = 24
    private static let width: CGFloat = 280

    init(
        projects: [WorkspaceChoice], suggested: [WorkspaceChoice] = [], checked: Int64? = nil,
        footer: AnyView? = nil, query: String = "", onChoose: @escaping (Int64) -> Void
    ) {
        self.projects = projects
        self.suggested = suggested
        self.checked = checked
        self.footer = footer
        self.onChoose = onChoose
        _query = State(initialValue: query)
    }

    private var isFiltering: Bool { !query.trimmingCharacters(in: .whitespaces).isEmpty }

    /// The rows, in order (↑↓ walk them): the suggestions then the others; filtered as one types.
    private var shown: [WorkspaceChoice] {
        let every = suggested + projects.filter { project in !suggested.contains { $0.id == project.id } }
        let text = query.trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return every }
        return every.filter {
            $0.name.localizedStandardContains(text) || ($0.client?.localizedStandardContains(text) ?? false)
        }
    }

    /// The headings over the two groups, while nothing is typed and there are suggestions.
    private var showsGroups: Bool { !isFiltering && !suggested.isEmpty }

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
            if let footer {
                Rectangle().fill(Palette.line).frame(height: 1)
                footer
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
        let headings: CGFloat = showsGroups ? (rows.count > suggested.count ? 2 : 1) : 0
        let height = min(CGFloat(rows.count) * Self.rowHeight + headings * Self.headingHeight + 12, Self.maxListHeight)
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
                if showsGroups, index == 0 {
                    heading(tr("Pour cette demande"))
                } else if showsGroups, index == suggested.count {
                    heading(tr("Autres projets"))
                }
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
                        if checked != nil {
                            ProjectCheck(isOn: project.id == checked)
                        }
                    }
                }
                .id(project.id)
                .accessibilityAddTraits(project.id == checked ? .isSelected : [])
                .accessibilityLabel(project.client.map { "\(project.name), \($0)" } ?? project.name)
            }
        }
        .padding(6)
    }

    private func heading(_ title: String) -> some View {
        Text(title)
            .font(.system(size: 11, weight: .medium))
            .foregroundStyle(Palette.ink3)
            .padding(.horizontal, 10)
            .frame(maxWidth: .infinity, minHeight: Self.headingHeight - 2, alignment: .bottomLeading)
            .padding(.bottom, 2)
            .accessibilityAddTraits(.isHeader)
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
