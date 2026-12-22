import SwiftUI

/// One of the values a `ChoiceMenu` lists.
struct ChoiceOption: Identifiable, Equatable {
    let id: String
    let title: String
    /// What tells it from the others, at the end of its row: a team's key.
    var detail: String?
    /// The title it goes under; the options of one section follow each other.
    var section: String?
}

/// A select drawn by Mirador: a click on its label opens a list of the values, each with its
/// mark (a color, initials, a priority's bars), ✓ on the current one. A native menu shows none of
/// that, and runs the whole height of the screen with a long list. The native ones stay for the
/// right click and « ⋯ », which list actions.
struct ChoiceMenu<Label: View, Mark: View>: View {
    /// What is chosen: « Priorité ». Read by VoiceOver.
    let title: String
    let options: [ChoiceOption]
    let selection: String?
    var help: String?
    var width: CGFloat = 230
    let onChoose: (String) -> Void
    @ViewBuilder let mark: (ChoiceOption) -> Mark
    /// Drawn whole by the caller; true while the list is open.
    @ViewBuilder let label: (_ isOpen: Bool) -> Label

    @State private var isOpen = false

    var body: some View {
        Button { isOpen.toggle() } label: { label(isOpen) }
            .buttonStyle(.plain)
            .help(help ?? title)
            .accessibilityLabel(title)
            .accessibilityValue(options.first { $0.id == selection }?.title ?? "")
            .keepsFocusOut(whenClosed: isOpen)
            .dropdown(isPresented: $isOpen) {
                ChoiceList(title: title, options: options, selection: selection, width: width) { id in
                    isOpen = false
                    if id != selection { onChoose(id) }
                } mark: {
                    mark($0)
                }
            }
    }
}

/// The values; a field narrows a long list. ↑↓ move, ↩ chooses, Échap closes.
struct ChoiceList<Mark: View>: View {
    let title: String
    let options: [ChoiceOption]
    let selection: String?
    var width: CGFloat = 230
    let onChoose: (String) -> Void
    @ViewBuilder let mark: (ChoiceOption) -> Mark

    @State private var query = ""
    /// The row under the mouse or the arrows, which ↩ chooses; none as the list opens, where ✓
    /// tells the current value.
    @State private var highlight: String?
    /// The row the arrows went to: the list scrolls to it, not to the one under the mouse.
    @State private var reached: String?
    @FocusState private var isFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    /// From this many, a field finds one.
    private static var searchesFrom: Int { 8 }
    private static var maxListHeight: CGFloat { 320 }
    /// From this many, only the rows in sight are made.
    private static var lazyFrom: Int { 80 }

    private var searches: Bool { options.count >= Self.searchesFrom }

    private var found: [ChoiceOption] {
        // « openai mini »: each word, wherever the row says it.
        let words = query.split(whereSeparator: \.isWhitespace)
        guard !words.isEmpty else { return options }
        return options.filter { option in
            words.allSatisfy { word in
                [option.title, option.detail, option.section].contains { $0?.localizedStandardContains(word) == true }
            }
        }
    }

    var body: some View {
        let rows = found
        VStack(alignment: .leading, spacing: 0) {
            if searches {
                field(rows)
                Rectangle().fill(Palette.line).frame(height: 1)
            }
            if rows.isEmpty {
                Text(tr("Aucun résultat"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .padding(.horizontal, 16)
                    .frame(height: 42)
            } else if drawsScrollsAsClips {
                list(rows)
            } else {
                ScrollViewReader { proxy in
                    ScrollView { list(rows) }
                        .scrollBounceBehavior(.basedOnSize)
                        .frame(maxHeight: Self.maxListHeight)
                        .fixedSize(horizontal: false, vertical: true)
                        .onChange(of: reached) { _, id in if let id { proxy.scrollTo(id) } }
                        .onAppear { if let selection { proxy.scrollTo(selection, anchor: .center) } }
                }
            }
        }
        .frame(width: width, alignment: .leading)
        // Without a field, the list itself takes the arrows.
        .modifier(ChoiceKeys(isOn: !searches, isFocused: $isFocused) { step in move(by: step, in: rows) } choose: { choose(rows) })
        .onAppear { isFocused = true }
        .onChange(of: query) { highlight = query.isEmpty ? nil : found.first?.id }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }

    // MARK: Keys

    private func move(by step: Int, in rows: [ChoiceOption]) {
        guard !rows.isEmpty else { return }
        let place = rows.firstIndex { $0.id == highlight ?? selection } ?? (step > 0 ? -1 : rows.count)
        highlight = rows[min(max(0, place + step), rows.count - 1)].id
        reached = highlight
    }

    private func choose(_ rows: [ChoiceOption]) {
        if let option = rows.first(where: { $0.id == highlight ?? selection }) ?? rows.first { onChoose(option.id) }
    }

    private func field(_ rows: [ChoiceOption]) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            if drawsFieldsAsText {
                Text(tr("Rechercher"))
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink3)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(tr("Rechercher"), text: $query)
                    .textFieldStyle(.plain)
                    .font(.system(size: 13))
                    .focused($isFocused)
                    .onSubmit { choose(rows) }
                    .onKeyPress(.downArrow) {
                        move(by: 1, in: rows)
                        return .handled
                    }
                    .onKeyPress(.upArrow) {
                        move(by: -1, in: rows)
                        return .handled
                    }
            }
        }
        .padding(.horizontal, 16)
        .frame(height: 38)
    }

    // MARK: Rows

    /// The options under each section's title; without one, no title and no empty line.
    private func list(_ rows: [ChoiceOption]) -> some View {
        Group {
            if options.count >= Self.lazyFrom, !drawsScrollsAsClips {
                LazyVStack(alignment: .leading, spacing: 0) { content(rows) }
            } else {
                VStack(alignment: .leading, spacing: 0) { content(rows) }
            }
        }
        .padding(DropdownStyle.inset)
    }

    private func content(_ rows: [ChoiceOption]) -> some View {
        ForEach(Array(rows.enumerated()), id: \.element.id) { index, option in
            VStack(alignment: .leading, spacing: 0) {
                if let section = option.section, !section.isEmpty, index == 0 || rows[index - 1].section != section {
                    Text(section)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Palette.ink3)
                        .padding(.horizontal, 10)
                        .padding(.top, index == 0 ? 4 : 10)
                        .padding(.bottom, 2)
                        .accessibilityAddTraits(.isHeader)
                }
                PopupRow(isSelected: option.id == highlight, isEnabled: true, action: { onChoose(option.id) }) {
                    row(option)
                }
                .onHover { isOver in
                    if isOver { highlight = option.id } else if highlight == option.id { highlight = nil }
                }
            }
            .id(option.id)
        }
    }

    private func row(_ option: ChoiceOption) -> some View {
        HStack(spacing: Theme.Space.s2) {
            mark(option)
                .frame(width: 18, height: 18)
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
            if option.id == selection {
                Image(systemName: "checkmark")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Palette.ink)
                    .accessibilityLabel(tr("choisi"))
            }
        }
        .accessibilityElement(children: .combine)
    }
}

/// ↑↓ and ↩ on a list without a field.
private struct ChoiceKeys: ViewModifier {
    let isOn: Bool
    let isFocused: FocusState<Bool>.Binding
    let move: (Int) -> Void
    let choose: () -> Void

    func body(content: Content) -> some View {
        if isOn {
            content
                .focusable()
                .focusEffectDisabled()
                .focused(isFocused)
                .onKeyPress(.downArrow) {
                    move(1)
                    return .handled
                }
                .onKeyPress(.upArrow) {
                    move(-1)
                    return .handled
                }
                .onKeyPress(.return) {
                    choose()
                    return .handled
                }
        } else {
            content
        }
    }
}

/// The label of a `ChoiceMenu` in a row of them: what is chosen, on `fill`, and a chevron.
struct ChoicePill<Content: View>: View {
    let isOpen: Bool
    @ViewBuilder let content: Content

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 6) {
            content
            Image(systemName: "chevron.down")
                .font(.system(size: 8, weight: .semibold))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
        }
        .font(.system(size: 12))
        .foregroundStyle(Palette.ink)
        .lineLimit(1)
        .padding(.horizontal, 10)
        .settlesSmallText()
        .frame(height: 28)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(isHovered || isOpen ? Palette.controlFillHover : Palette.controlFill)
        )
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
    }
}
