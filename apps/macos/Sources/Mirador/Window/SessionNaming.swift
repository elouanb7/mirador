import MiradorCore
import SwiftUI

// « Renommer… » and « Épingler » on a session, wherever a session has a row: the chat's list,
// « Sessions » of « Vue d’ensemble » and of a workspace's page. The core writes the name as
// Claude Code does (core `session_names`) and keeps the pins (core `pins`); it also tells which
// sessions hold an answer bookmarked in Claude Code (core `bookmarks`), shown by a discreet mark.

/// What the rows call. `AppModel` provides it for real; the previews do nothing.
@MainActor
protocol SessionNamingModel: AnyObject {
    /// « Renommer… » : the core writes the name into the session's transcript. The name as
    /// written; nil when it could not (why goes to `lastError`).
    func renameSession(_ sessionId: String, to name: String) -> String?
    /// « Épingler » (true) or « Retirer l’épingle » (false).
    func setSessionPinned(_ sessionId: String, _ pinned: Bool)
}

extension AppModel: SessionNamingModel {
    func renameSession(_ sessionId: String, to name: String) -> String? {
        var written: String?
        send { written = try $0.renameSession(sessionId: sessionId, name: name) }
        return written
    }

    func setSessionPinned(_ sessionId: String, _ pinned: Bool) {
        send { try $0.setSessionPinned(sessionId: sessionId, pinned: pinned) }
    }
}

/// The calls of a session's menu, handed down by the window to every list of sessions.
struct SessionNamingActions {
    /// The session's id, the name typed (the core trims it and refuses it empty). The name as
    /// written, nil when it was not.
    var rename: (String, String) -> String? = { _, _ in nil }
    var setPinned: (String, Bool) -> Void = { _, _ in }
}

extension SessionNamingActions {
    /// The core writes the name as Claude Code does; its refusal shows as a toast (`lastError`).
    @MainActor
    init(model: some WindowModel) {
        guard let naming = model as? any SessionNamingModel else { return }
        rename = { id, name in naming.renameSession(id, to: name) }
        setPinned = { id, pinned in withAnimation(.easeOut(duration: 0.2)) { naming.setSessionPinned(id, pinned) } }
    }
}

extension EnvironmentValues {
    /// Set by the main window and the detached chat's; the previews keep the one that does nothing.
    @Entry var sessionNaming = SessionNamingActions()
}

/// « Renommer… », « Épingler » or « Retirer l’épingle », in a session's right-click menu.
struct SessionNamingMenu: View {
    let isPinned: Bool
    /// nil for a session Mirador only reads: its name is its tool's to keep.
    let onRename: (() -> Void)?
    let onSetPinned: (Bool) -> Void

    var body: some View {
        if let onRename {
            Button(tr("Renommer…"), systemImage: "pencil", action: onRename)
        }
        if isPinned {
            Button(tr("Retirer l’épingle"), systemImage: "pin.slash") { onSetPinned(false) }
        } else {
            Button(tr("Épingler"), systemImage: "pin") { onSetPinned(true) }
        }
    }
}

/// The small marks after a session's title: its pin, and a bookmark when it or an answer of it
/// is bookmarked. Always grey: the signal color is for what waits.
struct SessionMarks: View {
    let pinned: Bool
    let bookmarked: Bool
    var size: CGFloat = 10

    var body: some View {
        if pinned || bookmarked {
            HStack(spacing: 4) {
                if pinned {
                    Image(systemName: "pin.fill")
                        .help(tr("Épinglée dans Mirador"))
                }
                if bookmarked {
                    Image(systemName: "bookmark.fill")
                        .help(tr("Dans les signets"))
                }
            }
            .font(.system(size: size))
            .foregroundStyle(Palette.ink3)
            .fixedSize()
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label)
        }
    }

    private var label: String {
        [pinned ? tr("Épinglée") : nil, bookmarked ? tr("Dans les signets") : nil]
            .compactMap { $0 }
            .joined(separator: ", ")
    }
}

/// A session's title as a field, in its row: ↩ keeps the name, Échap or a click elsewhere
/// leaves the title as it was. An empty or unchanged name writes nothing.
struct SessionRenameField: View {
    let title: String
    var fontSize: CGFloat = 13
    let onCommit: (String) -> Void
    let onCancel: () -> Void

    @State private var text: String
    @FocusState private var isFocused: Bool
    /// The previews: ImageRenderer draws no field.
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText
    /// The field went away through ↩ or Échap: the focus it loses then is no cancel.
    @State private var isDone = false

    init(title: String, fontSize: CGFloat = 13, onCommit: @escaping (String) -> Void, onCancel: @escaping () -> Void) {
        self.title = title
        self.fontSize = fontSize
        self.onCommit = onCommit
        self.onCancel = onCancel
        _text = State(initialValue: title)
    }

    var body: some View {
        field
            .font(.system(size: fontSize))
            .foregroundStyle(Palette.ink)
            .lineLimit(1)
            .padding(.horizontal, 5)
            .frame(height: fontSize + 9)
            .background {
                RoundedRectangle(cornerRadius: 5, style: .continuous)
                    .fill(Palette.paper)
            }
            .overlay {
                RoundedRectangle(cornerRadius: 5, style: .continuous)
                    .strokeBorder(Palette.run, lineWidth: 1.5)
            }
            .onSubmit(commit)
            .onKeyPress(.escape) {
                finish(onCancel)
                return .handled
            }
            .onAppear { isFocused = true }
            .onChange(of: isFocused) { _, focused in
                if !focused { finish(onCancel) }
            }
            .accessibilityLabel(tr("Nouveau nom de la session"))
    }

    @ViewBuilder
    private var field: some View {
        if drawsFieldsAsText {
            Text(text)
                .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            TextField(tr("Nom de la session"), text: $text)
                .textFieldStyle(.plain)
                .focused($isFocused)
        }
    }

    private func commit() {
        let name = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if name.isEmpty || name == title {
            finish(onCancel)
        } else {
            finish { onCommit(name) }
        }
    }

    private func finish(_ action: () -> Void) {
        guard !isDone else { return }
        isDone = true
        action()
    }
}

/// The session whose title is a field, and the names just written until the core's lists carry
/// them (no flash of the former title meanwhile). One per list of sessions.
struct SessionRenaming: Equatable {
    struct Typed: Equatable {
        let name: String
        /// The core's title when the name was written: once it changes, the core's wins.
        let was: String
    }

    var sessionId: String?
    var typed: [String: Typed] = [:]

    /// The title to show: the name just written, else the core's.
    func title(_ sessionId: String, _ title: String) -> String {
        guard let typed = typed[sessionId], typed.was == title else { return title }
        return typed.name
    }

    /// Ends the field; `written`: the name the core wrote, shown until its lists carry it.
    mutating func end(_ sessionId: String, written: String?, was title: String) {
        if self.sessionId == sessionId { self.sessionId = nil }
        if let written { typed[sessionId] = Typed(name: written, was: title) }
    }

    /// The core's lists now (titles by session id): a name they moved on from is let go.
    mutating func received(_ titles: [String: String]) {
        let kept = typed.filter { id, typed in titles[id] == typed.was }
        if kept != typed { typed = kept }
    }
}
