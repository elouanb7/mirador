import MiradorCore
import SwiftUI

// The pieces of the « tour de contrôle » direction (docs/decisions.md): strips with a state tab
// and a callsign at the left, boxes of figures ruled like a flight strip, tables of rows.

/// A workspace's callsign, « COO·TOURNÉES »: SF Mono, tracked a little.
struct CallsignText: View {
    let text: String
    var size: CGFloat = 12

    init(_ text: String, size: CGFloat = 12) {
        self.text = text
        self.size = size
    }

    var body: some View {
        Text(text)
            .font(.system(size: size, weight: .medium, design: .monospaced))
            .tracking(size * 0.02)
            .lineLimit(1)
            .minimumScaleFactor(0.8)
    }
}

/// A callsign in a small chip (`signal-soft` when its workspace waits, `sunken` otherwise).
struct CallsignChip: View {
    let text: String
    var isWaiting = false

    var body: some View {
        CallsignText(text, size: 11)
            .foregroundStyle(isWaiting ? Palette.signalText : Palette.ink2)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background {
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .fill(isWaiting ? AnyShapeStyle(Palette.signalSoft) : AnyShapeStyle(Palette.sunken))
            }
            .fixedSize()
    }
}

/// The left tab of a strip: the callsign at the top, what the strip is at the bottom. In the
/// signal color when something waits for the user, sunken otherwise.
struct StripTab: View {
    enum Tone {
        case signal
        case quiet
    }

    let callsign: String
    var word: String?
    var tone: Tone = .quiet

    /// Room for the longest callsign (« ATE·PORTAIL-CLIENT », 18 signs) at 12 pt.
    static let width: CGFloat = 160

    @Environment(\.chatIsNarrow) private var isNarrow

    var body: some View {
        Group {
            if isNarrow { band } else { column }
        }
        .foregroundStyle(tone == .signal ? Palette.onSignal : Palette.ink3)
        .background {
            switch tone {
            case .signal: Palette.signal
            case .quiet: SunkenFill()
            }
        }
    }

    private var column: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            CallsignText(callsign)
            Spacer(minLength: 0)
            wordText
        }
        .padding(Theme.Space.s3)
        .frame(width: Self.width, alignment: .topLeading)
        .frame(maxHeight: .infinity, alignment: .topLeading)
    }

    /// Over the content, where a column would leave it no room.
    private var band: some View {
        HStack(spacing: Theme.Space.s3) {
            CallsignText(callsign)
            Spacer(minLength: 0)
            wordText
        }
        .padding(.horizontal, Theme.Space.s4)
        .padding(.vertical, 6)
    }

    @ViewBuilder
    private var wordText: some View {
        if let word {
            Text(word)
                .font(.system(size: 12, weight: .medium))
                .lineLimit(1)
        }
    }
}

/// A strip: its tab, its content, and its boxes of figures at the right when there is room.
struct Strip<Content: View, Meta: View>: View {
    let tab: StripTab
    var contentPadding = EdgeInsets(top: Theme.Space.s4, leading: 20, bottom: Theme.Space.s4, trailing: 20)
    @ViewBuilder var content: Content
    @ViewBuilder var meta: Meta

    /// Below this width the figures go: the content keeps its room.
    private static var metaMinimumWidth: CGFloat { 760 }
    private static var narrowPadding: EdgeInsets {
        EdgeInsets(top: Theme.Space.s3, leading: Theme.Space.s4, bottom: Theme.Space.s3, trailing: Theme.Space.s4)
    }
    @State private var width: CGFloat = .infinity
    @Environment(\.chatIsNarrow) private var isNarrow

    var body: some View {
        let layout = isNarrow
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(alignment: .top, spacing: 0))
        layout {
            tab
            content
                .padding(isNarrow ? Self.narrowPadding : contentPadding)
                .frame(maxWidth: .infinity, alignment: .topLeading)
            if width >= Self.metaMinimumWidth {
                meta
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .controlPanel()
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }
}

extension Strip where Meta == EmptyView {
    init(tab: StripTab, contentPadding: EdgeInsets? = nil, @ViewBuilder content: () -> Content) {
        self.init(tab: tab, content: content, meta: { EmptyView() })
        if let contentPadding { self.contentPadding = contentPadding }
    }
}

/// Figures in ruled boxes, two by row (`dl` of the mockup): « Modèle · Opus 5.5 ».
struct MetaBoxes: View {
    struct Item: Hashable {
        let label: String
        let value: String
    }

    let items: [Item]
    var width: CGFloat = 220

    var body: some View {
        let rows = stride(from: 0, to: items.count, by: 2).map { Array(items[$0..<min($0 + 2, items.count)]) }
        VStack(spacing: 0) {
            ForEach(rows.indices, id: \.self) { index in
                if index > 0 { rule(horizontal: true) }
                HStack(spacing: 0) {
                    cell(rows[index][0])
                    rule(horizontal: false)
                    if rows[index].count > 1 {
                        cell(rows[index][1])
                    } else {
                        Color.clear.frame(maxWidth: .infinity)
                    }
                }
                .frame(maxHeight: .infinity)
            }
        }
        .frame(width: width)
        .frame(maxHeight: .infinity)
        .overlay(alignment: .leading) { rule(horizontal: false) }
    }

    private func cell(_ item: Item) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.s1) {
            Text(item.label)
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
            Text(item.value)
                .font(.system(size: 12, design: .monospaced))
                .monospacedDigit()
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .minimumScaleFactor(0.85)
        }
        .padding(Theme.Space.s3)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .combine)
    }

    private func rule(horizontal: Bool) -> some View {
        Rectangle()
            .fill(Palette.line)
            .frame(width: horizontal ? nil : 1, height: horizontal ? 1 : nil)
    }

    /// A session's figures: model, context, tokens, API cost (what the core read).
    static func items(for tokens: SessionTokensView?) -> [Item] {
        guard let tokens else { return [] }
        var items: [Item] = []
        if let model = tokens.model { items.append(Item(label: tr("Modèle"), value: model)) }
        if let context = tokens.contextShort { items.append(Item(label: tr("Contexte"), value: context)) }
        items.append(Item(label: tr("Tokens"), value: tokens.totalShort))
        items.append(Item(label: tr("Coût API"), value: tokens.costShort))
        return items
    }
}

/// The title of a section: 15 medium, its count in mono, a quiet line at the right.
struct ControlSectionHeader<Trailing: View>: View {
    let title: String
    var hint: String?
    var count: Int?
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Text(title)
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(Palette.ink)
                .accessibilityAddTraits(.isHeader)
            if let hint {
                Hint(hint)
                    .padding(.leading, -2)
            }
            if let count {
                Text("\(count)")
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
            }
            Spacer(minLength: Theme.Space.s2)
            trailing
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
        }
    }
}

extension ControlSectionHeader where Trailing == EmptyView {
    init(title: String, hint: String? = nil, count: Int? = nil) {
        self.init(title: title, hint: hint, count: count, trailing: { EmptyView() })
    }
}

/// A section of the control pages: its header, 12 pt, its content.
struct ControlSection<Trailing: View, Content: View>: View {
    let title: String
    /// What is worth knowing about the section, under a « ? ».
    var hint: String?
    var count: Int?
    @ViewBuilder var trailing: Trailing
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            ControlSectionHeader(title: title, hint: hint, count: count) { trailing }
            content
        }
    }
}

extension ControlSection where Trailing == EmptyView {
    init(title: String, hint: String? = nil, count: Int? = nil, @ViewBuilder content: () -> Content) {
        self.init(title: title, hint: hint, count: count, trailing: { EmptyView() }, content: content)
    }
}

/// A shortcut in one keycap, as macOS writes it in its menus: « ⌘K », « ⌃⌥ Espace ». One cap
/// per key read as « one key, then the other »; the keys of a shortcut are pressed together.
struct KeyCaps: View {
    let keys: [String]

    var body: some View {
        Text(Self.label(of: keys))
            .font(.system(size: 11, design: .monospaced))
            .foregroundStyle(Palette.ink2)
            .frame(minWidth: 18, minHeight: 18)
            .padding(.horizontal, 4)
            .background {
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .strokeBorder(Palette.line, lineWidth: 1)
            }
            .overlay(alignment: .bottom) {
                // The thicker bottom edge of a key.
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .fill(Palette.line)
                    .frame(height: 1)
                    .padding(.horizontal, 2)
            }
            .fixedSize()
            .accessibilityHidden(true)
    }

    /// Modifier symbols glued to the key (« ⌘K »); a thin space before a key written as a word
    /// (« ⌃⌥ Espace »).
    static func label(of keys: [String]) -> String {
        keys.enumerated().reduce(into: "") { label, item in
            let (index, key) = item
            if index > 0, key.count > 1 { label += "\u{2009}" }
            label += key
        }
    }
}

/// A table on a panel: rows 1 pt apart by a `line` rule, the callsign column sunken. A right
/// click on a row opens its menu, when the table has one.
struct ControlTable<Row: Identifiable, Cells: View, RowMenu: View>: View {
    let rows: [Row]
    var rowHeight: CGFloat = 44
    var onSelect: ((Row) -> Void)?
    /// What goes with a row, under it, before the rule of the next one.
    var note: ((Row) -> AnyView)?
    @ViewBuilder var cells: (Row) -> Cells
    @ViewBuilder var menu: (Row) -> RowMenu

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                if index > 0 {
                    Rectangle().fill(Palette.line).frame(height: 1)
                }
                if RowMenu.self == EmptyView.self {
                    tableRow(row)
                } else {
                    tableRow(row).contextMenu { menu(row) }
                }
                note?(row)
            }
        }
        .controlPanel()
    }

    private func tableRow(_ row: Row) -> some View {
        ControlTableRow(height: rowHeight, action: onSelect.map { select in { select(row) } }) {
            cells(row)
        }
    }
}

extension ControlTable where RowMenu == EmptyView {
    /// A table without a menu on its rows.
    init(rows: [Row], rowHeight: CGFloat = 44, onSelect: ((Row) -> Void)? = nil, @ViewBuilder cells: @escaping (Row) -> Cells) {
        self.init(rows: rows, rowHeight: rowHeight, onSelect: onSelect, cells: cells, menu: { _ in EmptyView() })
    }
}

/// One row: hover fill, the whole row a button when it opens something.
private struct ControlTableRow<Content: View>: View {
    let height: CGFloat
    let action: (() -> Void)?
    @ViewBuilder var content: Content

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 0) {
            content
        }
        .frame(maxWidth: .infinity, minHeight: height, alignment: .leading)
        .background(isHovered ? Palette.hover : .clear)
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .onTapGesture { action?() }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(action == nil ? [] : .isButton)
    }
}

/// The callsign column of a table row, as tall as the row.
struct CallsignCell: View {
    let text: String
    var isWaiting = false
    var width: CGFloat = StripTab.width

    var body: some View {
        CallsignText(text)
            .foregroundStyle(isWaiting ? Palette.signalText : Palette.ink2)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: width, alignment: .leading)
            .frame(maxHeight: .infinity)
            .background {
                if isWaiting { Palette.signalSoft } else { SunkenFill() }
            }
    }
}

extension WorkspaceView: Identifiable {}

extension SessionView: Identifiable {
    public var id: String { sessionId }
}
