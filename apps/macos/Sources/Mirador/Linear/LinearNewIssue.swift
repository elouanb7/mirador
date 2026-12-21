import MiradorCore
import SwiftUI

/// What « Nouvelle issue » starts with: empty from the Linear page, the words of an item « À
/// valider », of a review or of an alert from elsewhere.
struct LinearNewIssueSeed: Identifiable {
    let id = UUID()
    var title = ""
    var description = ""
    /// The workspace it is about: its team and its project in Linear come first.
    var workspaceId: Int64?

    init(title: String = "", description: String = "", workspaceId: Int64? = nil) {
        self.title = title
        self.description = description
        self.workspaceId = workspaceId
    }

    init(_ draft: LinearIssueDraft, workspaceId: Int64?) {
        self.init(title: draft.title, description: draft.description, workspaceId: workspaceId)
    }
}

/// What the sheet asks the core. The previews answer with samples.
struct LinearNewIssueSource {
    /// The menus, for a team once picked.
    var choices: (_ team: String?) -> LinearNewIssueChoices? = { _ in nil }
    var projects: (_ team: String) async -> [LinearFacetOption] = { _ in [] }
    var create: (LinearNewIssue) async -> LinearCreation = { _ in .refused("") }
}

/// « Nouvelle issue »: a title, a description, then the team, the project, the priority and who
/// it goes to. It is created in Linear on a click, and can become a task at once.
struct LinearNewIssueSheet: View {
    let source: LinearNewIssueSource
    /// Created; `launches`: « Créer et lancer… ».
    let onDone: (LinearIssueView, _ launches: Bool) -> Void
    let onCancel: () -> Void

    @State private var title: String
    @State private var description: String
    @State private var choices: LinearNewIssueChoices?
    @State private var projects: [LinearFacetOption] = []
    @State private var project: String?
    @State private var priority = Self.noPriority
    @State private var assignee: String?
    @State private var isBusy = false
    @State private var error: String?
    @FocusState private var focus: Field?
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    private enum Field { case title, description }
    private static let noPriority = "0"

    init(
        seed: LinearNewIssueSeed,
        source: LinearNewIssueSource,
        onDone: @escaping (LinearIssueView, Bool) -> Void,
        onCancel: @escaping () -> Void,
        previewProjects: [LinearFacetOption] = [],
        previewError: String? = nil
    ) {
        self.source = source
        self.onDone = onDone
        self.onCancel = onCancel
        _title = State(initialValue: seed.title)
        _description = State(initialValue: seed.description)
        let choices = source.choices(nil)
        _choices = State(initialValue: choices)
        _assignee = State(initialValue: choices?.assignees.first(where: \.selected)?.id)
        _projects = State(initialValue: previewProjects)
        _project = State(initialValue: previewProjects.first(where: \.selected)?.id)
        _error = State(initialValue: previewError)
    }

    private var team: LinearFacetOption? { choices?.teams.first(where: \.selected) }
    private var trimmedTitle: String { title.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var canCreate: Bool { !trimmedTitle.isEmpty && team != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s4) {
            Text(tr("Nouvelle issue Linear"))
                .font(.system(size: 17, weight: .semibold))
                .foregroundStyle(Palette.ink)
                .accessibilityAddTraits(.isHeader)

            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                titleField
                descriptionField
            }

            if choices?.teams.isEmpty == false {
                properties
            } else {
                Text(tr("Aucune équipe Linear lue : la page Linear dit où en est la lecture."))
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink2)
            }

            if let error {
                Label {
                    Text(error).fixedSize(horizontal: false, vertical: true)
                } icon: {
                    Image(systemName: "exclamationmark.triangle").symbolRenderingMode(.hierarchical)
                }
                .font(.calloutText)
                .foregroundStyle(Palette.danger)
            }

            HStack(spacing: Theme.Space.s2) {
                if isBusy { BusyIndicator(size: 12) }
                Spacer(minLength: Theme.Space.s3)
                Button(tr("Annuler"), action: onCancel)
                    .buttonStyle(.window(.secondary))
                    .keyboardShortcut(.cancelAction)
                    .fixedSize()
                Button(tr("Créer et lancer…")) { create(launches: true) }
                    .buttonStyle(.window(.secondary))
                    .disabled(!canCreate)
                    .fixedSize()
                    .help(tr("Crée l’issue, puis ouvre sa demande dans une nouvelle tâche, à relire et à envoyer."))
                Button(tr("Créer l’issue")) { create(launches: false) }
                    .buttonStyle(.window(.accent))
                    .keyboardShortcut(.defaultAction)
                    .disabled(!canCreate)
                    .fixedSize()
            }
            .padding(.top, Theme.Space.s2)
        }
        .disabled(isBusy)
        .padding(24)
        .frame(width: 560, alignment: .leading)
        .background(Palette.paper)
        .onAppear { focus = .title }
        // The projects of the team picked: Linear refuses the others.
        .task(id: team?.id) {
            guard let team = team?.id else { return }
            let found = await source.projects(team)
            guard !Task.isCancelled, !found.isEmpty || projects.isEmpty else { return }
            projects = found
            project = found.first(where: \.selected)?.id
        }
    }

    // MARK: Fields

    @ViewBuilder
    private var titleField: some View {
        Group {
            if drawsFieldsAsText {
                Text(title.isEmpty ? tr("Titre de l’issue") : title)
                    .foregroundStyle(title.isEmpty ? Palette.ink3 : Palette.ink)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(tr("Titre de l’issue"), text: $title)
                    .textFieldStyle(.plain)
                    .focused($focus, equals: .title)
            }
        }
        .font(.system(size: 14, weight: .medium))
        .padding(.horizontal, 10)
        .frame(height: 36)
        .fieldChrome(isFocused: focus == .title)
    }

    @ViewBuilder
    private var descriptionField: some View {
        let height: CGFloat = 170
        Group {
            if drawsFieldsAsText {
                Text(description.isEmpty ? tr("Description, en Markdown") : description)
                    .foregroundStyle(description.isEmpty ? Palette.ink3 : Palette.ink)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 8)
                    .clipped()
            } else {
                TextEditor(text: $description)
                    .scrollContentBackground(.hidden)
                    .focused($focus, equals: .description)
                    .padding(.horizontal, 5)
                    .padding(.vertical, 8)
                    .overlay(alignment: .topLeading) {
                        if description.isEmpty {
                            Text(tr("Description, en Markdown"))
                                .foregroundStyle(Palette.ink3)
                                .padding(.horizontal, 10)
                                .padding(.vertical, 8)
                                .allowsHitTesting(false)
                                .accessibilityHidden(true)
                        }
                    }
                    .accessibilityLabel(tr("Description, en Markdown"))
            }
        }
        .font(.system(size: 13))
        .frame(height: height)
        .fieldChrome(isFocused: focus == .description)
    }

    // MARK: Properties

    private var properties: some View {
        Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 14, verticalSpacing: 10) {
            row(tr("Équipe")) {
                picker(tr("Équipe"), sections(choices?.teams ?? []), selection: team?.id) { id in
                    guard id != team?.id else { return }
                    let assigned = assignee
                    choices = source.choices(id)
                    // Another Linear workspace has other members.
                    if choices?.assignees.contains(where: { $0.id == assigned }) != true {
                        assignee = choices?.assignees.first(where: \.selected)?.id
                    }
                    projects = []
                    project = nil
                }
            }
            row(tr("Projet")) {
                picker(tr("Projet"), [("", projects)], selection: project, none: tr("Sans projet")) { project = $0 }
            }
            row(tr("Priorité")) {
                picker(tr("Priorité"), [("", choices?.priorities ?? [])], selection: priority) { priority = $0 ?? Self.noPriority }
            }
            row(tr("Assignation")) {
                picker(tr("Assignation"), [("", choices?.assignees ?? [])], selection: assignee) { assignee = $0 }
            }
        }
    }

    private func row(_ name: String, @ViewBuilder _ content: () -> some View) -> some View {
        GridRow {
            Text(name)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .frame(width: 84, alignment: .leading)
            content()
        }
    }

    /// The teams under their Linear workspace, when several are read.
    private func sections(_ options: [LinearFacetOption]) -> [(String, [LinearFacetOption])] {
        var sections: [(String, [LinearFacetOption])] = []
        for option in options {
            let name = option.section ?? ""
            if sections.last?.0 == name {
                sections[sections.count - 1].1.append(option)
            } else {
                sections.append((name, [option]))
            }
        }
        return sections
    }

    private func picker(
        _ name: String, _ sections: [(String, [LinearFacetOption])], selection: String?, none: String? = nil,
        onChoose: @escaping (String?) -> Void
    ) -> some View {
        let options = sections.flatMap(\.1)
        let shown = options.first { $0.id == selection }?.title ?? none ?? ""
        return Menu {
            if let none {
                Button { onChoose(nil) } label: { choice(none, isChosen: selection == nil) }
                Divider()
            }
            ForEach(sections, id: \.0) { section in
                Section(section.0) {
                    ForEach(section.1, id: \.id) { option in
                        Button { onChoose(option.id) } label: { choice(option.title, isChosen: option.id == selection) }
                    }
                }
            }
        } label: {
            HStack(spacing: 6) {
                Text(shown).lineLimit(1)
                Image(systemName: "chevron.up.chevron.down")
                    .font(.system(size: 9, weight: .medium))
                    .foregroundStyle(Palette.ink3)
                    .accessibilityHidden(true)
            }
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.window(.secondary, size: .sm))
        .fixedSize()
        .accessibilityLabel(name)
        .accessibilityValue(shown)
    }

    @ViewBuilder
    private func choice(_ title: String, isChosen: Bool) -> some View {
        if isChosen { Label(title, systemImage: "checkmark") } else { Text(title) }
    }

    private func create(launches: Bool) {
        guard canCreate, !isBusy, let team = team?.id else { return }
        isBusy = true
        error = nil
        let issue = LinearNewIssue(
            team: team, title: trimmedTitle, description: description, priority: priority, project: project,
            assignee: assignee ?? "")
        Task {
            let result = await source.create(issue)
            isBusy = false
            switch result {
            case .created(let created): onDone(created, launches)
            case .refused(let reason): error = reason
            }
        }
    }
}
