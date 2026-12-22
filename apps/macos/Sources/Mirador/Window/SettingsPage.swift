import AppKit
import MiradorCore
import SwiftUI

// MARK: - Model

/// What the settings page reads and calls. `AppModel` provides it (the keys and the cascade in
/// Settings/SettingsCoreAdapter.swift); the previews use samples. Every write follows a click,
/// and Claude Code's settings are written only after a confirmation.
@MainActor
protocol SettingsModel: AnyObject {
    /// nil until the core has started.
    var settings: SettingsView? { get }
    /// The nine swatches of « Couleur », the charter’s orange first.
    var swatches: [Swatch] { get }
    /// The « Monnaie » menu and the rate in use.
    var currency: CurrencyMenu { get }
    func updateSettings(_ settings: SettingsView)

    /// Reads `~/.claude/settings.json`.
    func claudeIntegration() -> IntegrationStatus?
    /// Writes `~/.claude/settings.json`, after a `.bak` copy.
    func connectClaudeCode(replaceNotifications: Bool, removeOtherApps: Bool)
    func disconnectClaudeCode()
    /// « Règles dans CLAUDE.md » : Mirador's rules in `~/.claude/CLAUDE.md` (STATUS.md, and
    /// the closing lines as an option), in the core's words. Reads the file.
    func statusRule() -> StatusRuleView?
    /// Writes `rules` in `~/.claude/CLAUDE.md` (a dated copy first). Only on a click. Returns
    /// the error to show, nil when written.
    func installClaudeRules(_ rules: [ClaudeRule]) -> String?
    /// Takes Mirador's `rules` out of `~/.claude/CLAUDE.md` (a dated copy first). Only on a
    /// click.
    func removeClaudeRules(_ rules: [ClaudeRule]) -> String?
    /// « Désinstaller Mirador » : what Mirador left in Claude Code's files. Reads them.
    func uninstallView() -> UninstallView?
    /// Takes it out (each file copied first) and the login item, after a confirmation. Returns
    /// the error to show, nil when done (the page then quits Mirador).
    func uninstall() -> String?
    /// Reads Claude Code's settings and every workspace's `.claude/settings.local.json`.
    func allowRules() -> [AllowRuleView]
    /// The same, read off the main thread (a few dozen files).
    func loadAllowRules() async -> [AllowRuleView]
    /// « Usage du forfait : relevé par la ligne d’état. », or why not. Reads the file.
    func claudeUsageLabel() -> String?
    func removeAllowRule(_ rule: AllowRuleView)
    /// Règles › « Ajouter »: where it can write, what a text would add, then the writing itself
    /// (after a copy of the file, only on a click). All off the main thread.
    var addRules: AddRulesActions? { get }

    /// Linear's connection, for Intégrations: the core's last reading, no network.
    var linearConnection: LinearKeyStatus? { get }
    /// One per Linear workspace whose key is saved, for Clés API.
    var linearConnections: [LinearConnectionView] { get }
    /// Forgets the key of one Linear workspace. Returns the error to show, nil when removed.
    func removeLinearKey(_ id: String) async -> String?
    /// Réglages › Clés API, in the core's words. Off the main thread: macOS may ask before the
    /// keychain answers.
    func apiKeys() async -> [ApiKeyView]
    /// Checked by the core with the key's service (network), then saved in the keychain, off
    /// the main thread. Returns the error to show, nil when saved.
    func saveApiKey(_ kind: ApiKeyKind, key: String) async -> String?
    /// Returns the error to show, nil when removed.
    func removeApiKey(_ kind: ApiKeyKind) async -> String?
    /// Asks macOS for the keychain again after a refusal (it may show its dialog), off the main
    /// thread.
    func retryApiKey(_ kind: ApiKeyKind) async
    /// OpenRouter's public list of models (network, off the main thread), asked for by a click.
    func openRouterModels() async -> OpenRouterList
    /// The most of them the settings keep.
    var openRouterLimit: Int { get }
    /// The editors of the VS Code family Mirador knows, installed first (reads the apps folders:
    /// off the main thread).
    func loadEditors() async -> [EditorView]
    /// Réglages › Outils d’IA: Claude Code and Codex, found on this Mac or not, then the tools to
    /// come (a few `stat` calls: off the main thread).
    func loadAiTools() async -> [AiToolView]
    /// The versions of those with a command line here, read again by `checkToolUpdates`.
    var toolVersions: [ToolVersionView] { get }
    func checkToolUpdates() async
    func updateTool(_ id: String)
    /// Réglages › Choix du projet, in the cascade's order (`PickerStepKind`).
    func pickerSteps() async -> [PickerStepView]
    func setPickerStep(_ step: PickerStepKind, enabled: Bool)

    /// Réglages › Workspaces › « Dossiers ponctuels », and the folder of « Sans workspace ».
    func oneOffSettings() -> OneOffSettingsView?
    /// « Retirer » : the folder's sessions go back to « Non classé ».
    func removeOneOffFolder(_ path: String)
    /// The folder of « Sans workspace »; nil goes back to the default one. Returns the error
    /// to show, nil when saved.
    func setScratchFolder(_ path: String?) -> String?
    /// « Réponse proposée » (Choix du projet), in the core's words: what is sent where with the
    /// keys saved. No network, no keychain.
    func replySuggestionSetting() async -> ReplySuggestionSettingView?
    /// Réglages › Dictée, in the core's words: the engines (and which can run with the keys
    /// saved), « Relecture par Haiku », the note on Superwhisper. No network, no keychain.
    func dictationSetting() async -> DictationSettingView?
    /// Réglages › Stockage: each place's size and what empties it. Walks folders (Claude Code's
    /// conversations weigh gigabytes): off the main thread. nil without a core.
    func storageReport() async -> StorageReport?
    /// « Vider » on the pasted images or the app's cache, after a confirmation. Returns the
    /// error to show, nil when emptied.
    func clearStorage(_ kind: StorageKind) async -> String?
}

extension AppModel: SettingsModel {}

extension SettingsModel {
    func statusRule() -> StatusRuleView? { nil }
    func installClaudeRules(_ rules: [ClaudeRule]) -> String? { nil }
    func removeClaudeRules(_ rules: [ClaudeRule]) -> String? { nil }
    func uninstallView() -> UninstallView? { nil }
    func uninstall() -> String? { nil }
    func oneOffSettings() -> OneOffSettingsView? { nil }
    func removeOneOffFolder(_ path: String) {}
    func setScratchFolder(_ path: String?) -> String? { nil }
    func loadAllowRules() async -> [AllowRuleView] { allowRules() }
    func claudeUsageLabel() -> String? { nil }
    var addRules: AddRulesActions? { nil }
    func retryApiKey(_ kind: ApiKeyKind) async {}
    var linearConnections: [LinearConnectionView] { [] }
    func removeLinearKey(_ id: String) async -> String? { nil }
    func openRouterModels() async -> OpenRouterList { OpenRouterList() }
    var openRouterLimit: Int { 12 }
    func loadEditors() async -> [EditorView] { [] }
    func loadAiTools() async -> [AiToolView] { [] }
    var toolVersions: [ToolVersionView] { [] }
    func checkToolUpdates() async {}
    func updateTool(_ id: String) {}
    func replySuggestionSetting() async -> ReplySuggestionSettingView? { nil }
    func dictationSetting() async -> DictationSettingView? { nil }
    func storageReport() async -> StorageReport? { nil }
    func clearStorage(_ kind: StorageKind) async -> String? { nil }
}

/// What a preview shows without running anything: a tab or a search, the core's answers, a
/// row lit up.
struct SettingsPreviewState {
    var tab: SettingsTab = .general
    var query = ""
    var selectedResult: Int?
    var keys: [ApiKeyView]?
    var steps: [PickerStepView]?
    var replySuggestion: ReplySuggestionSettingView?
    var dictation: DictationSettingView?
    var editors: [EditorView]?
    /// « Outils d’IA ».
    var aiTools: [AiToolView]?
    var toolVersions: [ToolVersionView]?
    var highlight: SettingsRowID?
    var keyErrors: [ApiKeyKind: String] = [:]
    /// « Clés API » : editors already open.
    var keyEditors: [ApiKeyKind: ApiKeyEditorPreview] = [:]
    /// « Dossiers ponctuels ».
    var oneOff: OneOffSettingsView?
    /// « Règles dans CLAUDE.md », their text unfolded or not.
    var statusRule: StatusRuleView?
    var showsRuleText = false
    /// Règles: « Ajouter » open.
    var addRules: AddRulesPreview?
    /// « Désinstaller Mirador » (Général).
    var uninstall: UninstallView?
    /// « Stockage », as measured.
    var storage: StorageReport?
}

// MARK: - Page

/// « Réglages » : a column with the search field (⌘F) and the eleven tabs, then the tab's panels
/// (« tour de contrôle »). Général, Encoche, Éditeurs, Choix du projet and Dictée write the
/// core's settings; Workspaces pins, hides or shows what detection found; Outils d’IA plugs
/// Mirador into Claude Code and shows Codex or not; Intégrations connects Linear; Clés API keeps
/// the keys in the keychain; Stockage says what takes room on the disk; Règles lists the
/// commands Claude Code no longer asks about.
struct SettingsPage: View {
    /// nil: only the workspaces (no core).
    let model: (any SettingsModel)?
    let workspaces: [WorkspaceView]
    /// « Masqués »: the hidden workspaces, by name.
    var setAside: [WorkspaceView] = []
    var isDetecting = false
    let onValidate: (Int64) -> Void
    let onIgnore: (Int64) -> Void
    let onRestore: (Int64) -> Void
    let onDetect: () -> Void
    var onSetPinned: (Int64, Bool) -> Void = { _, _ in }
    /// Previews only.
    var preview: SettingsPreviewState?

    var body: some View {
        SettingsContent(page: self, scrolls: true)
    }

    /// The page without its scroll view, for the previews.
    var pageBody: some View {
        SettingsContent(page: self, scrolls: false)
    }
}

/// The page itself: a view of its own, so its state works in the previews too (they call
/// `pageBody` outside of a view's body). The search field and the tabs stay put; the tab's
/// panels scroll beside them (below them in a narrow window).
private struct SettingsContent: View {
    let page: SettingsPage
    let scrolls: Bool

    private var model: (any SettingsModel)? { page.model }

    @State private var tab: SettingsTab
    @State private var query: String
    /// Moved with ↑ / ↓ in the results.
    @State private var selectedResult: Int?
    @FocusState private var isSearchFocused: Bool
    /// The row a result led to, lit up for a moment.
    @State private var highlight: SettingsRowID?
    @State private var jump: Jump?

    /// Read from files: on appear, after an action, and when Mirador comes back to the front
    /// (the user may have edited them meanwhile).
    @State private var integration: IntegrationStatus?
    @State private var usageLabel: String?
    /// « Règles dans CLAUDE.md » : read from `~/.claude/CLAUDE.md`.
    @State private var statusRule: StatusRuleView?
    @State private var statusRuleError: String?
    /// « Désinstaller Mirador » : what Mirador left in Claude Code's files.
    @State private var uninstallView: UninstallView?
    @State private var uninstallError: String?
    @State private var rules: [AllowRuleView]?
    /// Read from the core off the main thread (keychain, network), whenever the settings change.
    @State private var keys: [ApiKeyView]?
    @State private var editors: [EditorView]?
    @State private var aiTools: [AiToolView]?
    @State private var hasReadToolVersions = false
    @State private var steps: [PickerStepView]?
    /// « Dossiers ponctuels »: separate from the settings object, read on appear and after a
    /// change made here.
    @State private var oneOff: OneOffSettingsView?
    @State private var scratchError: String?
    @State private var replySuggestion: ReplySuggestionSettingView?
    @State private var dictation: DictationSettingView?
    /// « Stockage » : measured off the main thread when the tab shows, and after « Vider ».
    @State private var storage: StorageReport?
    @State private var isMeasuring = false
    @State private var storageError: String?
    @State private var removeOtherApps = true
    @State private var replaceNotifications = true
    @State private var confirmation: SettingsConfirmation?

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    init(page: SettingsPage, scrolls: Bool) {
        self.page = page
        self.scrolls = scrolls
        let preview = page.preview
        _tab = State(initialValue: preview?.tab ?? SettingsNavigation.storedTab)
        _query = State(initialValue: preview?.query ?? "")
        _selectedResult = State(initialValue: preview?.selectedResult)
        _keys = State(initialValue: preview?.keys)
        _statusRule = State(initialValue: preview?.statusRule)
        _uninstallView = State(initialValue: preview?.uninstall)
        _steps = State(initialValue: preview?.steps)
        _replySuggestion = State(initialValue: preview?.replySuggestion)
        _dictation = State(initialValue: preview?.dictation)
        _editors = State(initialValue: preview?.editors)
        _aiTools = State(initialValue: preview?.aiTools)
        _highlight = State(initialValue: preview?.highlight)
        _oneOff = State(initialValue: preview?.oneOff)
        _storage = State(initialValue: preview?.storage)
    }

    /// A request to scroll to a row and light it up (a new one each time, even for the same row).
    private struct Jump: Equatable {
        let id = UUID()
        let anchor: SettingsRowID
    }

    /// The page's width: the navigation goes above the content when narrow.
    @State private var width: CGFloat = 1000
    /// Below this, the tabs wrap in rows above the content.
    private static let sideNavigationMinimumWidth: CGFloat = 720
    /// The column of tabs, beside the panels.
    private static let navigationWidth: CGFloat = 200
    /// The panels' widest: wide windows are used, lines stay readable.
    private static let contentMaxWidth: CGFloat = 960
    private var isCompact: Bool { width < Self.sideNavigationMinimumWidth }

    var body: some View {
        ScrollViewReader { proxy in
            Group {
                if isCompact {
                    VStack(alignment: .leading, spacing: 0) {
                        navigation
                            .padding(.top, Theme.Space.s6)
                            .padding(.horizontal, Theme.Space.s6)
                        scrollingContent
                    }
                } else {
                    // The column of tabs and the panels, as one block: it grows with the window
                    // up to the panels' widest, then stays centered. The gap between them is in
                    // the scroll view (`content`): the panels' shadow fades there instead of
                    // being cut by its edge.
                    HStack(alignment: .top, spacing: 0) {
                        navigation
                            .frame(width: Self.navigationWidth)
                            .padding(.top, Theme.Space.s6)
                        scrollingContent
                    }
                    .padding(.leading, Theme.Space.s6)
                    .frame(maxWidth: Self.navigationWidth + Theme.Space.s8 + Self.contentMaxWidth + 2 * Theme.Space.s6)
                    .frame(maxWidth: .infinity, alignment: .top)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: scrolls ? .infinity : nil, alignment: .topLeading)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            .environment(\.settingsHighlight, highlight)
            .environment(\.drawsFieldsAsText, page.preview != nil)
            .onChange(of: jump) { _, jump in
                if let jump { reveal(jump.anchor, proxy: proxy) }
            }
        }
        .background { searchShortcut }
        .onAppear {
            reload()
            consumePendingHighlight()
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            reload()
        }
        .onReceive(NotificationCenter.default.publisher(for: SettingsNavigation.requested)) { _ in
            followNavigation()
        }
        .task(id: model?.settings) { await reloadCore() }
        .task(id: tab) {
            // The core reads the keychain, and learns from the cascade, in the background: read
            // again while these tabs show (memory only, no network).
            guard tab == .apiKeys || tab == .picker || tab == .dictation else { return }
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(2))
                await reloadCore()
            }
        }
        .onChange(of: tab) { _, tab in
            if page.preview == nil { SettingsNavigation.remember(tab) }
            if tab == .rules { reloadRules() }
        }
        .onChange(of: query) { selectedResult = nil }
        // « Langue » changed: the core's words read from files come again in the new language.
        .onChange(of: Localizer.shared.language) { reload() }
        .alert(
            confirmation?.title ?? "",
            isPresented: Binding(
                get: { confirmation != nil },
                set: { if !$0 { confirmation = nil } }
            ),
            presenting: confirmation
        ) { item in
            Button(item.action, role: item.isDestructive ? .destructive : nil) { perform(item) }
            Button(tr("Annuler"), role: .cancel) {}
        } message: { item in
            Text(item.message)
        }
    }

    // MARK: Navigation column

    /// The search field (⌘F) and the tabs: they stay put while the tab's lists scroll.
    private var navigation: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            SettingsSearchField(
                text: $query,
                isFocused: $isSearchFocused,
                onSubmit: openSelected,
                onMove: moveSelection
            )
            .frame(maxWidth: isCompact ? 320 : .infinity)
            SettingsTabList(selection: isSearching ? nil : tab, isCompact: isCompact, onSelect: select)
        }
    }

    /// ⌘F: the search field, while Réglages is on screen.
    private var searchShortcut: some View {
        Button(tr("Rechercher dans les réglages")) { isSearchFocused = true }
            .keyboardShortcut("f", modifiers: .command)
            .opacity(0)
            .frame(width: 0, height: 0)
            .accessibilityHidden(true)
    }

    // MARK: Content

    @ViewBuilder
    private var scrollingContent: some View {
        if scrolls {
            ScrollView {
                content
            }
            // A new scroll view per tab: each one opens at the top.
            .id(isSearching ? "search" : tab.rawValue)
            .scrollEdgeEffectStyle(.soft, for: .top)
            .scrollContentBackground(.hidden)
        } else {
            // The previews: each row at its own height, as in the scroll view.
            content
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s8) {
            if isSearching {
                SettingsSearchResults(results: orderedResults, selected: selectedID, onOpen: open)
            } else {
                tabContent
            }
        }
        .frame(maxWidth: Self.contentMaxWidth, alignment: .leading)
        .padding(.top, Theme.Space.s6)
        .padding(.leading, isCompact ? Theme.Space.s6 : Theme.Space.s8)
        .padding(.trailing, Theme.Space.s6)
        .padding(.bottom, 48)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private var tabContent: some View {
        if tab == .workspaces {
            WorkspacesTab(
                workspaces: page.workspaces,
                setAside: page.setAside,
                isDetecting: page.isDetecting,
                onIgnore: page.onIgnore,
                onRestore: page.onRestore,
                onDetect: page.onDetect,
                onSetPinned: page.onSetPinned,
                oneOff: oneOff,
                scratchError: scratchError,
                oneOffActions: OneOffSettingsActions(
                    remove: { path in
                        guard let model else { return }
                        withAnimation(.easeOut(duration: 0.2)) {
                            model.removeOneOffFolder(path)
                            oneOff = model.oneOffSettings()
                        }
                    },
                    setScratch: { path in
                        guard let model else { return }
                        scratchError = model.setScratchFolder(path)
                        oneOff = model.oneOffSettings()
                    }
                ),
                // The previews light a row without a search: its page is shown all the same.
                revealing: jump?.anchor ?? highlight,
                revealID: jump?.id
            )
        } else if let model, let settings = model.settings {
            let onChange: (SettingsView) -> Void = { model.updateSettings($0) }
            switch tab {
            case .general:
                GeneralTab(
                    settings: settings, swatches: model.swatches, currency: model.currency, onChange: onChange,
                    uninstall: uninstallView ?? model.uninstallView(),
                    uninstallError: uninstallError,
                    onUninstall: { confirmation = $0 }
                )
            case .notch:
                NotchTab(settings: settings, onChange: onChange)
            case .cursor:
                CursorTab(settings: settings, onChange: onChange, editors: editors)
                    .task { editors = await model.loadEditors() }
            case .aiTools:
                AiToolsTab(
                    tools: aiTools,
                    versions: page.preview?.toolVersions ?? model.toolVersions,
                    isReadingVersions: !hasReadToolVersions,
                    onUpdateTool: { model.updateTool($0) },
                    status: integration ?? model.claudeIntegration(),
                    usageLabel: usageLabel,
                    removeOtherApps: $removeOtherApps,
                    replaceNotifications: $replaceNotifications,
                    onConnect: { confirmation = $0 },
                    onDisconnect: { confirmation = $0 },
                    settings: settings,
                    onChange: onChange,
                    statusRule: statusRule ?? model.statusRule(),
                    statusRuleError: statusRuleError,
                    showsRuleText: page.preview?.showsRuleText ?? false,
                    onStatusRule: { confirmation = $0 }
                )
                .task {
                    // The previews hand their tools over; the app asks the core each time.
                    guard page.preview?.aiTools == nil else { return }
                    aiTools = await model.loadAiTools()
                    await model.checkToolUpdates()
                    hasReadToolVersions = true
                }
            case .integrations:
                IntegrationsTab(
                    linear: model.linearConnection,
                    onOpenLinearKey: { go(to: .apiKeys, highlight: .apiKey(.linear)) }
                )
            case .apiKeys:
                ApiKeysTab(
                    keys: keys,
                    settings: settings,
                    onChange: onChange,
                    openRouterLimit: model.openRouterLimit,
                    onLoadOpenRouter: { await model.openRouterModels() },
                    onSave: { kind, key in
                        let failure = await model.saveApiKey(kind, key: key)
                        await reloadCore()
                        return failure
                    },
                    onRemove: { kind in
                        let failure = await model.removeApiKey(kind)
                        await reloadCore()
                        return failure
                    },
                    onRetry: { kind in
                        await model.retryApiKey(kind)
                        await reloadCore()
                    },
                    linearConnections: model.linearConnections,
                    onRemoveLinear: { id in
                        let failure = await model.removeLinearKey(id)
                        await reloadCore()
                        return failure
                    },
                    previewErrors: page.preview?.keyErrors ?? [:],
                    previewEditors: page.preview?.keyEditors ?? [:]
                )
            case .picker:
                PickerTab(
                    steps: steps,
                    missingKeys: Set((keys ?? []).filter { !$0.saved }.map(\.kind)),
                    onToggle: { kind, isOn in model.setPickerStep(kind, enabled: isOn) },
                    onOpenKey: { go(to: .apiKeys, highlight: .apiKey($0)) }
                )
                ReplySuggestionSection(
                    setting: replySuggestion,
                    isOn: settings.suggestReplies,
                    onToggle: { isOn in
                        var next = settings
                        next.suggestReplies = isOn
                        onChange(next)
                    },
                    onOpenKeys: { go(to: .apiKeys, highlight: .apiKey(.typeSafe)) }
                )
            case .dictation:
                DictationTab(
                    setting: dictation,
                    settings: settings,
                    onChange: onChange,
                    onOpenKey: { go(to: .apiKeys, highlight: .apiKey($0)) }
                )
            case .storage:
                StorageTab(
                    report: storage,
                    isMeasuring: isMeasuring,
                    error: storageError,
                    settings: settings,
                    onChange: onChange,
                    onClear: { confirmation = .clearStorage($0) }
                )
                // Measured when the tab shows, and again when the history's period changes (its
                // purge line) or the language (its names and sizes are the core's words).
                .task(id: "\(settings.historyDays)|\(Localizer.shared.language)") { await reloadStorage() }
            case .rules:
                AllowRulesTab(
                    // The previews draw without `onAppear`: they read their samples here.
                    rules: rules ?? (page.preview != nil ? model.allowRules() : nil),
                    onRemove: { confirmation = .removeRule($0) },
                    adding: model.addRules,
                    onAdded: reloadRules,
                    addPreview: page.preview?.addRules
                )
            case .workspaces:
                EmptyView()
            }
        } else {
            SettingsPanel {
                SettingsPanelNote(text: tr("Les réglages s’affichent dès que le cœur de Mirador a démarré."))
            }
        }
    }

    // MARK: Search

    private var isSearching: Bool {
        !query.trimmingCharacters(in: .whitespaces).isEmpty
    }

    /// In the order they are shown: tab after tab.
    private var orderedResults: [SettingsEntry] {
        let entries = SettingsIndex.entries(
            keys: keys ?? [], steps: steps ?? [], replySuggestion: replySuggestion, dictation: dictation,
            storage: storage?.items ?? [],
            workspaces: page.workspaces, setAside: page.setAside, rules: rules ?? [],
            oneOffFolders: oneOff?.folders ?? [])
        return SettingsIndex.grouped(SettingsIndex.search(query, in: entries)).flatMap(\.entries)
    }

    private var selectedID: SettingsEntry.ID? {
        let results = orderedResults
        guard let selectedResult, results.indices.contains(selectedResult) else { return nil }
        return results[selectedResult].id
    }

    private func moveSelection(_ delta: Int) -> Bool {
        let count = orderedResults.count
        guard isSearching, count > 0 else { return false }
        let current = selectedResult ?? (delta > 0 ? -1 : 0)
        selectedResult = (current + delta + count) % count
        return true
    }

    /// ↩ : the chosen result, else the first.
    private func openSelected() {
        let results = orderedResults
        guard !results.isEmpty else { return }
        let index = selectedResult.flatMap { results.indices.contains($0) ? $0 : nil } ?? 0
        open(results[index])
    }

    private func open(_ entry: SettingsEntry) {
        go(to: entry.tab, highlight: entry.anchor)
    }

    // MARK: Navigation

    private func select(_ next: SettingsTab) {
        query = ""
        tab = next
    }

    private func go(to next: SettingsTab, highlight anchor: SettingsRowID?) {
        query = ""
        isSearchFocused = false
        tab = next
        if let anchor { jump = Jump(anchor: anchor) }
    }

    /// Once the tab is laid out: scroll the row to the middle, light it up, let it fade.
    private func reveal(_ anchor: SettingsRowID, proxy: ScrollViewProxy) {
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(80))
            withAnimation(reduceMotion ? nil : .easeInOut(duration: 0.3)) {
                proxy.scrollTo(anchor, anchor: .center)
            }
            highlight = anchor
            try? await Task.sleep(for: .seconds(1.6))
            if highlight == anchor { highlight = nil }
        }
    }

    /// Another page asked for a tab and a row (`SettingsNavigation.prepare`).
    private func consumePendingHighlight() {
        guard page.preview == nil, let anchor = SettingsNavigation.pendingHighlight else { return }
        SettingsNavigation.pendingHighlight = nil
        jump = Jump(anchor: anchor)
    }

    /// The same, asked while Réglages is already on screen (a menu item): its tab, then the row.
    private func followNavigation() {
        guard page.preview == nil, let anchor = SettingsNavigation.pendingHighlight else { return }
        SettingsNavigation.pendingHighlight = nil
        go(to: SettingsNavigation.storedTab, highlight: anchor)
    }

    // MARK: Reading

    private func reload() {
        guard let model else { return }
        if page.preview == nil { oneOff = model.oneOffSettings() }
        integration = model.claudeIntegration()
        usageLabel = model.claudeUsageLabel()
        if page.preview == nil {
            statusRule = model.statusRule()
            uninstallView = model.uninstallView()
        }
        reloadRules()
    }

    private func reloadRules() {
        guard let model, page.preview == nil else { return }
        Task { rules = await model.loadAllowRules() }
    }

    private func reloadCore() async {
        guard let model, page.preview == nil else { return }
        keys = await model.apiKeys()
        steps = await model.pickerSteps()
        replySuggestion = await model.replySuggestionSetting()
        dictation = await model.dictationSetting()
    }

    /// Walks folders in the core, off the main thread; the last sizes stay shown meanwhile.
    private func reloadStorage() async {
        guard let model, page.preview == nil else { return }
        isMeasuring = true
        defer { isMeasuring = false }
        if let report = await model.storageReport() { storage = report }
    }

    /// « Vider », confirmed: the core empties the images, WebKit its cache; then measured again.
    private func clearStorage(_ kind: StorageKind) {
        guard let model else { return }
        Task {
            storageError = await model.clearStorage(kind)
            await reloadStorage()
        }
    }

    private func perform(_ item: SettingsConfirmation) {
        guard let model else { return }
        switch item {
        case .connect(let options):
            model.connectClaudeCode(
                replaceNotifications: options.replaceNotifications,
                removeOtherApps: options.removeOtherApps)
        case .disconnect:
            model.disconnectClaudeCode()
        case .removeRule(let rule):
            // Gone from the list at once; the files are read again just after.
            withAnimation(.easeOut(duration: 0.2)) { rules?.removeAll { $0 == rule } }
            model.removeAllowRule(rule)
        case .installClaudeRule(let rule, _, _):
            statusRuleError = model.installClaudeRules([rule])
        case .removeClaudeRule(let rule, _):
            statusRuleError = model.removeClaudeRules([rule])
        case .uninstall:
            uninstallError = model.uninstall()
            // Done: nothing of Mirador's is left in Claude Code, Mirador goes too.
            if uninstallError == nil, page.preview == nil {
                NSApp.terminate(nil)
                return
            }
        case .clearStorage(let item):
            clearStorage(item.kind)
        }
        reload()
    }
}

// MARK: - Confirmations

/// What asks before writing Claude Code's settings, or before emptying a place of « Stockage ».
enum SettingsConfirmation {
    struct ConnectOptions {
        var isUpdate: Bool
        var settingsPath: String
        /// Other notch apps whose hooks go.
        var removing: [String]
        var replaceNotifications: Bool
        var removeOtherApps: Bool
    }

    case connect(ConnectOptions)
    case disconnect(settingsPath: String)
    case removeRule(AllowRuleView)
    /// « Ajouter à CLAUDE.md » or « Mettre à jour » (`isUpdate`), for one rule.
    case installClaudeRule(ClaudeRule, path: String, isUpdate: Bool)
    case removeClaudeRule(ClaudeRule, path: String)
    /// « Désinstaller Mirador » : what goes, then Mirador quits.
    case uninstall(UninstallView)
    /// « Vider » on the pasted images or the app's cache.
    case clearStorage(StorageItemView)

    var title: String {
        switch self {
        case .connect(let options):
            options.isUpdate ? tr("Mettre à jour la connexion ?") : tr("Connecter Claude Code ?")
        case .disconnect: tr("Déconnecter Claude Code ?")
        case .removeRule: tr("Retirer cette règle ?")
        case .installClaudeRule(.statusFile, _, let isUpdate):
            isUpdate ? tr("Mettre à jour la règle de STATUS.md ?") : tr("Ajouter la règle de STATUS.md ?")
        case .installClaudeRule(.closingLines, _, let isUpdate):
            isUpdate ? tr("Mettre à jour les lignes de fin ?") : tr("Ajouter les lignes de fin ?")
        case .removeClaudeRule(.statusFile, _): tr("Retirer la règle de STATUS.md ?")
        case .removeClaudeRule(.closingLines, _): tr("Retirer les lignes de fin ?")
        case .uninstall: tr("Désinstaller Mirador ?")
        case .clearStorage(let item):
            item.kind == .cache ? tr("Vider le cache de l’app ?") : tr("Vider les images du chat ?")
        }
    }

    var action: String {
        switch self {
        case .connect(let options): options.isUpdate ? tr("Mettre à jour") : tr("Connecter")
        case .disconnect: tr("Déconnecter")
        case .removeRule: tr("Retirer")
        case .installClaudeRule(_, _, let isUpdate): isUpdate ? tr("Mettre à jour") : tr("Ajouter")
        case .removeClaudeRule: tr("Retirer")
        case .uninstall: tr("Retirer et quitter")
        case .clearStorage: tr("Vider")
        }
    }

    var isDestructive: Bool {
        switch self {
        case .connect, .installClaudeRule: false
        case .disconnect, .removeRule, .removeClaudeRule, .uninstall, .clearStorage: true
        }
    }

    var message: String {
        switch self {
        case .connect(let options):
            var lines = [
                tr("Mirador copie \(options.settingsPath) en settings.json.bak, puis y écrit ses hooks et sa ligne d’état : Claude Code lui enverra ses demandes d’autorisation, ses questions et l’usage du forfait. Une ligne d’état déjà en place continue de s’afficher.")
            ]
            if !options.removing.isEmpty {
                lines.append(tr("Les hooks de \(options.removing.joined(separator: ", ")) seront retirés."))
            }
            if options.replaceNotifications {
                lines.append(tr("Le hook de notification actuel sera remplacé par celui de Mirador."))
            }
            return lines.joined(separator: " ")
        case .disconnect(let path):
            return tr("Mirador copie \(path) en settings.json.bak, puis en retire ses hooks et sa ligne d’état (l’ancienne revient). Les demandes ne passeront plus par l’encoche.")
        case .removeRule(let rule):
            let file = (rule.file as NSString).lastPathComponent
            return tr("Claude Code redemandera l’autorisation avant \(rule.rule) (\(rule.scopeLabel)). Mirador copie d’abord \(file) en \(file).bak.")
        case .installClaudeRule(.statusFile, let path, let isUpdate):
            return isUpdate
                ? tr("Mirador copie \(path) en CLAUDE.md.bak.<date>, puis y remplace son bloc par le texte affiché. Le reste du fichier ne change pas. Les prochaines sessions de Claude Code tiendront STATUS.md et sa section « En cours ».")
                : tr("Mirador copie \(path) en CLAUDE.md.bak.<date>, puis ajoute à la fin le texte affiché. Le reste du fichier ne change pas. Les prochaines sessions de Claude Code tiendront STATUS.md et sa section « En cours ».")
        case .installClaudeRule(.closingLines, let path, let isUpdate):
            return isUpdate
                ? tr("Mirador copie \(path) en CLAUDE.md.bak.<date>, puis y remplace son bloc des lignes de fin par le texte affiché. Le reste du fichier ne change pas.")
                : tr("Mirador copie \(path) en CLAUDE.md.bak.<date>, puis ajoute à la fin le texte affiché. Le reste du fichier ne change pas. Les prochaines sessions de Claude Code finiront leurs réponses par « Fait — À valider — Suite ».")
        case .removeClaudeRule(.statusFile, let path):
            return tr("Mirador copie \(path) en CLAUDE.md.bak.<date>, puis en retire son bloc, et rien d’autre. Claude ne tiendra plus STATUS.md à la demande de Mirador.")
        case .removeClaudeRule(.closingLines, let path):
            return tr("Mirador copie \(path) en CLAUDE.md.bak.<date>, puis en retire son bloc des lignes de fin, et rien d’autre. Claude ne finira plus ses réponses par ces lignes à la demande de Mirador.")
        case .uninstall(let view):
            let head = view.items.isEmpty
                ? tr("Rien de Mirador ne reste dans les fichiers de Claude Code : Mirador quitte, simplement.")
                : ([tr("Mirador retire, puis quitte :")] + view.items.map { "• \($0)" }).joined(separator: "\n")
            return head + "\n\n" + view.note
        case .clearStorage(let item):
            return item.kind == .cache
                ? tr("Les pages et images déjà affichées (\(item.size)) sont effacées ; elles se rechargent à la prochaine visite. La connexion à Linear est gardée.")
                : tr("Mirador efface les copies qu’il garde pour afficher les images dans le chat (\(item.size)). Les conversations de Claude Code gardent leurs images.")
        }
    }
}
