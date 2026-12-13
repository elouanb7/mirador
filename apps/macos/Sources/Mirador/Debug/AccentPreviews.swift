import AppKit
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « Couleur d’accent du Mac » chosen in Réglages › Général: the multicolor disc ringed and
    /// named, the page in the colors the core derives from a Mac's accent. Then the window, the
    /// chat and the notch with that accent: the Mac's blue (« Multicolore »), its pink, and
    /// Graphite, where « En attente » keeps the charter's orange and « En cours » turns gray.
    @MainActor
    static func renderAccentPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let model = AccentSettingsModel()
        guard let settings = model.settings else { return }
        for accent in MacAccent.samples {
            accent.apply(to: settings)
            // The Mac's blue is « Multicolore », the default: its pictures carry no accent name.
            let name = accent.name.isEmpty ? "system-accent" : "system-accent-\(accent.name)"

            try write("window-settings-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, selection: .settings, title: "Réglages", height: 1000) {
                    SettingsPage(
                        model: model,
                        workspaces: [],
                        onValidate: { _ in },
                        onIgnore: { _ in },
                        onRestore: { _ in },
                        onDetect: {},
                        preview: SettingsPreviewState(tab: .general)
                    )
                    .pageBody
                }
            }
            guard !accent.name.isEmpty else { continue }

            // The window: « En attente » and its Autoriser, « En cours », the selection.
            try write("window-overview-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble") {
                    OverviewView(
                        pending: data.snapshot.pending,
                        pendingLabel: data.snapshot.pendingLabel,
                        workspaces: data.workspaces,
                        sessions: data.snapshot.sessions,
                        now: WindowSample.now,
                        onRequest: { _, _ in },
                        onOpenWorkspace: { _ in },
                        onDetect: {}
                    )
                    .pageBody
                }
            }

            // The chat: a conversation at work, a permission answered there.
            try write("window-chat-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, panel: accentChat(data: data))
            }

            // The notch is black in both themes: once.
            if scheme == .light {
                try write("notch-\(name).png", scheme: .dark, to: directory) {
                    accentNotch()
                }
            }
        }
        // Back to the charter for the previews that follow.
        var plain = settings
        plain.followSystemAccent = false
        ThemeState.shared.apply(settings: plain, light: nil, dark: nil)
    }

    /// The portal's conversation at work, its permission waiting under the thread.
    @MainActor
    private static func accentChat(data: WindowSample) -> ChatPanel {
        let now = WindowSample.now
        var conversations = ChatSamples.conversations(now: now)
        conversations[0].state = .running
        conversations[0].stateLabel = "En cours"
        let portal = conversations[0]
        let requests = data.snapshot.pending.filter { $0.kind == .permission }.prefix(1).map { request in
            var request = request
            request.sessionId = portal.sessionId
            return request
        }
        return ChatPanel(
            conversations: conversations,
            hasLoadedConversations: true,
            selection: .session(portal.sessionId),
            selected: portal,
            launched: nil,
            messages: ChatSamples.messages(now: now),
            isLoadingMessages: false,
            usage: ChatSamples.usage(now: now),
            usageMissing: nil,
            modelLabel: "Opus 5.5 · effort très élevé",
            tokens: data.snapshot.sessions.first?.tokens,
            opensIn: "Cursor",
            launchEditor: "Cursor",
            now: now,
            composer: .followUp(isSending: false, outcome: nil),
            draft: .constant(""),
            focusRequest: 0,
            actions: ChatActions(),
            links: ChatToolSamples.links(now: now),
            tools: ChatComposerTools(info: ChatToolSamples.info(newSession: false)),
            requests: requests,
            replySuggestion: nil
        )
    }

    /// The notch open on two requests, sessions at work below them.
    @MainActor
    private static func accentNotch() -> some View {
        let geometry = NotchGeometry(hardwareNotchWidth: 185, notchHeight: 32)
        return NotchView(
            pendingLabel: "2 demandes",
            requests: [NotchPreviews.Sample.permission, NotchPreviews.Sample.question],
            runningCount: 3,
            geometry: geometry,
            isExpanded: true,
            sessions: NotchPreviews.Sample.sessions,
            fixedNow: NotchPreviews.Sample.now,
            availableHeight: 900,
            onAction: { _ in }
        )
        .fixedSize()
        .padding(.bottom, 60)
        .frame(width: 760, alignment: .top)
        .background(alignment: .top) {
            ZStack(alignment: .top) {
                Color(red: 0x0b / 255, green: 0x0b / 255, blue: 0x0d / 255)
                Color.white.opacity(0.07).frame(height: geometry.notchHeight)
            }
        }
    }
}

/// An accent of the Mac, as `SystemAccent` resolves it (sRGB, light appearance), and what the
/// core derives from it: `ffi/src/system_accent.rs`, the same functions `MiradorCore` uses.
private struct MacAccent {
    /// In the pictures' names; empty for « Multicolore ».
    let name: String
    let hex: String

    static let samples = [
        MacAccent(name: "", hex: "#007aff"),
        MacAccent(name: "pink", hex: "#f74f9e"),
        MacAccent(name: "graphite", hex: "#8c8c8c"),
    ]

    @MainActor
    func apply(to settings: SettingsView) {
        ThemeState.shared.apply(
            settings: settings,
            light: systemAccentSignalPalette(systemAccent: hex, dark: false),
            dark: systemAccentSignalPalette(systemAccent: hex, dark: true),
            accentLight: systemAccentRunPalette(systemAccent: hex, dark: false),
            accentDark: systemAccentRunPalette(systemAccent: hex, dark: true))
    }
}

/// The settings behind the page, « Couleur d’accent du Mac » chosen (a swatch waits aside);
/// nothing is written.
@MainActor
private final class AccentSettingsModel: SettingsModel {
    var settings: SettingsView? = SettingsView(
        appearance: .auto,
        notchAppearance: .dark,
        signalColor: "#9a5bd0",
        followSystemAccent: true,
        allowButtonStyle: .color,
        notchOpenOnHover: true,
        notchHoverDelayMs: 400,
        notchSound: true,
        notchCards: 3,
        globalShortcut: "⌃⌥Space",
        editor: "cursor",
        historyDays: 30,
        launchAtLogin: true,
        showInDock: true,
        showInMenuBar: true,
        fallbackPicker: .off,
        ollamaModel: "llama3.2:3b",
        dictationEngine: .apple
    )
    let swatches = signalSwatches()
    let currency = currencyMenu()

    func updateSettings(_ settings: SettingsView) { self.settings = settings }
    func claudeIntegration() -> IntegrationStatus? { nil }
    func connectClaudeCode(replaceNotifications: Bool, removeOtherApps: Bool) {}
    func disconnectClaudeCode() {}
    func allowRules() -> [AllowRuleView] { [] }
    func removeAllowRule(_ rule: AllowRuleView) {}

    var linearConnection: LinearKeyStatus? { LinearSamples.keyPresent }
    var linearConnections: [LinearConnectionView] { LinearSamples.connections }
    func apiKeys() async -> [ApiKeyView] { SettingsSamples.keys }
    func saveApiKey(_ kind: ApiKeyKind, key: String) async -> String? { nil }
    func removeApiKey(_ kind: ApiKeyKind) async -> String? { nil }
    func pickerSteps() async -> [PickerStepView] { SettingsSamples.steps }
    func setPickerStep(_ step: PickerStepKind, enabled: Bool) {}
}
