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

    /// From the Linear page: nothing in it yet but what the user types.
    var isBlank: Bool { title.isEmpty && description.isEmpty && workspaceId == nil }

    init(title: String = "", description: String = "", workspaceId: Int64? = nil) {
        self.title = title
        self.description = description
        self.workspaceId = workspaceId
    }

    init(_ draft: LinearIssueDraft, workspaceId: Int64?) {
        self.init(title: draft.title, description: draft.description, workspaceId: workspaceId)
    }
}

/// What the panel asks the core. The previews answer with samples.
struct LinearNewIssueSource {
    /// The menus, for a team once picked.
    var choices: (_ team: String?) -> LinearNewIssueChoices? = { _ in nil }
    var projects: (_ team: String) async -> [LinearFacetOption] = { _ in [] }
    var create: (LinearNewIssue) async -> LinearCreation = { _ in .refused("") }
}

/// The panel over the window, at the right: where an issue opens on the Linear page, under its
/// header; at the top of the other pages, and over the chat.
struct LinearNewIssueLayer: View {
    let linear: any LinearModel
    let state: WindowState
    /// « Créer et lancer… » (issue, workspace).
    let onLaunch: (String, Int64?) -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack(alignment: .topTrailing) {
            if let seed = state.newIssue {
                LinearNewIssuePanel(
                    seed: seed,
                    source: LinearNewIssueSource(
                        choices: { linear.linearNewIssueChoices(workspaceId: seed.workspaceId, team: $0) },
                        projects: { await linear.linearNewIssueProjects(team: $0, workspaceId: seed.workspaceId) },
                        create: { await linear.createLinearIssue($0) }),
                    onDone: { issue, launches in
                        state.finishIssue()
                        if launches {
                            onLaunch(issue.id, seed.workspaceId ?? issue.workspaceId)
                        } else {
                            state.show(WindowToast(message: tr("\(issue.identifier) est créée dans Linear : \(issue.title)")), for: 6)
                        }
                    },
                    onDraft: { state.keepDraft(title: $0, description: $1) },
                    onClose: { state.newIssue = nil }
                )
                .id(seed.id)
                .padding(10)
                .padding(.top, state.destination == .linear && !state.chat.isOverWindow ? LinearHeader.height : 0)
                .transition(reduceMotion ? .opacity : .move(edge: .trailing).combined(with: .opacity))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
        .animation(reduceMotion ? .easeOut(duration: 0.12) : .snappy(duration: 0.26), value: state.newIssue?.id)
    }
}

/// « Nouvelle issue », at the right of the window where an issue opens: the page stays readable and
/// usable beside it. The team at the top, a title and a description written as on a page, then the
/// priority, who it goes to and the project, each a list to choose from. It is created in Linear on
/// a click or on ⌘↩, and can become a task at once.
struct LinearNewIssuePanel: View {
    let source: LinearNewIssueSource
    /// Created; `launches`: « Créer et lancer… ».
    let onDone: (LinearIssueView, _ launches: Bool) -> Void
    /// The words as they are typed, to find them again after « Fermer ».
    var onDraft: (_ title: String, _ description: String) -> Void = { _, _ in }
    let onClose: () -> Void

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
    /// Its option in the list of the projects.
    private static let noProject = ""

    init(
        seed: LinearNewIssueSeed,
        source: LinearNewIssueSource,
        onDone: @escaping (LinearIssueView, Bool) -> Void,
        onDraft: @escaping (String, String) -> Void = { _, _ in },
        onClose: @escaping () -> Void,
        previewProjects: [LinearFacetOption] = [],
        previewPriority: String? = nil,
        previewError: String? = nil
    ) {
        self.source = source
        self.onDone = onDone
        self.onDraft = onDraft
        self.onClose = onClose
        _title = State(initialValue: seed.title)
        _description = State(initialValue: seed.description)
        let choices = source.choices(nil)
        _choices = State(initialValue: choices)
        _assignee = State(initialValue: choices?.assignees.first(where: \.selected)?.id)
        _projects = State(initialValue: previewProjects)
        _project = State(initialValue: previewProjects.first(where: \.selected)?.id)
        _priority = State(initialValue: previewPriority ?? Self.noPriority)
        _error = State(initialValue: previewError)
    }

    private var team: LinearFacetOption? { choices?.teams.first(where: \.selected) }
    /// On one line: a pasted title may hold several.
    private var trimmedTitle: String {
        title.split(whereSeparator: \.isNewline).joined(separator: " ").trimmingCharacters(in: .whitespaces)
    }
    private var canCreate: Bool { !trimmedTitle.isEmpty && team != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            bar
            Rectangle().fill(Palette.line).frame(height: 1)
            VStack(alignment: .leading, spacing: 10) {
                titleField
                descriptionField
            }
            .padding(20)
            if team != nil {
                properties
                    .padding(.horizontal, 20)
                    .padding(.bottom, Theme.Space.s4)
            } else {
                note(tr("Aucune équipe Linear lue : la page Linear dit où en est la lecture."), color: Palette.ink2)
            }
            if let error { note(error, symbol: "exclamationmark.triangle", color: Palette.danger) }
            Rectangle().fill(Palette.line).frame(height: 1)
            footer
        }
        .disabled(isBusy)
        .linearPanel()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Nouvelle issue Linear"))
        // A title already there would come selected: the first key would erase it.
        .onAppear { focus = title.isEmpty ? .title : .description }
        .onChange(of: title) { onDraft(title, description) }
        .onChange(of: description) { onDraft(title, description) }
        // The projects of the team picked: Linear refuses the others.
        .task(id: team?.id) {
            guard let team = team?.id else { return }
            let found = await source.projects(team)
            guard !Task.isCancelled, !found.isEmpty || projects.isEmpty else { return }
            projects = found
            project = found.first(where: \.selected)?.id
        }
    }

    // MARK: Bar

    /// « ● Portail ⌄ › Nouvelle issue »: where it goes.
    private var bar: some View {
        HStack(spacing: Theme.Space.s2) {
            if let team {
                ChoiceMenu(
                    title: tr("Équipe"), options: (choices?.teams ?? []).map(ChoiceOption.init), selection: team.id,
                    onChoose: pickTeam
                ) { option in
                    TintDot(color: Color(tint: color(of: option, in: choices?.teams)))
                } label: { isOpen in
                    ChoicePill(isOpen: isOpen) {
                        TintDot(color: Color(tint: team.color ?? ""))
                        Text(team.title).fontWeight(.medium)
                    }
                }
                Image(systemName: "chevron.right")
                    .font(.system(size: 9, weight: .semibold))
                    .foregroundStyle(Palette.ink3)
                    .accessibilityHidden(true)
            }
            Text(tr("Nouvelle issue"))
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Palette.ink2)
                .accessibilityAddTraits(.isHeader)
                .padding(.leading, team == nil ? 8 : 0)
            Spacer(minLength: Theme.Space.s2)
            ChatIconButton(label: tr("Fermer (Échap)"), systemImage: "xmark", action: onClose)
        }
        .padding(.leading, 12)
        .padding(.trailing, 10)
        .frame(height: 48)
        .background {
            Button(tr("Fermer (Échap)"), action: onClose)
                .keyboardShortcut(.cancelAction)
                .opacity(0)
                .accessibilityHidden(true)
        }
    }

    private func pickTeam(_ id: String) {
        let assigned = assignee
        choices = source.choices(id)
        // Another Linear workspace has other members.
        if choices?.assignees.contains(where: { $0.id == assigned }) != true {
            assignee = choices?.assignees.first(where: \.selected)?.id
        }
        projects = []
        project = nil
    }

    // MARK: Fields

    /// ↩ goes on to the description.
    @ViewBuilder
    private var titleField: some View {
        Group {
            if drawsFieldsAsText {
                Text(title.isEmpty ? tr("Titre de l’issue") : title)
                    .foregroundStyle(title.isEmpty ? Palette.ink3 : Palette.ink)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(
                    tr("Titre de l’issue"), text: $title,
                    prompt: Text(tr("Titre de l’issue")).foregroundStyle(Palette.ink3), axis: .vertical
                )
                .textFieldStyle(.plain)
                .foregroundStyle(Palette.ink)
                .lineLimit(1...4)
                .focused($focus, equals: .title)
                .onSubmit { focus = .description }
            }
        }
        .font(.system(size: 18, weight: .semibold))
        .fixedSize(horizontal: false, vertical: true)
    }

    /// As tall as its words, within the window; past it, it scrolls.
    private var descriptionField: some View {
        // The editor has no height of its own: the same words, unseen, give it theirs.
        Text(description.isEmpty ? tr("Description, en Markdown") : description + "\n")
            .foregroundStyle(description.isEmpty ? Palette.ink3 : Palette.ink)
            .opacity(drawsFieldsAsText || description.isEmpty ? 1 : 0)
            .accessibilityHidden(true)
            .frame(maxWidth: .infinity, minHeight: 150, alignment: .topLeading)
            .overlay {
                if !drawsFieldsAsText {
                    TextEditor(text: $description)
                        .scrollContentBackground(.hidden)
                        .foregroundStyle(Palette.ink)
                        .focused($focus, equals: .description)
                        // Its text starts 5 pt in: lined up with the title's.
                        .padding(.horizontal, -5)
                        .accessibilityLabel(tr("Description, en Markdown"))
                }
            }
            .font(.system(size: 13))
            .lineSpacing(3)
    }

    // MARK: Properties

    private var properties: some View {
        FlowLayout(spacing: 6, lineSpacing: 6) {
            ChoiceMenu(
                title: tr("Priorité"), options: (choices?.priorities ?? []).map(ChoiceOption.init), selection: priority,
                width: 190, onChoose: { priority = $0 }
            ) { option in
                LinearPriorityIcon(option: option)
            } label: { isOpen in
                let shown = choices?.priorities.first { $0.id == priority }
                ChoicePill(isOpen: isOpen) {
                    if let shown { LinearPriorityIcon(option: ChoiceOption(shown)) }
                    value(shown?.title ?? tr("Sans priorité"), isMissing: priority == Self.noPriority)
                }
            }
            ChoiceMenu(
                title: tr("Assignation"), options: (choices?.assignees ?? []).map(ChoiceOption.init), selection: assignee,
                onChoose: { assignee = $0 }
            ) { option in
                LinearAssigneeBadge(initials: person(option.id)?.initials, name: option.title, size: 18)
            } label: { isOpen in
                let shown = assignee.flatMap(person)
                ChoicePill(isOpen: isOpen) {
                    LinearAssigneeBadge(initials: shown?.initials, name: shown?.title ?? "", size: 16)
                    value(shown?.title ?? tr("Sans assignation"), isMissing: shown?.initials == nil)
                }
            }
            ChoiceMenu(
                title: tr("Projet"),
                options: [ChoiceOption(id: Self.noProject, title: tr("Sans projet"))] + projects.map(ChoiceOption.init),
                selection: project ?? Self.noProject, onChoose: { project = $0 == Self.noProject ? nil : $0 }
            ) { option in
                projectMark(option.id)
            } label: { isOpen in
                ChoicePill(isOpen: isOpen) {
                    projectMark(project ?? Self.noProject)
                    value(projects.first { $0.id == project }?.title ?? tr("Sans projet"), isMissing: project == nil)
                }
            }
        }
    }

    private func value(_ text: String, isMissing: Bool) -> some View {
        Text(text)
            .foregroundStyle(isMissing ? Palette.ink2 : Palette.ink)
            .frame(maxWidth: 220, alignment: .leading)
            .fixedSize()
    }

    private func person(_ id: String) -> LinearFacetOption? { choices?.assignees.first { $0.id == id } }

    private func color(of option: ChoiceOption, in options: [LinearFacetOption]?) -> String {
        options?.first { $0.id == option.id }?.color ?? ""
    }

    @ViewBuilder
    private func projectMark(_ id: String) -> some View {
        if let color = projects.first(where: { $0.id == id })?.color {
            TintDot(color: Color(tint: color))
        } else {
            Image(systemName: "square.stack")
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
        }
    }

    // MARK: Foot

    private var footer: some View {
        HStack(spacing: Theme.Space.s2) {
            if isBusy {
                BusyIndicator(size: 12)
            } else {
                HStack(spacing: 6) {
                    KeyCaps(keys: ["⌘", "↩"])
                    Text(tr("pour créer"))
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                }
                .opacity(canCreate ? 1 : 0.5)
            }
            Spacer(minLength: Theme.Space.s3)
            Button(tr("Créer et lancer…")) { create(launches: true) }
                .buttonStyle(.window(.secondary))
                .disabled(!canCreate)
                .fixedSize()
                .help(tr("Crée l’issue, puis ouvre sa demande dans une nouvelle tâche, à relire et à envoyer."))
            Button(tr("Créer l’issue")) { create(launches: false) }
                .buttonStyle(.window(.accent))
                .keyboardShortcut(.return, modifiers: .command)
                .disabled(!canCreate)
                .fixedSize()
        }
        .padding(.leading, 20)
        .padding(.trailing, 12)
        .frame(height: 54)
    }

    private func note(_ text: String, symbol: String? = nil, color: Color) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            if let symbol { Image(systemName: symbol).symbolRenderingMode(.hierarchical) }
            Text(text).fixedSize(horizontal: false, vertical: true)
        }
        .font(.calloutText)
        .foregroundStyle(color)
        .padding(.horizontal, 20)
        .padding(.bottom, Theme.Space.s4)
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

extension ChoiceOption {
    init(_ option: LinearFacetOption) {
        self.init(id: option.id, title: option.title, detail: option.detail, section: option.section)
    }
}

extension View {
    /// What opens at the right of the page: an issue, or the one being written.
    func linearPanel() -> some View {
        let shape = RoundedRectangle(cornerRadius: 14, style: .continuous)
        return frame(width: LinearDetailPanel.width)
            .background(Palette.panel)
            .clipShape(shape)
            .overlay(shape.strokeBorder(Palette.line, lineWidth: 1))
            .overlayShadow()
            // A click in the panel is not one beside it.
            .contentShape(Rectangle())
            .onTapGesture {}
    }
}
