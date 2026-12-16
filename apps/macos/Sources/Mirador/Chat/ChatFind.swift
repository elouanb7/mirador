import AppKit
import MiradorCore
import SwiftUI

/// « Rechercher dans la conversation » (⌘F): what is searched and where it stands. The core
/// looks through the whole transcript; the thread reads the pages up to a match as it is shown.
struct ChatFind: Equatable {
    var query = ""
    /// The messages holding the words, oldest first.
    var hits: [ConversationHit] = []
    /// The match shown.
    var current: String?
    /// The words `hits` are of (a search under way keeps the last ones).
    var searched = ""
    /// Bumped by ⌘F with the bar already open: its field takes the keyboard again.
    var focusRequest = 0

    var trimmed: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// The place of the match shown, from 1.
    var position: Int? {
        current.flatMap { id in hits.firstIndex { $0.messageId == id } }.map { $0 + 1 }
    }

    /// The match `delta` further down (negative: up), around the ends.
    func hit(_ delta: Int) -> ConversationHit? {
        guard !hits.isEmpty else { return nil }
        guard let position else { return hits.last }
        let count = hits.count
        return hits[((position - 1 + delta) % count + count) % count]
    }

    /// The results of a search: the match shown stays when it is still one, else the latest.
    mutating func receive(_ found: [ConversationHit], for words: String) {
        hits = found
        searched = words
        if position == nil { current = found.last?.messageId }
    }

    /// `source` with the words searched on the accent's tint, whatever their case and accents.
    static func marked(_ source: AttributedString, words: String) -> AttributedString {
        guard !words.isEmpty else { return source }
        var result = source
        var from = result.startIndex
        while from < result.endIndex,
              let found = result[from...].range(of: words, options: [.caseInsensitive, .diacriticInsensitive])
        {
            // The text keeps its colour: in the accent, it would read as a link.
            result[found].backgroundColor = Palette.run.opacity(0.28)
            from = found.upperBound
        }
        return result
    }
}

extension ChatFind {
    /// How far down a block its first match stands, from 0 to 1; nil without one. By lines in
    /// code, by characters in a text that wraps, by rows in a table.
    static func share(of words: String, in block: ChatMarkdown.Rendered) -> CGFloat? {
        guard !words.isEmpty else { return nil }
        func start(in text: String) -> String.Index? {
            text.range(of: words, options: [.caseInsensitive, .diacriticInsensitive])?.lowerBound
        }
        switch block {
        case .paragraph(let source), .heading(let source):
            let text = String(source.characters)
            return start(in: text).map { CGFloat(text.distance(from: text.startIndex, to: $0)) / CGFloat(max(1, text.count)) }
        case .code(let code):
            return start(in: code).map { found in
                let above = code[..<found].count(where: \.isNewline)
                return (CGFloat(above) + 0.5) / CGFloat(code.count(where: \.isNewline) + 1)
            }
        case .table(let header, let rows):
            let all = [header] + rows
            return all.firstIndex { row in row.contains { start(in: String($0.characters)) != nil } }
                .map { (CGFloat($0) + 0.5) / CGFloat(all.count) }
        }
    }
}

/// Where the words searched stand in the messages drawn, from the top of the view: a message
/// taller than the view is scrolled to them.
@MainActor
final class ChatFindMarks {
    private var places: [String: [Int: CGFloat]] = [:]

    fileprivate func set(_ y: CGFloat?, message: String, block: Int) {
        places[message, default: [:]][block] = y
    }

    /// The first match of a message.
    func first(in message: String) -> CGFloat? {
        places[message]?.min { $0.key < $1.key }?.value
    }
}

/// Behind a block that holds the words: tells where they stand as the thread scrolls.
struct ChatFindMark: View {
    let messageId: String
    let block: Int
    let share: CGFloat

    @Environment(\.chatFindMarks) private var marks

    var body: some View {
        Color.clear
            .onGeometryChange(for: CGFloat.self) { [share] proxy in
                proxy.frame(in: .scrollView).minY + proxy.size.height * share
            } action: { y in
                marks?.set(y, message: messageId, block: block)
            }
            .onDisappear { marks?.set(nil, message: messageId, block: block) }
    }
}

struct ChatFindActions {
    var open: () -> Void = {}
    var close: () -> Void = {}
    var setQuery: (String) -> Void = { _ in }
    /// -1: the match above (older), 1: the one below.
    var step: (Int) -> Void = { _ in }
}

/// The search bar, over the top right of the thread: the field, « 3 sur 12 », the arrows, ✕.
/// ↩ goes up, to the older match (the search starts at the latest); ⇧↩ goes down.
struct ChatFindBar: View {
    let find: ChatFind
    let actions: ChatFindActions

    @Environment(\.chatStaticRendering) private var isStatic
    @FocusState private var isFocused: Bool

    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            field
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .frame(width: 180)
                .padding(.leading, 4)
            Text(count)
                .font(.system(size: 11))
                .monospacedDigit()
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .frame(minWidth: 72, alignment: .trailing)
                .padding(.trailing, 4)
            ChatIconButton(label: tr("Résultat précédent, plus ancien (↩)"), systemImage: "chevron.up", size: 24) {
                actions.step(-1)
            }
            .disabled(find.hits.isEmpty)
            ChatIconButton(label: tr("Résultat suivant, plus récent (⇧↩)"), systemImage: "chevron.down", size: 24) {
                actions.step(1)
            }
            .disabled(find.hits.isEmpty)
            ChatIconButton(label: tr("Fermer la recherche (Échap)"), systemImage: "xmark", size: 24, action: actions.close)
        }
        .padding(.leading, 12)
        .padding(.trailing, 6)
        .frame(height: 36)
        .background {
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(Palette.overlay)
                .shadow(color: .black.opacity(0.16), radius: 10, y: 3)
        }
        .overlay {
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(Palette.line, lineWidth: 1)
        }
        .onOutsideClick { isFocused = false }
        .onAppear { isFocused = true }
        .onChange(of: find.focusRequest) { isFocused = true }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Rechercher dans la conversation"))
    }

    @ViewBuilder
    private var field: some View {
        if isStatic {
            Text(find.query.isEmpty ? tr("Rechercher dans la conversation") : find.query)
                .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            TextField(
                tr("Rechercher dans la conversation"),
                text: Binding(get: { find.query }, set: { actions.setQuery($0) })
            )
            .textFieldStyle(.plain)
            .focused($isFocused)
            .onKeyPress(.return, phases: .down) { press in
                actions.step(press.modifiers.contains(.shift) ? 1 : -1)
                return .handled
            }
        }
    }

    private var count: String {
        guard !find.trimmed.isEmpty, find.searched == find.trimmed else { return "" }
        guard !find.hits.isEmpty else { return tr("Aucun résultat") }
        return tr("\(find.position ?? 0) sur \(find.hits.count)")
    }
}

extension EnvironmentValues {
    /// The words « Rechercher dans la conversation » looks for: marked in the messages.
    @Entry var chatFindQuery: String = ""
    /// The thread's: its messages tell it where the words stand.
    @Entry var chatFindMarks: ChatFindMarks? = nil
    /// « Vue concentrée »: the messages alone, the tools of a turn folded into one line.
    @Entry var chatFocusView: Bool = false
}

/// A small button with only a symbol: the chat's header, the search, the pinned request, a
/// message's actions.
struct ChatIconButton: View {
    let label: String
    let systemImage: String
    var size: CGFloat = 28
    var isOn = false
    let action: () -> Void

    @State private var isHovered = false
    @Environment(\.isEnabled) private var isEnabled

    var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: size >= 28 ? 13 : 11, weight: .medium))
                .foregroundStyle(isOn ? Palette.run : isHovered ? Palette.ink : Palette.ink2)
                .opacity(isEnabled ? 1 : 0.4)
                .frame(width: size, height: size)
                .background(
                    RoundedRectangle(cornerRadius: size >= 28 ? 8 : 6, style: .continuous)
                        .fill(isOn ? Palette.runSoft : isHovered && isEnabled ? Palette.controlFill : .clear)
                )
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(label)
        .accessibilityLabel(label)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// Copies a text and says so: the symbol turns into a check for a moment.
struct ChatCopyButton: View {
    let label: String
    let text: () -> String
    var size: CGFloat = 22

    @State private var isCopied = false

    var body: some View {
        ChatIconButton(label: isCopied ? tr("Copié") : label, systemImage: isCopied ? "checkmark" : "doc.on.doc", size: size) {
            ChatPasteboard.copy(text())
            isCopied = true
        }
        .task(id: isCopied) {
            guard isCopied else { return }
            try? await Task.sleep(for: .seconds(1.4))
            isCopied = false
        }
    }
}

enum ChatPasteboard {
    @MainActor
    static func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }
}
