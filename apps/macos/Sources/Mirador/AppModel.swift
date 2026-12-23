import AppKit
import Foundation
import MiradorCore
import Observation

/// Bridges the Rust core and SwiftUI: holds the latest state and sends the user's answers.
/// Mirador never answers on its own: every call below follows a click.
@MainActor
@Observable
final class AppModel {
    private(set) var snapshot = CoreSnapshot(
        pending: [], sessions: [], pendingLabel: tr("Aucune demande"), runningCount: 0)
    /// Last error to show (an answer that came too late, an editor that did not open).
    private(set) var lastError: String?

    /// « Agents et tâches »: what the live sessions have at work, by session (Chat/ChatTasks.swift).
    private(set) var tasksAtWork: [String: TasksAtWorkView] = [:]

    /// Called when a request arrives (the notch plays its sound).
    @ObservationIgnored var onNewRequest: (() -> Void)?
    /// The session whose conversation the chat shows, in the window the user works in (by the
    /// chat's place, each tells its own): its requests are answered there, the notch leaves them
    /// out and makes no sound.
    private(set) var focusedConversations: [UUID: String] = [:]
    /// Called with every new state (the menu bar item on a Mac without notch).
    @ObservationIgnored var onSnapshot: ((CoreSnapshot) -> Void)?
    /// « Ouvrir » on a session Mirador runs (Sessions sans éditeur): its conversation in the
    /// chat, the only window it has.
    @ObservationIgnored var onOpenConversation: ((String) -> Void)?
    /// Read by the extensions of other files (thumbnails, follow-up messages).
    @ObservationIgnored private(set) var core: MiradorCore?
    /// The Linear page's state (Linear/LinearModel.swift).
    let linear = LinearState()
    /// « Activité »'s state (Window/RecapModel.swift).
    let recap = RecapState()
    let wrapUp = WrapUpState()
    /// The queued tasks and the alerts (Window/TaskQueue.swift, Window/SessionAlerts.swift).
    let taskQueue = TaskQueueState()
    let sessionAlerts = SessionAlertState()
    /// « À relire »'s state (Window/ReviewModel.swift).
    let review = ReviewState()
    /// The terminals beside the sessions (Terminal/TerminalModel.swift).
    let terminals = TerminalState()

    /// The checks (`--render-window-previews`): a state to show without a core.
    func showSample(_ snapshot: CoreSnapshot) { self.snapshot = snapshot }

    /// Starts the core. Returns the sentence to show when it cannot start.
    func start() -> String? {
        let listener = ChangeListener { [weak self] in
            Task { @MainActor in self?.refresh() }
        }
        // « Monnaie : Système » follows the Mac's region, whatever the language chosen.
        setSystemCurrency(code: Locale.current.currency?.identifier)
        // « Langue : Système » follows the Mac's, not the language chosen last in Mirador; and
        // at once when the Mac's changes while Mirador runs.
        _ = setSystemLanguages(codes: Localizer.systemLanguages)
        Localizer.watchSystemLanguages { [weak self] in self?.refresh() }
        do {
            core = try MiradorCore.start(listener: listener)
            // « Réglages › Choix du projet » says whether Apple's model can run here.
            core?.setAppleModelAvailable(available: AppleModelPicker.isAvailable)
            followTerminals()
            // The sessions Mirador runs go on when it quits; those kept meanwhile come back.
            if let core {
                Task.detached { core.keepHostedSessions(keeperPath: Self.ownHookPath) }
                core.followToolUpdates()
            }
            refresh()
            return nil
        } catch {
            return coreErrorMessage(error)
        }
    }

    func refresh() {
        guard let core else { return }
        do {
            let next = try core.snapshot()
            let known = Set(snapshot.pending.map(\.id))
            let arrived = next.pending.contains { !known.contains($0.id) && !focusedConversations.values.contains($0.sessionId) }
            snapshot = next
            workspaces = (try? core.workspaces()) ?? workspaces
            workspaceTags = (try? core.workspaceTags()) ?? workspaceTags
            settings = (try? core.settings()) ?? settings
            // « Langue » changed: the views that show a text draw again in the new one.
            Localizer.shared.update(choice: settings?.language)
            let currencies = currencyMenu()
            if currencies != currency { currency = currencies }
            let named = signalSwatches()
            if named != swatches { swatches = named }
            let atWork = core.tasksAtWork()
            if atWork != tasksAtWork { tasksAtWork = atWork }
            reloadLinear()
            reloadRecap()
            reloadValidations()
            reloadTaskQueue()
            reloadAlerts()
            reloadTerminals()
            reloadToolVersions()
            onSnapshot?(next)
            if arrived { onNewRequest?() }
            for id in core.takeEditorRaises() { showEditor(forRequest: id) }
        } catch {
            lastError = coreErrorMessage(error)
        }
    }

    func setFocusedConversation(_ sessionId: String?, in place: UUID) {
        if focusedConversations[place] != sessionId { focusedConversations[place] = sessionId }
    }

    /// What waits, without what the chat shows (answered there).
    var notchRequests: [RequestView] {
        guard !focusedConversations.isEmpty else { return snapshot.pending }
        return snapshot.pending.filter { !focusedConversations.values.contains($0.sessionId) }
    }

    func allow(_ id: Int64) { send { try $0.allow(requestId: id) } }

    func allowAlways(_ id: Int64, rule: UInt32) {
        send { try $0.allowAlways(requestId: id, ruleIndex: rule) }
    }

    func deny(_ id: Int64) { send { try $0.deny(requestId: id) } }

    func answer(_ id: Int64, _ answers: [String: String]) {
        send { try $0.answerQuestions(requestId: id, answers: answers) }
    }

    /// A button of a terminal's screen (a session Mirador runs, stopped on a dialog of Claude
    /// Code's): its key goes to that terminal, once, if the screen still waits. Off the main
    /// thread: the terminal may be busy with a message being pasted.
    func answerTerminal(_ id: Int64, action: Int) {
        guard let request = snapshot.pending.first(where: { $0.id == id }),
              let dialog = request.terminal else { return }
        let sessionId = request.sessionId, dialogId = dialog.id
        Task {
            await background {
                try $0.answerHostedDialog(sessionId: sessionId, dialogId: dialogId, action: UInt32(clamping: action))
            }
        }
    }

    /// « Ouvrir dans Cursor » on a request: its workspace's window in front, then the core hands
    /// the request back to the editor and opens the workspace. A request (or a terminal's
    /// screen) of a session Mirador runs opens its conversation in the chat.
    func openInEditor(_ id: Int64) {
        if let request = snapshot.pending.first(where: { $0.id == id }),
           request.kind == .terminal || isHosted(request.sessionId) {
            onOpenConversation?(request.sessionId)
            return
        }
        if let workspaceId = core?.requestWorkspace(requestId: id) {
            raiseEditorWindow(ofWorkspace: workspaceId)
        }
        send { try $0.openInEditor(requestId: id) }
    }

    /// « Ramener l'éditeur quand une autorisation l'attend » : the core chose this request (a
    /// permission Claude Code shows in the editor) as it arrived; its session's window comes to
    /// the front. Only the window: the request stays as it is, nothing is answered. Without the
    /// Accessibility permission (never asked from here, the user did not click), the core opens
    /// the workspace the way « Ouvrir » does.
    private func showEditor(forRequest id: Int64) {
        guard let request = snapshot.pending.first(where: { $0.id == id }), !isHosted(request.sessionId) else { return }
        if WindowRaiser.isTrusted, raiseEditorWindow(ofSession: request.sessionId) { return }
        Task { await background { try $0.showRequestEditor(requestId: id) } }
    }

    // MARK: Workspaces (main window)

    /// Registry, most urgent first (refreshed with the rest of the state).
    private(set) var workspaces: [WorkspaceView] = []
    /// Every tag in use (the core's count, hidden workspaces aside).
    private(set) var workspaceTags: [TagView] = []

    func requests(inWorkspace id: Int64) -> [RequestView] {
        (try? core?.workspaceRequests(workspaceId: id)) ?? []
    }

    func sessions(inWorkspace id: Int64) -> [SessionView] {
        (try? core?.workspaceSessions(workspaceId: id)) ?? []
    }

    func validateWorkspace(_ id: Int64) { send { try $0.validateWorkspace(id: id) } }

    func ignoreWorkspace(_ id: Int64) { send { try $0.ignoreWorkspace(id: id) } }

    /// Reads the editors and Claude Code again (files: off the main thread).
    func detectWorkspaces() async {
        await background { try $0.detectWorkspaces() }
    }

    // MARK: Command bar

    /// Keywords first; when they are not clear, the steps of « Choix du projet » (Réglages):
    /// Apple's model here when it is on, then Jev, Claude Haiku and Ollama in the core.
    /// Returns nil below 4 characters or when nothing is registered.
    func suggestProject(for text: String) async -> ProjectSuggestion? {
        guard let core else { return nil }
        guard let first = try? core.suggestProject(text: text), !first.choices.isEmpty else {
            return nil
        }
        if first.chosen != nil { return first }
        var appleAnswer: String?
        if settings?.pickerApple == true, AppleModelPicker.isAvailable {
            appleAnswer = await AppleModelPicker.pick(
                instructions: first.modelInstructions, prompt: first.modelPrompt,
                identifiers: first.modelIdentifiers)
        }
        // The rest of the cascade waits on the network: off the main thread.
        let answer = appleAnswer
        let picked = await Task.detached {
            try? core.pickProject(text: text, appleAnswer: answer)
        }.value
        return picked ?? first
    }

    /// Opens the workspace in its editor (or `editor`, picked in « Lancer »'s menu) and fills in
    /// the request there (the user sends it).
    func launch(_ text: String, in workspaceId: Int64, suggested: Int64?, editor: EditorView?) async {
        raiseEditorWindow(ofWorkspace: workspaceId, bundleIdentifier: editor?.bundleIdentifier)
        await background {
            try $0.launch(workspaceId: workspaceId, text: text, suggestedId: suggested, editorId: editor?.id)
        }
    }

    /// Opens a session's conversation in Cursor; looking at it ends « À relire ».
    func openSession(_ sessionId: String) async {
        if isHosted(sessionId) {
            onOpenConversation?(sessionId)
            return
        }
        raiseEditorWindow(ofSession: sessionId)
        markSessionRead(sessionId)
        await background { try $0.openSession(sessionId: sessionId) }
    }

    /// The session runs in Mirador now (Sessions sans éditeur): no editor window to open.
    func isHosted(_ sessionId: String) -> Bool {
        snapshot.sessions.contains { $0.sessionId == sessionId && $0.hosted }
    }

    /// The user looked at the session from Mirador (its conversation in the chat, or its editor):
    /// « À relire » becomes « Au repos » until Claude does something new (core `review`).
    func markSessionRead(_ sessionId: String) {
        send { try $0.markSessionRead(sessionId: sessionId) }
    }

    // MARK: Settings (they live in the core: the same on every system)

    /// nil until the core has started.
    private(set) var settings: SettingsView?

    /// Saves the settings; the core announces the change, and `refresh()` reloads them.
    func updateSettings(_ settings: SettingsView) {
        send { try $0.updateSettings(settings: settings) }
    }

    /// The signal color and the colors derived from it, for the current settings.
    func signalPalette(dark: Bool) -> SignalPalette? {
        core?.signalPalette(dark: dark)
    }

    /// The accent family, from the same « Couleur » as the signal; nil when the core is down.
    func accentPalette(dark: Bool) -> SignalPalette? {
        core?.accentPalette(dark: dark)
    }

    /// The nine swatches of « Couleur », named in the interface's language.
    private(set) var swatches: [Swatch] = signalSwatches()
    /// The « Monnaie » menu and the rate in use, which comes a moment after the choice.
    private(set) var currency = currencyMenu()

    // MARK: « Brancher Claude Code » and the rules

    /// `mirador-hook` inside Mirador.app (Contents/Helpers), or next to the binary in development.
    /// Mirador Dev names the released app's: the hooks stay as they are.
    var hookPath: String {
        if DevBuild.isRunning, let released = DevBuild.releasedHook { return released }
        return ownHookPath
    }

    /// This very app's `mirador-hook`, Mirador Dev's included: it holds the hosted sessions'
    /// terminals (`mirador-hook keeper`), so it must know this build's protocol.
    nonisolated static var ownHookPath: String {
        let bundled = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/mirador-hook")
        if FileManager.default.isExecutableFile(atPath: bundled.path) { return bundled.path }
        return Bundle.main.executableURL?.deletingLastPathComponent()
            .appendingPathComponent("mirador-hook").path ?? bundled.path
    }

    private var ownHookPath: String { Self.ownHookPath }

    func claudeIntegration() -> IntegrationStatus? {
        core?.claudeIntegration(hookPath: hookPath)
    }

    func claudeUsageLabel() -> String? {
        core?.claudeUsageLabel(hookPath: hookPath)
    }

    /// Writes Mirador's hooks into ~/.claude/settings.json (a .bak copy first). Only on a click.
    func connectClaudeCode(replaceNotifications: Bool, removeOtherApps: Bool) {
        let path = hookPath
        send {
            try $0.connectClaudeCode(
                hookPath: path, replaceNotifications: replaceNotifications,
                removeOtherApps: removeOtherApps)
        }
    }

    func disconnectClaudeCode() { send { try $0.disconnectClaudeCode() } }

    func statusRule() -> StatusRuleView? { core?.statusRule() }

    /// Writes Mirador's `rules` into ~/.claude/CLAUDE.md, in one write (a dated copy first).
    /// Only on a click.
    func installClaudeRules(_ rules: [ClaudeRule]) -> String? {
        guard let core else { return nil }
        do {
            _ = try core.installClaudeRules(rules: rules)
            return nil
        } catch {
            return coreErrorMessage(error)
        }
    }

    func removeClaudeRules(_ rules: [ClaudeRule]) -> String? {
        guard let core else { return nil }
        do {
            _ = try core.removeClaudeRules(rules: rules)
            return nil
        } catch {
            return coreErrorMessage(error)
        }
    }

    func uninstallView() -> UninstallView? { core?.uninstallView() }

    /// « Désinstaller » : the core takes Mirador out of Claude Code's files (each copied first)
    /// and turns its setting off, then the login item goes. Returns the error to show (nothing
    /// to quit then), nil when done.
    func uninstall() -> String? {
        guard let core else { return nil }
        do {
            try core.uninstall()
        } catch {
            return coreErrorMessage(error)
        }
        // From `swift run` there is no login item: nothing to take out.
        try? LaunchAtLogin.set(false)
        return nil
    }

    func allowRules() -> [AllowRuleView] { (try? core?.allowRules()) ?? [] }
    func loadAllowRules() async -> [AllowRuleView] {
        guard let core else { return [] }
        return await Task.detached { (try? core.allowRules()) ?? [] }.value
    }

    func removeAllowRule(_ rule: AllowRuleView) {
        send { try $0.removeAllowRule(file: rule.file, rule: rule.rule) }
    }

    var addRules: AddRulesActions? {
        guard let core else { return nil }
        return AddRulesActions(
            targets: { try await Task.detached { try core.allowRuleTargets() }.value },
            draft: { file, text in try await Task.detached { try core.draftAllowRules(file: file, text: text) }.value },
            add: { file, text in try await Task.detached { try core.addAllowRules(file: file, text: text) }.value }
        )
    }

    // MARK: Editor window

    static let accessibilityAskedKey = "accessibilityAsked"

    /// The extension's link goes to the window in front: put the workspace's Cursor window there
    /// first (Accessibility; the core tells which window shows the workspace). Without the
    /// permission, asks once, then the core's `open -a` does what it can. Returns whether a
    /// window came to the front.
    /// `bundleIdentifier`: the editor to look in, when not the workspace's own.
    @discardableResult
    func raiseEditorWindow(ofWorkspace id: Int64, bundleIdentifier: String? = nil) -> Bool {
        let bundle = bundleIdentifier ?? workspaces.first { $0.id == id }?.editorBundleIdentifier
        return raiseEditorWindow(bundleIdentifier: bundle) { core, windows in
            core.editorWindowForWorkspace(workspaceId: id, windows: windows)
        }
    }

    /// Same, for a session: its workspace's window, else a window open on its folder.
    @discardableResult
    func raiseEditorWindow(ofSession sessionId: String) -> Bool {
        let bundle = core?.sessionBundleIdentifier(sessionId: sessionId)
        return raiseEditorWindow(bundleIdentifier: bundle) { core, windows in
            core.editorWindowForSession(sessionId: sessionId, windows: windows)
        }
    }

    /// `bundleIdentifier`: the editor to look in; the default editor when unknown.
    private func raiseEditorWindow(
        bundleIdentifier: String?,
        choose: (MiradorCore, [EditorWindowInfo]) -> UInt32?
    ) -> Bool {
        guard let core else { return false }
        guard WindowRaiser.isTrusted else {
            if !UserDefaults.standard.bool(forKey: Self.accessibilityAskedKey) {
                UserDefaults.standard.set(true, forKey: Self.accessibilityAskedKey)
                WindowRaiser.requestTrust()
            }
            return false
        }
        let bundle = bundleIdentifier.flatMap { $0.isEmpty ? nil : $0 } ?? core.editorBundleIdentifier()
        return WindowRaiser.raiseEditorWindow(bundleIdentifier: bundle) { windows in
            choose(core, windows.map(\.info)).map(Int.init)
        }
    }

    /// Shows a problem found outside the core (a shortcut another app already holds).
    func report(_ problem: String) { lastError = problem }

    /// Runs a core call that waits (editor, files) away from the main thread.
    func background(_ call: @escaping @Sendable (MiradorCore) throws -> Void) async {
        guard let core else { return }
        let failure: String? = await Task.detached {
            do {
                try call(core)
                return nil
            } catch {
                return coreErrorMessage(error)
            }
        }.value
        lastError = failure
        refresh()
    }

    /// Runs a quick core call on the main thread and refreshes; extensions in other files use it.
    func send(_ call: (MiradorCore) throws -> Void) {
        guard let core else { return }
        do {
            try call(core)
            lastError = nil
        } catch {
            lastError = coreErrorMessage(error)
        }
        refresh()
    }
}

/// Receives the core's change notices, from any thread.
final class ChangeListener: CoreListener, @unchecked Sendable {
    private let onChange: @Sendable () -> Void

    init(_ onChange: @escaping @Sendable () -> Void) {
        self.onChange = onChange
    }

    func stateChanged() {
        onChange()
    }
}
