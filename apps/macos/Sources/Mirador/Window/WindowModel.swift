import Foundation
import MiradorCore
import Observation

/// What the main window reads and calls. `AppModel` provides it for real; the previews use
/// sample data. Every action below follows a click: the window never answers on its own.
@MainActor
protocol WindowModel: AnyObject {
    var snapshot: CoreSnapshot { get }
    /// Not ignored, most urgent first.
    var workspaces: [WorkspaceView] { get }
    var lastError: String? { get }

    func requests(inWorkspace id: Int64) -> [RequestView]
    func sessions(inWorkspace id: Int64) -> [SessionView]
    /// « Journée » of « Vue d’ensemble » at `now` (milliseconds): one row per workspace. The core
    /// reads no file for it: quick enough for a view's body.
    func dayTimeline(now: Int64) -> DayTimelineView?
    /// « Journée » of a workspace's page: one row per session.
    func workspaceTimeline(_ id: Int64, now: Int64) -> DayTimelineView?

    func allow(_ id: Int64)
    func allowAlways(_ id: Int64, rule: UInt32)
    func deny(_ id: Int64)
    func answer(_ id: Int64, _ answers: [String: String])
    func openInEditor(_ id: Int64)
    /// A button of a terminal's screen (`RequestKind.terminal`), by its index.
    func answerTerminal(_ id: Int64, action: Int)

    func validateWorkspace(_ id: Int64)
    /// « Masquer » : out of the lists; its sessions go to the workspace around it.
    func ignoreWorkspace(_ id: Int64)
    /// « Afficher » : a hidden workspace back in the lists.
    func restoreWorkspace(_ id: Int64)
    /// « Épingler » / « Désépingler » : first in the sidebar (pinning validates it).
    func setWorkspacePinned(_ id: Int64, _ pinned: Bool)
    /// Replaces a workspace's tags (the core cleans them; tagging validates it).
    func setWorkspaceTags(_ id: Int64, _ tags: [String])
    /// Every tag in use, by name, with how many workspaces carry it.
    var workspaceTags: [TagView] { get }
    /// « Créer un workspace pour ce dossier » : the new workspace's id, nil when it failed (the
    /// reason is in `lastError`).
    func createWorkspace(forSession sessionId: String) async -> Int64?
    /// The hidden workspaces (« Masqués »), by name. Reads the registry off the main thread.
    func setAsideWorkspaces() async -> [WorkspaceView]
    func detectWorkspaces() async
    /// « Ouvrir dans Cursor » on a workspace page: the whole workspace.
    func openWorkspace(_ id: Int64) async

    /// « Marquer ponctuelle » (true) or « Remettre dans Non classé » (false) on a session no
    /// workspace covers: out of « Non classé », no workspace made; its requests still come.
    func setSessionOneOff(_ sessionId: String, _ oneOff: Bool)
    /// « Toujours ponctuel dans ce dossier » : the folder joins « Dossiers ponctuels ». Returns
    /// it (`~/…`), nil when it failed (the reason is in `lastError`).
    func keepFolderOneOff(forSession sessionId: String) -> String?
    /// « Dossiers ponctuels » and the folder of « Sans workspace »; nil without the core.
    func oneOffSettings() -> OneOffSettingsView?

    func suggestProject(for text: String) async -> ProjectSuggestion?
    /// `editor`: the one picked in « Lancer »'s menu; nil, the project's editor.
    func launch(_ text: String, in workspaceId: Int64, suggested: Int64?, editor: EditorView?) async
    /// « Sans workspace » : the request in the scratch folder (made if needed), in the editor
    /// chosen in Réglages (or `editor`, picked in « Lancer »'s menu).
    func launchWithoutWorkspace(_ text: String, editor: EditorView?) async
    /// « Lancer »'s editors for a new conversation: the project's first (the one of Réglages
    /// without a project), then the other editors chosen in Réglages › Éditeurs that can receive
    /// the request.
    func launchEditors(for workspaceId: Int64?) -> [EditorView]
    func openSession(_ sessionId: String) async
}

extension AppModel: WindowModel {}

/// The previews' sample model shows no hidden workspace and opens nothing.
extension WindowModel {
    func dayTimeline(now: Int64) -> DayTimelineView? { nil }
    func workspaceTimeline(_ id: Int64, now: Int64) -> DayTimelineView? { nil }
    func restoreWorkspace(_ id: Int64) {}
    func setWorkspacePinned(_ id: Int64, _ pinned: Bool) {}
    func setWorkspaceTags(_ id: Int64, _ tags: [String]) {}
    /// The previews: the tags of the sample workspaces, each with its workspaces.
    var workspaceTags: [TagView] {
        var carriers: [String: [WorkspaceView]] = [:]
        for workspace in workspaces {
            for tag in workspace.tags { carriers[tag, default: []].append(workspace) }
        }
        return carriers.map { name, list in
            TagView(
                name: name,
                count: UInt32(list.count),
                countLabel: tr(list.count, one: "\(list.count) workspace", other: "\(list.count) workspaces"),
                workspaces: list
                    .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
                    .map { TagWorkspaceView(id: $0.id, name: $0.name, callsign: $0.callsign) }
            )
        }
        .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }
    func createWorkspace(forSession sessionId: String) async -> Int64? { nil }
    func setAsideWorkspaces() async -> [WorkspaceView] { [] }
    func openWorkspace(_ id: Int64) async {}
    func setSessionOneOff(_ sessionId: String, _ oneOff: Bool) {}
    func keepFolderOneOff(forSession sessionId: String) -> String? { nil }
    func oneOffSettings() -> OneOffSettingsView? { nil }
    func launchWithoutWorkspace(_ text: String, editor: EditorView?) async {}
    func launchEditors(for workspaceId: Int64?) -> [EditorView] { [] }
}

// MARK: - Registry calls of the window

extension AppModel {
    func dayTimeline(now: Int64) -> DayTimelineView? {
        try? core?.dayTimeline(nowMs: now)
    }

    func workspaceTimeline(_ id: Int64, now: Int64) -> DayTimelineView? {
        try? core?.workspaceTimeline(workspaceId: id, nowMs: now)
    }

    /// « Afficher » : the core shows a hidden workspace again, as a validated one.
    func restoreWorkspace(_ id: Int64) {
        send { try $0.restoreWorkspace(id: id) }
    }

    func setWorkspacePinned(_ id: Int64, _ pinned: Bool) {
        send { try $0.setWorkspacePinned(id: id, pinned: pinned) }
    }

    func setWorkspaceTags(_ id: Int64, _ tags: [String]) {
        send { try $0.setWorkspaceTags(id: id, tags: tags) }
    }

    func createWorkspace(forSession sessionId: String) async -> Int64? {
        let created = CreatedWorkspace()
        await background { core in
            created.id = try core.createWorkspaceForSession(sessionId: sessionId)
        }
        return created.id
    }

    /// The hidden workspaces (« Masqués » in Réglages), by name. The core reads every
    /// workspace, `STATUS.md` included, off the main thread; then the model refreshes. Call it
    /// from a `.task` (keyed on `workspaces`), never from a view's body.
    func setAsideWorkspaces() async -> [WorkspaceView] {
        let found = WorkspaceList()
        await background { core in
            found.value = try core.allWorkspaces().filter { $0.status == .ignored }
        }
        return found.value.sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    /// « Ouvrir dans Cursor »: the window already open on the workspace comes to the front
    /// (Accessibility). Without it, the editor opens the folder that window shows alone, if any
    /// (it brings that window back), else the workspace's `.code-workspace` or first folder
    /// (`open -a`, which waits: off the main thread).
    func openWorkspace(_ id: Int64) async {
        if raiseEditorWindow(ofWorkspace: id) { return }
        if let folder = ThumbnailService.shared.foldersAlone[id] {
            await background { try $0.openWorkspaceFolder(workspaceId: id, folder: folder) }
            return
        }
        await background { try $0.openWorkspace(workspaceId: id) }
    }

    // MARK: Ponctuelle (core `one_off`)

    func setSessionOneOff(_ sessionId: String, _ oneOff: Bool) {
        send { try $0.setSessionOneOff(sessionId: sessionId, oneOff: oneOff) }
    }

    func keepFolderOneOff(forSession sessionId: String) -> String? {
        var folder: String?
        send { folder = try $0.keepFolderOneOff(sessionId: sessionId) }
        return folder
    }

    func oneOffSettings() -> OneOffSettingsView? {
        try? core?.oneOffSettings()
    }

    func removeOneOffFolder(_ path: String) {
        send { try $0.removeOneOffFolder(path: path) }
    }

    func setScratchFolder(_ path: String?) -> String? {
        guard let core else { return tr("Le cœur de Mirador n’a pas démarré.") }
        do {
            try core.setScratchFolder(path: path)
            refresh()
            return nil
        } catch {
            return coreErrorMessage(error)
        }
    }

    /// The scratch folder is made, then the editor opens (`open -a`, which waits: off the main
    /// thread).
    func launchWithoutWorkspace(_ text: String, editor: EditorView?) async {
        await background { try $0.launchWithoutWorkspace(text: text, editorId: editor?.id) }
    }

    func launchEditors(for workspaceId: Int64?) -> [EditorView] {
        core?.launchEditors(workspaceId: workspaceId) ?? []
    }
}

/// Carries the core's answer out of `background` (written there, read after the await).
private final class WorkspaceList: @unchecked Sendable {
    var value: [WorkspaceView] = []
}

private final class CreatedWorkspace: @unchecked Sendable {
    var id: Int64?
}

/// A page of the window.
enum WindowDestination: Hashable {
    case overview
    /// « Suivi »: what is left to validate, commit or push (WrapUpPage.swift).
    case wrapUp
    /// « Activité »: a week or a month of Claude Code (RecapPage.swift).
    case activity
    /// « À relire »: the finished tasks, with what they changed (ReviewPage.swift).
    case review
    /// The issues labelled « claude » (Linear/).
    case linear
    case workspace(Int64)
    case settings
}

/// A section of « Vue d’ensemble » the sidebar scrolls to.
enum OverviewAnchor: Hashable {
    case pending
    case sessions
    case unsorted
}

/// A click on « En attente », « Sessions » or « Non classé » in the sidebar: each click scrolls
/// again, even to the same section.
struct OverviewJump: Hashable {
    let anchor: OverviewAnchor
    let id = UUID()
}

/// A short message at the bottom of the window (component `Toast`).
struct WindowToast: Equatable, Identifiable {
    enum Tone {
        /// Something for the user to do next (still signal dot).
        case info
        /// Something went wrong (triangle).
        case error
    }

    let id = UUID()
    var message: String
    var tone: Tone = .info
}

/// What the window remembers while it is open: the page, the command bar, the toast.
/// Owned by `MainWindowController`, so it survives closing and reopening the window. Each tab of
/// the detached conversations (ChatWindows) has one too, for its request and its toasts.
@MainActor
@Observable
final class WindowState: Identifiable {
    nonisolated let id = UUID()
    var destination: WindowDestination? = .overview
    /// The section of « Vue d’ensemble » to scroll to, set by the sidebar; forgotten once scrolled to.
    var overviewJump: OverviewJump?
    /// The page each long list of « Vue d’ensemble » shows, kept while the window lives.
    var overviewPages = ListPages()
    var toast: WindowToast?
    /// « Nouvelle issue » being written, at the right of the window.
    var newIssue: LinearNewIssueSeed?
    /// What was typed in one started from the Linear page, until it is created.
    @ObservationIgnored private var issueDraft: LinearNewIssueSeed?
    @ObservationIgnored private var writesDraft = false
    /// « Détecter les workspaces » is reading the editors' recent folders.
    var isDetecting = false

    // MARK: Command bar

    var commandText = ""
    /// The model's (or keywords') answer for `commandText`, when it has 4 characters or more.
    var suggestion: ProjectSuggestion?
    /// True while `suggestion` is being looked for.
    var isSuggesting = false
    /// A workspace the user picked (pill, or « Nouvelle session » on a workspace page).
    var pickedWorkspace: Int64? {
        didSet { if pickedWorkspace != nil { picksNoWorkspace = false } }
    }
    /// « Sans workspace » : the new conversation starts in the scratch folder (Réglages ›
    /// Workspaces), whatever the suggestion.
    var picksNoWorkspace = false {
        didSet { if picksNoWorkspace { pickedWorkspace = nil } }
    }
    var isLaunching = false

    /// The ⌘K chat (Chat/): `commandText` is its new conversation's draft.
    let chat: ChatState

    init(chat: ChatState = ChatState()) {
        self.chat = chat
    }

    @ObservationIgnored private var toastTask: Task<Void, Never>?

    /// Below this many characters, the command bar does not look for a project.
    static let suggestionThreshold = 4

    var trimmedCommand: String {
        commandText.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// The workspace ↩ launches in: the user's pick, else the one that clearly stands out;
    /// none with « Sans workspace ».
    var selectedWorkspace: Int64? {
        picksNoWorkspace ? nil : pickedWorkspace ?? suggestion?.chosen
    }

    func show(_ toast: WindowToast, for seconds: Double = 4) {
        self.toast = toast
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            guard !Task.isCancelled else { return }
            self?.toast = nil
        }
    }

    /// The chat closed on an empty request: the project picked for it goes too.
    func forgetPickWithoutDraft() {
        guard trimmedCommand.isEmpty else { return }
        pickedWorkspace = nil
        picksNoWorkspace = false
        chat.store.issues[chat.newDraftKey] = nil
    }

    func resetCommand() {
        commandText = ""
        suggestion = nil
        isSuggesting = false
        pickedWorkspace = nil
        picksNoWorkspace = false
    }

    /// « En attente », « Sessions », « Non classé » in the sidebar: « Vue d’ensemble », scrolled to
    /// that section.
    func jump(to anchor: OverviewAnchor) {
        destination = .overview
        overviewJump = OverviewJump(anchor: anchor)
    }

    /// « Nouvelle session » on a workspace page: the chat, on a new conversation in this
    /// workspace.
    func startSession(in workspaceId: Int64) {
        pickedWorkspace = workspaceId
        chat.open(.new)
    }

    // MARK: New issue

    /// « Nouvelle issue »: from the Linear page, what was left unfinished comes back, and one
    /// already open stays. From elsewhere, the words it starts with.
    func write(_ seed: LinearNewIssueSeed) {
        guard seed.isBlank else {
            writesDraft = false
            newIssue = seed
            return
        }
        guard newIssue == nil else { return }
        writesDraft = true
        newIssue = issueDraft ?? seed
    }

    func keepDraft(title: String, description: String) {
        guard writesDraft else { return }
        let draft = LinearNewIssueSeed(title: title, description: description)
        issueDraft = draft.isBlank ? nil : draft
    }

    /// Created: nothing is left to find again.
    func finishIssue() {
        if writesDraft { issueDraft = nil }
        newIssue = nil
    }

    /// « Lancer avec Claude » on a Linear issue: the chat, on a new conversation that starts with
    /// its request, after what was already written there. `workspaceId` nil: to pick.
    func startTask(for issue: LinearIssueTask, in workspaceId: Int64?) {
        let store = chat.store
        let key = chat.newDraftKey
        // Another issue opened and left as it was: this one takes its place.
        if let other = store.issues[key], other.request == trimmedCommand { forgetRequest() }
        commandText = trimmedCommand.isEmpty ? issue.request : commandText + "\n\n" + issue.request
        store.issues[key] = issue
        if let workspaceId {
            startSession(in: workspaceId)
        } else {
            chat.open(.new)
        }
    }

    /// Nothing written, joined nor asked yet: a new conversation can take its place.
    var isBlank: Bool {
        chat.selection == .new && trimmedCommand.isEmpty && !isLaunching && !chat.dictation.holdsField
            && chat.store.attachments[chat.newDraftKey]?.isEmpty != false
            && chat.store.issues[chat.newDraftKey] == nil
    }

    /// « Détacher », « Réintégrer »: what `other` shows comes here, its request being written
    /// with it (after the one already here, if any).
    func take(from other: WindowState) {
        let store = chat.store
        if !other.trimmedCommand.isEmpty || store.attachments[other.chat.newDraftKey]?.isEmpty == false {
            commandText = trimmedCommand.isEmpty ? other.commandText : commandText + "\n\n" + other.commandText
            suggestion = other.suggestion
            if other.picksNoWorkspace { picksNoWorkspace = true } else { pickedWorkspace = other.pickedWorkspace }
            chat.attach(store.attachments[other.chat.newDraftKey] ?? [], to: chat.newDraftKey)
            store.choices[chat.newDraftKey] = store.choices[other.chat.newDraftKey]
            store.launchModes[chat.newDraftKey] = store.launchModes[other.chat.newDraftKey]
            if let issue = store.issues[other.chat.newDraftKey] { store.issues[chat.newDraftKey] = issue }
            other.forgetRequest()
        }
        chat.select(other.chat.selection, conversation: other.chat.selectedConversation)
        if other.chat.selection == .launched {
            chat.launched = other.chat.launched
            other.chat.select(.new)
        }
    }

    /// The new conversation's request and all that goes with it.
    func forgetRequest() {
        resetCommand()
        chat.store.attachments[chat.newDraftKey] = nil
        chat.store.composeErrors[chat.newDraftKey] = nil
        chat.store.choices[chat.newDraftKey] = nil
        chat.store.folderChoices[chat.newDraftKey] = nil
        chat.store.launchModes[chat.newDraftKey] = nil
        chat.store.issues[chat.newDraftKey] = nil
    }
}
