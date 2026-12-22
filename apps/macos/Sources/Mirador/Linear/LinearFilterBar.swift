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
    private static let hiddenColumns = "linear.hiddenColumns"

    static let everything = LinearShown(
        organizations: [], teams: [], projects: [], labels: [], assignees: [], sort: .updated, search: "",
        hiddenColumns: [])

    static func read(from defaults: UserDefaults = .standard) -> LinearShown {
        LinearShown(
            organizations: defaults.stringArray(forKey: organizations) ?? [],
            teams: defaults.stringArray(forKey: teams) ?? [],
            projects: defaults.stringArray(forKey: projects) ?? [],
            labels: defaults.stringArray(forKey: labels) ?? [],
            assignees: defaults.stringArray(forKey: assignees) ?? [],
            sort: LinearSort(preference: defaults.string(forKey: sort)),
            // A search does not outlive the app.
            search: "",
            hiddenColumns: defaults.stringArray(forKey: hiddenColumns) ?? [])
    }

    static func write(_ shown: LinearShown, to defaults: UserDefaults = .standard) {
        defaults.set(shown.organizations, forKey: organizations)
        defaults.set(shown.teams, forKey: teams)
        defaults.set(shown.projects, forKey: projects)
        defaults.set(shown.labels, forKey: labels)
        defaults.set(shown.assignees, forKey: assignees)
        defaults.set(shown.sort.preference, forKey: sort)
        defaults.set(shown.hiddenColumns, forKey: hiddenColumns)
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

    /// Every filter back to everything; the order, the search and the columns kept.
    var withoutFilters: LinearShown {
        LinearShown(
            organizations: [], teams: [], projects: [], labels: [], assignees: [], sort: sort, search: search,
            hiddenColumns: hiddenColumns)
    }

    /// Shows a column, or hides it.
    func togglingColumn(_ key: String) -> LinearShown {
        var next = self
        if hiddenColumns.contains(key) {
            next.hiddenColumns.removeAll { $0 == key }
        } else {
            next.hiddenColumns.append(key)
        }
        return next
    }
}

/// Above the issues: the search, the filters (Linear workspace when several, team, project,
/// label, assignee), « Effacer les filtres »; at the right, the columns shown and the order.
/// Linear applies them: the columns are read again.
struct LinearFilterBar: View {
    let board: LinearBoardView
    let shown: LinearShown
    let onChange: (LinearShown) -> Void

    private var isFiltered: Bool { board.facets.contains(where: \.active) }

    var body: some View {
        HStack(alignment: .top, spacing: Theme.Space.s3) {
            FlowLayout(spacing: 6, lineSpacing: 6) {
                LinearSearchField(search: shown.search) { words in
                    var next = shown
                    next.search = words
                    onChange(next)
                }
                ForEach(board.facets, id: \.kind) { facet in
                    LinearFacetButton(
                        facet: facet,
                        onToggle: { onChange(shown.toggling($0, in: facet.kind)) },
                        onClear: { onChange(shown.clearing(facet.kind)) }
                    )
                }
                if isFiltered {
                    Button(tr("Effacer les filtres")) { onChange(shown.withoutFilters) }
                        .buttonStyle(.window(.quiet))
                        .fixedSize()
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 6) {
                LinearColumnsButton(options: board.columnOptions) { onChange(shown.togglingColumn($0)) } onShowAll: {
                    var next = shown
                    next.hiddenColumns = []
                    onChange(next)
                }
                LinearSortMenu(sorts: board.sorts, sort: shown.sort) { sort in
                    var next = shown
                    next.sort = sort
                    onChange(next)
                }
            }
        }
    }
}

// MARK: - Search

/// « Rechercher une issue »: Linear is asked after a pause in the typing; ⌘F from anywhere on
/// the page, Échap clears, then leaves.
struct LinearSearchField: View {
    let search: String
    let onChange: (String) -> Void

    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @State private var text: String
    @FocusState private var isFocused: Bool

    init(search: String, onChange: @escaping (String) -> Void) {
        self.search = search
        self.onChange = onChange
        _text = State(initialValue: search)
    }

    private var prompt: String { tr("Rechercher une issue") }

    var body: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12))
                .foregroundStyle(isFocused ? Palette.ink2 : Palette.ink3)
                .accessibilityHidden(true)
            if drawsFieldsAsText {
                Text(text.isEmpty ? prompt : text)
                    .font(.system(size: 13))
                    .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(prompt, text: $text, prompt: Text(prompt).foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                    .focused($isFocused)
                    .onSubmit { onChange(text) }
                    .onExitCommand { if text.isEmpty { isFocused = false } else { text = "" } }
            }
            if !text.isEmpty {
                Button { text = "" } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
                .buttonStyle(.plain)
                .help(tr("Effacer"))
                .accessibilityLabel(tr("Effacer la recherche"))
            } else if !isFocused {
                KeyCaps(keys: ["⌘", "F"])
            }
        }
        .padding(.leading, 9)
        .padding(.trailing, 6)
        .settlesSmallText()
        .frame(width: 240, height: 28)
        .background {
            let shape = RoundedRectangle(cornerRadius: 8, style: .continuous)
            shape.fill(isFocused ? Palette.card : Palette.controlFill)
                .overlay { if isFocused { shape.strokeBorder(Palette.focusRing, lineWidth: 1) } }
        }
        .contentShape(Rectangle())
        .onTapGesture { isFocused = true }
        .onOutsideClick { isFocused = false }
        .background { shortcut }
        .help(tr("Titre, description ou identifiant de l’issue (⌘F)"))
        .task(id: text) {
            guard text != search else { return }
            // Cleared: everything at once.
            if !text.isEmpty { try? await Task.sleep(for: .milliseconds(300)) }
            guard !Task.isCancelled else { return }
            onChange(text)
        }
    }

    private var shortcut: some View {
        Button(tr("Rechercher une issue")) { isFocused = true }
            .keyboardShortcut("f", modifiers: .command)
            .opacity(0)
            .frame(width: 0, height: 0)
            .accessibilityHidden(true)
    }
}

// MARK: - Buttons

/// A button of the bar that opens a bubble: at rest on `fill`; once something is chosen, on a
/// wash of the accent with ✕ to clear it.
private struct LinearBarPill<Content: View>: View {
    let isActive: Bool
    let isOpen: Bool
    let action: () -> Void
    /// ✕ on an active filter.
    var onClear: (() -> Void)? = nil
    @ViewBuilder let label: Content

    @State private var isHovered = false

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 8, style: .continuous)
        HStack(spacing: 0) {
            Button(action: action) {
                HStack(spacing: 6) {
                    label
                    if onClear == nil || !isActive {
                        Image(systemName: "chevron.down")
                            .font(.system(size: 8, weight: .semibold))
                            .foregroundStyle(Palette.ink3)
                    }
                }
                .font(.system(size: 12, weight: isActive ? .medium : .regular))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .padding(.leading, 10)
                .padding(.trailing, isActive && onClear != nil ? 4 : 10)
                .settlesSmallText()
                .frame(height: 28)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if isActive, let onClear {
                Button(action: onClear) {
                    Image(systemName: "xmark")
                        .font(.system(size: 9, weight: .bold))
                        .foregroundStyle(Palette.ink2)
                        .frame(width: 22, height: 28)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .help(tr("Retirer ce filtre"))
                .accessibilityLabel(tr("Retirer ce filtre"))
            }
        }
        .background(shape.fill(isActive ? Palette.runSoft : isHovered || isOpen ? Palette.controlFillHover : Palette.controlFill))
        .overlay { if isActive { shape.strokeBorder(Palette.run.opacity(0.45), lineWidth: 1) } }
        .onHover { isHovered = $0 }
        .fixedSize()
    }
}

/// A filter: its name, then what it keeps once something is chosen, with its colors; its options
/// in a bubble that stays open, to tick several.
private struct LinearFacetButton: View {
    let facet: LinearFacet
    let onToggle: (String) -> Void
    let onClear: () -> Void

    @State private var isPresented = false

    private var chosen: [LinearFacetOption] { facet.options.filter(\.selected) }

    var body: some View {
        LinearBarPill(isActive: facet.active, isOpen: isPresented, action: { isPresented.toggle() }, onClear: onClear) {
            if facet.active {
                HStack(spacing: -3) {
                    ForEach(chosen.prefix(3), id: \.id) { LinearOptionMark(option: $0, kind: facet.kind, size: 14) }
                }
                Text(facet.label)
            } else {
                Image(systemName: facet.kind.symbol)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink2)
                Text(facet.title)
            }
        }
        .help(tr("Filtrer : \(facet.title)"))
        .accessibilityElement(children: .contain)
        .accessibilityLabel(facet.title)
        .accessibilityValue(facet.label)
        .keepsFocusOut(whenClosed: isPresented)
        .dropdown(isPresented: $isPresented) {
            LinearFacetList(facet: facet, onToggle: onToggle, onClear: onClear)
        }
    }
}

extension LinearFacetKind {
    fileprivate var symbol: String {
        switch self {
        case .organization: "building.2"
        case .team: "person.2"
        case .project: "square.stack"
        case .label: "tag"
        case .assignee: "person"
        }
    }
}

/// What stands before an option: a person's initials, a label's, a team's or a project's color,
/// else the filter's symbol.
private struct LinearOptionMark: View {
    let option: LinearFacetOption
    let kind: LinearFacetKind
    var size: CGFloat = 18

    var body: some View {
        if let initials = option.initials {
            InitialsBadge(initials: initials, size: size)
        } else if let color = option.color {
            TintDot(color: Color(tint: color), size: size * 0.6)
                .frame(width: size, height: size)
        } else {
            Image(systemName: kind.symbol)
                .font(.system(size: size * 0.58))
                .foregroundStyle(Palette.ink3)
                .frame(width: size, height: size)
        }
    }
}

// MARK: - Bubbles

/// A bubble of the bar: its title and the way back to everything, a field when there is much to
/// choose from, then the choices.
private struct LinearBubble<Rows: View>: View {
    let title: String
    let clearTitle: String
    let isClearable: Bool
    let onClear: () -> Void
    /// Nil: too few choices for a field.
    var query: Binding<String>? = nil
    var onSubmit: () -> Void = {}
    @ViewBuilder let rows: Rows

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips
    @FocusState private var isFocused: Bool

    private static var maxHeight: CGFloat { 340 }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Theme.Space.s2) {
                Text(title)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(Palette.ink2)
                Spacer(minLength: 0)
                Button(clearTitle, action: onClear)
                    .buttonStyle(.window(.quiet, size: .sm))
                    .fixedSize()
                    .opacity(isClearable ? 1 : 0)
                    .allowsHitTesting(isClearable)
                    .accessibilityHidden(!isClearable)
            }
            .padding(.leading, 14)
            .padding(.trailing, 8)
            .padding(.top, 8)
            .padding(.bottom, 4)
            if let query {
                field(query)
                    .padding(.horizontal, 8)
                    .padding(.bottom, 6)
            }
            if drawsScrollsAsClips {
                list
            } else {
                ScrollView { list }
                    .scrollBounceBehavior(.basedOnSize)
                    .frame(maxHeight: Self.maxHeight)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(width: 280, alignment: .leading)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }

    private var list: some View {
        VStack(alignment: .leading, spacing: 0) { rows }
            .padding(.horizontal, 6)
            .padding(.bottom, 6)
    }

    @ViewBuilder
    private func field(_ query: Binding<String>) -> some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
            if drawsScrollsAsClips {
                Text(tr("Rechercher"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                Spacer(minLength: 0)
            } else {
                TextField(tr("Rechercher"), text: query)
                    .textFieldStyle(.plain)
                    .font(.system(size: 12))
                    .focused($isFocused)
                    .onSubmit(onSubmit)
            }
        }
        .padding(.horizontal, 8)
        .settlesSmallText()
        .frame(height: 26)
        .background(RoundedRectangle(cornerRadius: 7, style: .continuous).fill(Palette.controlFill))
        .onAppear { isFocused = true }
    }
}

/// The options of a filter with their colors, ticked or not; under their Linear workspace when
/// several are read. « Tout afficher » unticks them all; ↩ in the field ticks the first one left.
struct LinearFacetList: View {
    let facet: LinearFacet
    let onToggle: (String) -> Void
    let onClear: () -> Void

    @State private var query = ""

    /// More than this, and a field finds one.
    private static let searchesFrom = 8

    private var options: [LinearFacetOption] {
        let words = query.trimmingCharacters(in: .whitespaces)
        guard !words.isEmpty else { return facet.options }
        return facet.options.filter {
            $0.title.localizedStandardContains(words) || $0.detail?.localizedStandardContains(words) == true
        }
    }

    /// The options, under each section's title; the core sorted them by section.
    private var sections: [(title: String?, options: [LinearFacetOption])] {
        var sections: [(title: String?, options: [LinearFacetOption])] = []
        for option in options {
            if sections.last.map({ $0.title == option.section }) == true {
                sections[sections.count - 1].options.append(option)
            } else {
                sections.append((option.section, [option]))
            }
        }
        return sections
    }

    var body: some View {
        LinearBubble(
            title: facet.title, clearTitle: tr("Tout afficher"), isClearable: facet.active, onClear: onClear,
            query: facet.options.count >= Self.searchesFrom ? $query : nil,
            onSubmit: { if let first = options.first { onToggle(first.id) } }
        ) {
            if options.isEmpty {
                Text(tr("Aucun résultat"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .padding(.horizontal, 10)
                    .settlesSmallText()
                    .frame(height: 30)
            }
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
    }

    private func row(_ option: LinearFacetOption) -> some View {
        HStack(spacing: Theme.Space.s2) {
            CheckboxMark(isOn: option.selected)
            LinearOptionMark(option: option, kind: facet.kind)
            Text(option.title)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.tail)
            Spacer(minLength: Theme.Space.s2)
            if let detail = option.detail {
                Text(detail)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityValue(option.selected ? tr("Coché") : tr("Non coché"))
    }
}

/// « Colonnes »: the states shown, each with its mark; those hidden are not read.
private struct LinearColumnsButton: View {
    let options: [LinearColumnOption]
    let onToggle: (String) -> Void
    let onShowAll: () -> Void

    @State private var isPresented = false

    private var shownCount: Int { options.filter(\.shown).count }

    var body: some View {
        let isActive = shownCount < options.count
        LinearBarPill(isActive: isActive, isOpen: isPresented, action: { isPresented.toggle() }) {
            Image(systemName: "rectangle.split.3x1")
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink2)
            Text(isActive ? tr("Colonnes \(shownCount)/\(options.count)") : tr("Colonnes"))
                .monospacedDigit()
        }
        .help(tr("Choisir les colonnes affichées"))
        .accessibilityLabel(tr("Colonnes affichées"))
        .accessibilityValue("\(shownCount)/\(options.count)")
        .keepsFocusOut(whenClosed: isPresented)
        .dropdown(isPresented: $isPresented) {
            LinearColumnsList(options: options, onToggle: onToggle, onShowAll: onShowAll)
        }
    }
}

struct LinearColumnsList: View {
    let options: [LinearColumnOption]
    let onToggle: (String) -> Void
    let onShowAll: () -> Void

    var body: some View {
        LinearBubble(
            title: tr("Colonnes affichées"), clearTitle: tr("Tout afficher"),
            isClearable: options.contains { !$0.shown }, onClear: onShowAll
        ) {
            ForEach(options, id: \.key) { option in
                PopupRow(isSelected: false, isEnabled: true, action: { onToggle(option.key) }) {
                    HStack(spacing: Theme.Space.s2) {
                        CheckboxMark(isOn: option.shown)
                        LinearStateIcon(kind: option.kind, color: option.color)
                        Text(option.title)
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityValue(option.shown ? tr("Coché") : tr("Non coché"))
                }
            }
        }
    }
}

/// The order of the issues, each with its symbol.
private struct LinearSortMenu: View {
    let sorts: [LinearSortOption]
    let sort: LinearSort
    let onChange: (LinearSort) -> Void

    @State private var isPresented = false

    private var title: String { sorts.first { $0.sort == sort }?.title ?? "" }

    var body: some View {
        LinearBarPill(isActive: false, isOpen: isPresented, action: { isPresented.toggle() }) {
            Image(systemName: sort.symbol)
                .font(.system(size: 11))
                .foregroundStyle(Palette.run)
            Text(title)
        }
        .help(tr("Trier les issues"))
        .accessibilityLabel(tr("Trier par"))
        .accessibilityValue(title)
        .keepsFocusOut(whenClosed: isPresented)
        .dropdown(isPresented: $isPresented) {
            LinearBubble(title: tr("Trier par"), clearTitle: "", isClearable: false, onClear: {}) {
                ForEach(sorts, id: \.sort) { option in
                    PopupRow(isSelected: false, isEnabled: true, action: {
                        onChange(option.sort)
                        isPresented = false
                    }) {
                        HStack(spacing: Theme.Space.s2) {
                            Image(systemName: option.sort.symbol)
                                .font(.system(size: 12))
                                .foregroundStyle(option.sort == sort ? Palette.run : Palette.ink2)
                                .frame(width: 18)
                            Text(option.title)
                                .font(.system(size: 13))
                                .foregroundStyle(Palette.ink)
                            Spacer(minLength: 0)
                            if option.sort == sort {
                                Image(systemName: "checkmark")
                                    .font(.system(size: 11, weight: .semibold))
                                    .foregroundStyle(Palette.run)
                            }
                        }
                    }
                }
            }
        }
    }
}

extension LinearSort {
    fileprivate var symbol: String {
        switch self {
        case .updated: "clock.arrow.circlepath"
        case .priority: "chart.bar.fill"
        case .dueDate: "calendar"
        case .team: "person.2"
        }
    }
}
