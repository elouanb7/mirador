import MiradorCore
import SwiftUI

/// What the list of conversations shows besides them: a search, « Signets ».
struct ChatListTools: Equatable {
    var query = ""
    /// What the search found; nil without one.
    var matches: [ConversationMatch]? = nil
    /// `matches` are of the words before.
    var isSearching = false
    var showsBookmarks = false
    var bookmarks: [BookmarkView] = []
    /// Bumped by ⇧⌘F: the field takes the keyboard.
    var focusRequest = 0

    var words: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// The conversations found by their title or their project, then by their messages alone.
    var namedMatches: [ConversationMatch] { (matches ?? []).filter { isNamed($0) } }
    var spokenMatches: [ConversationMatch] { (matches ?? []).filter { !isNamed($0) } }
    /// As the list shows them.
    var orderedMatches: [ConversationMatch] { namedMatches + spokenMatches }

    /// Its title or its project holds every word.
    private func isNamed(_ match: ConversationMatch) -> Bool {
        let conversation = match.conversation
        return Self.holds(words, in: [conversation.title, conversation.workspaceName, conversation.callsign])
    }

    /// The bookmarks, or those that hold the words.
    var shownBookmarks: [BookmarkView] {
        guard !words.isEmpty else { return bookmarks }
        return bookmarks.filter { Self.holds(words, in: [$0.title, $0.excerpt]) }
    }

    private static func holds(_ words: String, in texts: [String]) -> Bool {
        words.split(separator: " ").allSatisfy { word in texts.contains { $0.localizedStandardContains(word) } }
    }

    /// The conversation itself is bookmarked, not only an answer of it.
    func isBookmarked(_ sessionId: String) -> Bool {
        bookmarks.contains { $0.wholeConversation && $0.sessionId == sessionId }
    }
}

struct ChatListActions {
    var setQuery: (String) -> Void = { _ in }
    var openMatch: (ConversationMatch) -> Void = { _ in }
    var showBookmarks: (Bool) -> Void = { _ in }
    var openBookmark: (BookmarkView) -> Void = { _ in }
    var removeBookmark: (BookmarkView) -> Void = { _ in }
    /// « Ajouter aux signets » on a whole conversation.
    var setConversationBookmark: (_ sessionId: String, _ bookmarked: Bool) -> Void = { _, _ in }
    /// « Ouvrir dans un nouvel onglet »; nil over the main window.
    var openInTab: ((ConversationView) -> Void)? = nil
    /// « Ouvrir dans une nouvelle fenêtre ».
    var openInWindow: ((ConversationView) -> Void)? = nil
}

/// The head of the conversations: their search with « + » beside it, then what the list shows,
/// the conversations or « Signets ». The search looks in the one shown.
struct ChatListHead: View {
    let tools: ChatListTools
    let actions: ChatListActions
    /// In the menu under a narrow window's title: ready to type as it opens.
    var takesKeyboard = false
    /// A new conversation is shown.
    let isNew: Bool
    let onNew: () -> Void
    /// ↓ and ↑ over the results; false when there is none.
    let onMove: (Int) -> Bool
    let onSubmit: () -> Void

    @Environment(\.chatStaticRendering) private var isStatic
    @FocusState private var isFocused: Bool

    private var prompt: String {
        tools.showsBookmarks ? tr("Rechercher dans les signets") : tr("Rechercher")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 6) {
                searchField
                NewConversationButton(isOn: isNew, action: onNew)
            }
            SegmentedControl(
                label: tr("Ce que montre la liste"),
                options: [(false, tr("Conversations")), (true, bookmarksTitle)],
                selection: tools.showsBookmarks,
                onSelect: actions.showBookmarks
            )
        }
        .onAppear {
            guard takesKeyboard else { return }
            // Opened again, the menu starts from the conversations (its field, closing, writes
            // what it held).
            if !tools.query.isEmpty { actions.setQuery("") }
            isFocused = true
        }
        .onChange(of: tools.focusRequest) { isFocused = true }
    }

    /// « Signets 4 ».
    private var bookmarksTitle: String {
        tools.bookmarks.isEmpty ? tr("Signets") : "\(tr("Signets")) \(tools.bookmarks.count)"
    }

    private var searchField: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12))
                .foregroundStyle(isFocused ? Palette.ink2 : Palette.ink3)
                .accessibilityHidden(true)
            field
            if !tools.query.isEmpty {
                Button { actions.setQuery("") } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
                .buttonStyle(.plain)
                .help(tr("Effacer"))
                .accessibilityLabel(tr("Effacer la recherche"))
            }
        }
        .padding(.leading, 9)
        .padding(.trailing, 8)
        .settlesSmallText()
        .frame(height: 30)
        .background {
            let shape = RoundedRectangle(cornerRadius: 8, style: .continuous)
            shape.fill(isFocused ? Palette.card : Palette.controlFill)
                .overlay { if isFocused { shape.strokeBorder(Palette.focusRing, lineWidth: 1) } }
        }
        .contentShape(Rectangle())
        .onTapGesture { isFocused = true }
        .onOutsideClick { isFocused = false }
        .help(tr("Titre, projet ou mots de la conversation (⇧⌘F)"))
    }

    @ViewBuilder
    private var field: some View {
        if isStatic {
            Text(tools.query.isEmpty ? prompt : tools.query)
                .font(.system(size: 13))
                .foregroundStyle(tools.query.isEmpty ? Palette.ink3 : Palette.ink)
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            TextField(
                prompt, text: Binding(get: { tools.query }, set: { actions.setQuery($0) }),
                prompt: Text(prompt).foregroundStyle(Palette.ink3)
            )
            .textFieldStyle(.plain)
            .font(.system(size: 13))
            .foregroundStyle(Palette.ink)
            .focused($isFocused)
            .onSubmit(onSubmit)
            .onKeyPress(.downArrow) { onMove(1) ? .handled : .ignored }
            .onKeyPress(.upArrow) { onMove(-1) ? .handled : .ignored }
            .onExitCommand { if tools.query.isEmpty { isFocused = false } else { actions.setQuery("") } }
        }
    }
}

/// « + », beside the search: « Nouvelle conversation ».
private struct NewConversationButton: View {
    let isOn: Bool
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: "plus")
                .font(.system(size: 14, weight: .medium))
                .foregroundStyle(Palette.ink)
                .frame(width: 30, height: 30)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(isOn || isHovered ? Palette.controlFillHover : Palette.controlFill)
                )
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .keyboardShortcut("n", modifiers: .command)
        .help(tr("Nouvelle conversation (⌘N)"))
        .accessibilityLabel(tr("Nouvelle conversation"))
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// The conversations found: those named so, then those where the words were written. Each with
/// its place and its time, then the words where they stand.
struct ChatMatchList: View {
    let tools: ChatListTools
    let selection: ChatSelection
    /// The one ↩ opens.
    let highlighted: String?
    let now: Int64
    let actions: ChatListActions

    var body: some View {
        LazyVStack(alignment: .leading, spacing: 2) {
            let named = tools.namedMatches
            let spoken = tools.spokenMatches
            if named.isEmpty, spoken.isEmpty {
                SectionLabel(text: tools.isSearching ? tr("Recherche…") : tr("Aucun résultat"), color: Palette.ink3)
                if !tools.isSearching {
                    ChatListNote(text: tr("Ni titre, ni projet, ni message ne contient ces mots."))
                }
            }
            section(tr("Titres et projets"), named)
            section(tr("Dans les messages"), spoken)
        }
        .padding(.bottom, Theme.Space.s2)
    }

    @ViewBuilder
    private func section(_ title: String, _ matches: [ConversationMatch]) -> some View {
        if !matches.isEmpty {
            SectionLabel(text: "\(title) · \(matches.count)", color: Palette.ink3)
            ForEach(matches, id: \.conversation.sessionId) { match in
                MatchRow(
                    match: match, words: tools.words,
                    isSelected: selection == .session(match.conversation.sessionId),
                    isHighlighted: highlighted == match.conversation.sessionId, now: now
                ) { actions.openMatch(match) }
                .contextMenu {
                    ChatOpenElsewhereMenu(conversation: match.conversation, actions: actions)
                    ChatBookmarkMenuItem(
                        isBookmarked: tools.isBookmarked(match.conversation.sessionId)
                    ) { actions.setConversationBookmark(match.conversation.sessionId, $0) }
                }
            }
        }
    }
}

private struct MatchRow: View {
    let match: ConversationMatch
    let words: String
    let isSelected: Bool
    let isHighlighted: Bool
    let now: Int64
    let action: () -> Void

    @State private var isHovered = false

    private var conversation: ConversationView { match.conversation }

    var body: some View {
        Button(action: action) {
            HStack(alignment: .top, spacing: 10) {
                StateGlyph(state: conversation.state, size: 11)
                    .frame(width: 12, height: 18)
                VStack(alignment: .leading, spacing: 2) {
                    Text(marked(conversation.title))
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                    HStack(spacing: 8) {
                        Text(marked(conversation.callsign.isEmpty ? conversation.workspaceName : conversation.callsign))
                            .font(.system(size: 11, design: .monospaced))
                            .lineLimit(1)
                        Spacer(minLength: 0)
                        Text(timeLabel)
                            .font(.system(size: 11))
                            .monospacedDigit()
                            .lineLimit(1)
                            .fixedSize()
                    }
                    .foregroundStyle(Palette.ink3)
                    if let excerpt = match.excerpt {
                        Text(marked(excerpt))
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink2)
                            .lineLimit(2)
                            .multilineTextAlignment(.leading)
                            .padding(.top, 1)
                    }
                }
            }
            .padding(8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RowBackground(isSelected: isSelected, isHovered: isHovered || isHighlighted))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(help)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
    }

    private var timeLabel: String {
        timeAgo(nowMs: now, atMs: conversation.lastPromptAt > 0 ? conversation.lastPromptAt : conversation.lastActivityAt)
    }

    private var help: String {
        guard match.messages > 0 else { return conversation.title }
        let count = Int(match.messages)
        return conversation.title + "\n" + tr(count, one: "\(count) message contient ces mots", other: "\(count) messages contiennent ces mots")
    }

    private func marked(_ text: String) -> AttributedString {
        ChatFind.marked(AttributedString(text), words: words)
    }
}

/// « Signets »: the conversations and Claude's answers to find again, the latest set first. A
/// click goes there.
struct ChatBookmarkList: View {
    let tools: ChatListTools
    /// The conversation shown, offered while there is no bookmark yet.
    let current: ConversationView?
    let now: Int64
    let actions: ChatListActions

    var body: some View {
        LazyVStack(alignment: .leading, spacing: 2) {
            if tools.bookmarks.isEmpty {
                empty
            } else {
                let shown = tools.shownBookmarks
                if shown.isEmpty {
                    SectionLabel(text: tr("Aucun résultat"), color: Palette.ink3)
                    ChatListNote(text: tr("Aucun signet ne contient ces mots."))
                } else {
                    Color.clear.frame(height: 14)
                }
                ForEach(shown, id: \.self) { bookmark in
                    BookmarkRow(
                        bookmark: bookmark, words: tools.words, now: now,
                        onRemove: { actions.removeBookmark(bookmark) }
                    ) { actions.openBookmark(bookmark) }
                        .contextMenu {
                            Button(tr("Retirer des signets"), systemImage: "bookmark.slash") {
                                actions.removeBookmark(bookmark)
                            }
                            .disabled(bookmark.fromClaudeCode)
                            if bookmark.fromClaudeCode { Text(tr("Posé dans Claude Code : à retirer là-bas")) }
                        }
                }
            }
        }
        .padding(.bottom, Theme.Space.s2)
    }

    private var empty: some View {
        VStack(alignment: .leading, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(tr("Aucun signet"))
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.ink2)
                    .padding(.horizontal, 8)
                ChatListNote(text: tr("Le bouton signet garde ici une conversation (dans son en-tête, ou sur sa ligne) ou une réponse de Claude (sous la réponse). Les signets posés dans Claude Code s’y ajoutent."))
            }
            if let current {
                Button {
                    actions.setConversationBookmark(current.sessionId, true)
                } label: {
                    Label(tr("Ajouter la conversation ouverte"), systemImage: "bookmark")
                        .font(.system(size: 12))
                }
                .buttonStyle(WindowButtonStyle(variant: .secondary))
                .padding(.horizontal, 8)
            }
        }
        .padding(.top, 24)
    }
}

private struct BookmarkRow: View {
    let bookmark: BookmarkView
    let words: String
    let now: Int64
    let onRemove: () -> Void
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: bookmark.wholeConversation ? "bubble.left.and.bubble.right" : "text.quote")
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.run)
                    .frame(width: 14, height: 18)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 3) {
                    Text(marked(headline))
                        .font(.system(size: 13))
                        .foregroundStyle(isLost ? Palette.ink3 : Palette.ink)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                    HStack(spacing: 8) {
                        Text(bookmark.wholeConversation ? AttributedString(tr("Conversation")) : marked(bookmark.title))
                            .lineLimit(1)
                            .truncationMode(.tail)
                        Spacer(minLength: 0)
                        Text(timeAgo(nowMs: now, atMs: bookmark.at))
                            .monospacedDigit()
                            .lineLimit(1)
                            .fixedSize()
                    }
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                }
                .padding(.trailing, isHovered && !bookmark.fromClaudeCode ? 20 : 0)
            }
            .padding(8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RowBackground(isSelected: false, isHovered: isHovered))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
        .overlay(alignment: .topTrailing) {
            if isHovered, !bookmark.fromClaudeCode {
                ChatIconButton(label: tr("Retirer des signets"), systemImage: "bookmark.slash", size: 22, action: onRemove)
                    .padding(6)
            }
        }
        .onHover { isHovered = $0 }
    }

    /// The answer is no longer in its conversation.
    private var isLost: Bool { !bookmark.wholeConversation && bookmark.excerpt.isEmpty }

    private var headline: String {
        if bookmark.wholeConversation { return bookmark.title }
        return isLost ? tr("Réponse retirée de la conversation") : bookmark.excerpt
    }

    private func marked(_ text: String) -> AttributedString {
        words.isEmpty ? AttributedString(text) : ChatFind.marked(AttributedString(text), words: words)
    }
}

/// « Ajouter aux signets », « Retirer des signets », in a menu.
struct ChatBookmarkMenuItem: View {
    let isBookmarked: Bool
    let set: (Bool) -> Void

    var body: some View {
        if isBookmarked {
            Button(tr("Retirer des signets"), systemImage: "bookmark.slash") { set(false) }
        } else {
            Button(tr("Ajouter aux signets"), systemImage: "bookmark") { set(true) }
        }
    }
}

/// A sentence in place of rows.
private struct ChatListNote: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 12))
            .lineSpacing(Theme.LineSpacing.small)
            .foregroundStyle(Palette.ink3)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 8)
    }
}

/// « Ouvrir dans un nouvel onglet », « Ouvrir dans une nouvelle fenêtre », in a row's menu.
struct ChatOpenElsewhereMenu: View {
    let conversation: ConversationView
    let actions: ChatListActions

    var body: some View {
        if let openInTab = actions.openInTab {
            Button(tr("Ouvrir dans un nouvel onglet")) { openInTab(conversation) }
        }
        if let openInWindow = actions.openInWindow {
            Button(tr("Ouvrir dans une nouvelle fenêtre")) { openInWindow(conversation) }
        }
    }
}

// MARK: - In the thread

/// The bookmarked answers of the conversation a place shows. One object for as long as the place
/// lives: a new value at each refresh of the chat drew every answer's button again.
@MainActor
final class ChatBookmarks {
    private unowned let chat: ChatState
    /// Set by the chat's view.
    var set: (_ messageId: String, _ bookmarked: Bool) -> Void = { _, _ in }
    /// ⌘D, on the whole conversation.
    var toggleConversation: () -> Void = {}

    init(chat: ChatState) { self.chat = chat }

    /// A message's `id` is its line's, then its rank in it.
    func bookmark(of messageId: String) -> BookmarkView? {
        let marked = chat.store.bookmarks
        guard !marked.isEmpty else { return nil }
        let line = messageId.lastIndex(of: ":").map { String(messageId[..<$0]) } ?? messageId
        return marked.first { !$0.wholeConversation && $0.uuid == line && $0.sessionId == chat.messagesSession }
    }
}

extension EnvironmentValues {
    /// Nil where an answer cannot be bookmarked (the previews).
    @Entry var chatBookmarks: ChatBookmarks? = nil
}

/// « Ajouter la réponse aux signets » in the menu of one of Claude's messages.
struct ChatAnswerBookmarkMenuItem: View {
    let messageId: String

    @Environment(\.chatBookmarks) private var bookmarks

    var body: some View {
        if let bookmarks {
            let bookmark = bookmarks.bookmark(of: messageId)
            if bookmark?.fromClaudeCode == true {
                Text(tr("Signet posé dans Claude Code : à retirer là-bas"))
            } else {
                ChatBookmarkMenuItem(isBookmarked: bookmark != nil) { bookmarks.set(messageId, $0) }
            }
        }
    }
}

/// « Ajouter la réponse aux signets » under an answer, with the rest of its foot; filled once
/// set, and then always in sight.
struct ChatBookmarkButton: View {
    let messageId: String
    /// The answer's foot shows.
    let isShown: Bool

    @Environment(\.chatBookmarks) private var bookmarks

    var body: some View {
        if let bookmarks {
            let bookmark = bookmarks.bookmark(of: messageId)
            if isShown || bookmark != nil {
                ChatIconButton(
                    label: label(bookmark), systemImage: bookmark == nil ? "bookmark" : "bookmark.fill", size: 22,
                    isOn: bookmark != nil
                ) {
                    bookmarks.set(messageId, bookmark == nil)
                }
                .disabled(bookmark?.fromClaudeCode == true)
            } else {
                // Its room, without a button per answer of the thread.
                Color.clear.frame(width: 22, height: 22)
            }
        }
    }

    private func label(_ bookmark: BookmarkView?) -> String {
        guard let bookmark else { return tr("Ajouter la réponse aux signets") }
        return bookmark.fromClaudeCode ? tr("Signet posé dans Claude Code : à retirer là-bas") : tr("Retirer la réponse des signets")
    }
}
