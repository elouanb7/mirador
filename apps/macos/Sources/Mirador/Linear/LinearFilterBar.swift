import MiradorCore
import SwiftUI

// The Linear page's filters and order. The core works out the options, their counts and their
// words (`linear::filter`); what was chosen is a display preference, kept between launches.

/// What the Linear page shows, in `UserDefaults`.
enum LinearShownPreference {
    private static let organizations = "linear.filter.organizations"
    private static let teams = "linear.filter.teams"
    private static let projects = "linear.filter.projects"
    private static let labels = "linear.filter.labels"
    private static let assignees = "linear.filter.assignees"
    private static let sort = "linear.sort"

    static let everything = LinearShown(
        organizations: [], teams: [], projects: [], labels: [], assignees: [], sort: .updated)

    static func read(from defaults: UserDefaults = .standard) -> LinearShown {
        LinearShown(
            organizations: defaults.stringArray(forKey: organizations) ?? [],
            teams: defaults.stringArray(forKey: teams) ?? [],
            projects: defaults.stringArray(forKey: projects) ?? [],
            labels: defaults.stringArray(forKey: labels) ?? [],
            assignees: defaults.stringArray(forKey: assignees) ?? [],
            sort: LinearSort(preference: defaults.string(forKey: sort)))
    }

    static func write(_ shown: LinearShown, to defaults: UserDefaults = .standard) {
        defaults.set(shown.organizations, forKey: organizations)
        defaults.set(shown.teams, forKey: teams)
        defaults.set(shown.projects, forKey: projects)
        defaults.set(shown.labels, forKey: labels)
        defaults.set(shown.assignees, forKey: assignees)
        defaults.set(shown.sort.preference, forKey: sort)
    }
}

extension LinearSort {
    /// Its name in the preferences: never shown.
    fileprivate var preference: String {
        switch self {
        case .updated: "updated"
        case .priority: "priority"
        case .dueDate: "dueDate"
        case .team: "team"
        }
    }

    fileprivate init(preference: String?) {
        self = [.updated, .priority, .dueDate, .team].first { $0.preference == preference } ?? .updated
    }
}

extension LinearShown {
    /// Ticks or unticks an option of a filter.
    func toggling(_ id: String, in kind: LinearFacetKind) -> LinearShown {
        var next = self
        let toggle = { (ids: inout [String]) in
            if ids.contains(id) { ids.removeAll { $0 == id } } else { ids.append(id) }
        }
        switch kind {
        case .organization: toggle(&next.organizations)
        case .team: toggle(&next.teams)
        case .project: toggle(&next.projects)
        case .label: toggle(&next.labels)
        case .assignee: toggle(&next.assignees)
        }
        return next
    }

    /// One filter back to everything.
    func clearing(_ kind: LinearFacetKind) -> LinearShown {
        var next = self
        switch kind {
        case .organization: next.organizations = []
        case .team: next.teams = []
        case .project: next.projects = []
        case .label: next.labels = []
        case .assignee: next.assignees = []
        }
        return next
    }

    /// Every filter back to everything, the order kept.
    var withoutFilters: LinearShown {
        LinearShown(organizations: [], teams: [], projects: [], labels: [], assignees: [], sort: sort)
    }
}

/// Above the issues: the filters (Linear workspace when several, team, project, label,
/// assignee), « Effacer les filtres »; the order at the right. Linear applies them: the columns
/// are read again.
struct LinearFilterBar: View {
    let board: LinearBoardView
    let shown: LinearShown
    let onChange: (LinearShown) -> Void

    private var isFiltered: Bool { board.facets.contains(where: \.active) }

    var body: some View {
        HStack(alignment: .top, spacing: Theme.Space.s3) {
            FlowLayout(spacing: Theme.Space.s2, lineSpacing: Theme.Space.s2) {
                ForEach(board.facets, id: \.kind) { facet in
                    LinearFacetButton(
                        facet: facet,
                        onToggle: { onChange(shown.toggling($0, in: facet.kind)) },
                        onClear: { onChange(shown.clearing(facet.kind)) }
                    )
                }
                if isFiltered {
                    Button(tr("Effacer les filtres")) { onChange(shown.withoutFilters) }
                        .buttonStyle(.window(.quiet, size: .sm))
                        .fixedSize()
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            sortMenu
        }
    }

    private var sortTitle: String {
        board.sorts.first { $0.sort == shown.sort }?.title ?? ""
    }

    private var sortMenu: some View {
        Menu {
            Picker(tr("Trier par"), selection: Binding(
                get: { shown.sort },
                set: { sort in
                    var next = shown
                    next.sort = sort
                    onChange(next)
                }
            )) {
                ForEach(board.sorts, id: \.sort) { option in
                    Text(option.title).tag(option.sort)
                }
            }
            .pickerStyle(.inline)
        } label: {
            Label(sortTitle, systemImage: "arrow.up.arrow.down")
        }
        .menuStyle(.button)
        .buttonStyle(.window(.secondary, size: .sm))
        .fixedSize()
        .help(tr("Trier les issues"))
        .accessibilityLabel(tr("Trier par"))
        .accessibilityValue(sortTitle)
    }
}

/// A filter: what it keeps on its button (« Toutes les équipes », « 2 équipes »), in the accent
/// once something is chosen; its options in a bubble that stays open, to tick several.
private struct LinearFacetButton: View {
    let facet: LinearFacet
    let onToggle: (String) -> Void
    let onClear: () -> Void

    @State private var isPresented = false

    private var icon: String {
        switch facet.kind {
        case .organization: "building.2"
        case .team: "person.2"
        case .project: "square.stack"
        case .label: "tag"
        case .assignee: "person"
        }
    }

    var body: some View {
        Button {
            isPresented.toggle()
        } label: {
            Label(facet.label, systemImage: icon)
                .lineLimit(1)
        }
        .buttonStyle(.window(facet.active ? .accent : .secondary, size: .sm))
        .fixedSize()
        .help(tr("Filtrer : \(facet.title)"))
        .accessibilityLabel(facet.title)
        .accessibilityValue(facet.label)
        .popover(isPresented: $isPresented, arrowEdge: .bottom) {
            LinearFacetList(facet: facet, onToggle: onToggle, onClear: onClear)
        }
    }
}

/// The options of a filter, ticked or not; under their Linear workspace when several are read.
/// « Tout afficher » unticks them all.
struct LinearFacetList: View {
    let facet: LinearFacet
    let onToggle: (String) -> Void
    let onClear: () -> Void

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    private static let width: CGFloat = 270
    private static let maxHeight: CGFloat = 320

    /// The options, under each section's title; the core sorted them by section.
    private var sections: [(title: String?, options: [LinearFacetOption])] {
        var sections: [(title: String?, options: [LinearFacetOption])] = []
        for option in facet.options {
            if sections.last.map({ $0.title == option.section }) == true {
                sections[sections.count - 1].options.append(option)
            } else {
                sections.append((option.section, [option]))
            }
        }
        return sections
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Theme.Space.s2) {
                Text(facet.title)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(Palette.ink2)
                Spacer(minLength: 0)
                Button(tr("Tout afficher"), action: onClear)
                    .buttonStyle(.window(.quiet, size: .sm))
                    .fixedSize()
                    .opacity(facet.active ? 1 : 0)
                    .allowsHitTesting(facet.active)
                    .accessibilityHidden(!facet.active)
            }
            .padding(.leading, 16)
            .padding(.trailing, 8)
            .padding(.top, 8)
            .padding(.bottom, 2)
            if drawsScrollsAsClips {
                rows
            } else {
                ScrollView { rows }
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(maxHeight: Self.maxHeight)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(width: Self.width, alignment: .leading)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(facet.title)
    }

    private var rows: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(sections.enumerated()), id: \.offset) { _, section in
                if let title = section.title {
                    Text(title)
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                        .padding(.horizontal, 10)
                        .padding(.top, 8)
                        .padding(.bottom, 2)
                        .accessibilityAddTraits(.isHeader)
                }
                ForEach(section.options, id: \.id) { option in
                    PopupRow(isSelected: false, isEnabled: true, action: { onToggle(option.id) }) {
                        row(option)
                    }
                }
            }
        }
        .padding(.horizontal, 6)
        .padding(.bottom, 6)
    }

    private func row(_ option: LinearFacetOption) -> some View {
        HStack(spacing: Theme.Space.s2) {
            CheckboxMark(isOn: option.selected)
            Text(option.title)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.tail)
            if let detail = option.detail {
                Text(detail)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
            }
            Spacer(minLength: Theme.Space.s2)
        }
        .accessibilityElement(children: .combine)
        .accessibilityValue(option.selected ? tr("Coché") : tr("Non coché"))
    }
}

/// An issue's team, priority and due date on one line, under its title; its Linear workspace
/// first when several are read. Late or urgent stands out.
struct LinearIssueFacts: View {
    let issue: LinearIssueView

    var body: some View {
        let facts = facts
        if !facts.isEmpty {
            facts.dropFirst()
                .reduce(facts[0]) { line, fact in Text("\(line)\(Text(verbatim: " · "))\(fact)") }
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .truncationMode(.tail)
        }
    }

    private var facts: [Text] {
        var facts: [Text] = []
        if let organization = issue.organizationName {
            facts.append(Text(verbatim: organization))
        }
        if !issue.teamName.isEmpty {
            facts.append(Text(verbatim: issue.teamName))
        }
        if let priority = issue.priorityLabel {
            facts.append(
                Text(verbatim: priority)
                    .fontWeight(issue.urgent ? .semibold : .regular)
                    .foregroundStyle(issue.urgent ? Palette.ink : Palette.ink3))
        }
        if let due = issue.dueLabel {
            facts.append(Text(verbatim: due).foregroundStyle(issue.overdue ? Palette.danger : Palette.ink3))
        }
        return facts
    }
}
