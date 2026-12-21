import MiradorCore
import SwiftUI

/// The permission modes: « Autorisations » in « Lancer »'s list, the line under the field, the
/// list of a session running in Mirador, and « Accès complet » beside the titles.
extension WindowPreviews {
    @MainActor
    static func renderPermissionModePreviews(
        data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL
    ) throws {
        let now = WindowSample.now
        let modes = PermissionModeSamples.options
        var pick = ChatProjectPick(
            choices: Array(data.choices.prefix(3)),
            all: data.workspaces.map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) },
            selected: data.choices[0].id, isPicked: false, isSearching: false, hasQuery: true, isLaunching: false)
        pick.editors = ChatLaunchSamples.editors
        pick.folder = ChatFolderPick(sources: [IsolationSamples.source])
        pick.modes = modes
        var supervised = pick
        supervised.mode = .supervised
        var inCopy = pick
        inCopy.mode = .fullAccess
        inCopy.folder = ChatFolderPick(
            sources: [IsolationSamples.source], choice: ChatFolderChoice(isIsolated: true),
            settings: [IsolationSamples.source.repository: IsolationSamples.settings],
            defaultReason: "Avec l’accès complet, la tâche part dans une copie.")
        var inProject = pick
        inProject.mode = .fullAccess
        var turnedOff = pick
        turnedOff.modes[4].unavailable = "désactivé par les réglages de Claude Code"

        try write("modes-launch-menu-\(suffix).png", scheme: scheme, to: directory) {
            HStack(alignment: .top, spacing: Theme.Space.s4) {
                ForEach(Array([pick, inCopy, turnedOff].enumerated()), id: \.offset) { _, menu in
                    ChatLaunchMenu(
                        place: .mirador, pick: menu, onChooseMirador: {}, onChooseEditor: { _ in },
                        onChooseFolder: { _ in })
                        .background(Palette.panel)
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
            }
            .padding(Theme.Space.s4)
            .background(Palette.paper)
        }

        let draft = "Ajoute l’export PDF des tournées"
        for (name, launch) in [("supervised", supervised), ("full-copy", inCopy), ("full-project", inProject)] {
            let panel = ChatPanel(
                conversations: ChatSamples.conversations(now: now), hasLoadedConversations: true,
                selection: .new, selected: nil, launched: nil, messages: [], isLoadingMessages: false,
                usage: ChatSamples.usage(now: now), usageMissing: nil, modelLabel: "Opus 5.5", tokens: nil,
                opensIn: "Cursor", launchEditor: "Cursor", now: now,
                composer: .newConversation(launch), draft: .constant(draft), focusRequest: 0, actions: ChatActions(),
                tools: ChatComposerTools(info: ChatToolSamples.info(newSession: true)))
            try write("modes-launch-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, draft: draft, panel: panel)
            }
        }

        // Running in Mirador in full access, then in Auto; an editor's conversation in Supervisé.
        var conversations = ChatSamples.conversations(now: now)
        guard let edited = conversations.firstIndex(where: { $0.inEditor }) else { return }
        for (name, mode, label, isHosted) in [
            ("full", PermissionModeKind.fullAccess, "Accès complet", true),
            ("auto", .auto, "Auto", true),
            ("editor", .supervised, "Supervisé", false),
        ] {
            conversations[edited].hosted = isHosted
            conversations[edited].launchedInMirador = isHosted
            conversations[edited].state = .idle
            conversations[edited].mode = mode
            conversations[edited].modeLabel = label
            let selected = conversations[edited]
            let composer: ChatComposerMode = isHosted
                ? .hosted(ChatHostedState(view: PermissionModeSamples.hosted))
                : .followUp(isSending: false, outcome: nil)
            let panel = ChatPanel(
                conversations: conversations, hasLoadedConversations: true,
                selection: .session(selected.sessionId), selected: selected, launched: nil,
                messages: Array(ChatSamples.messages(now: now).prefix(2)), isLoadingMessages: false,
                usage: ChatSamples.usage(now: now), modelLabel: "Opus 5.5 · effort très élevé",
                opensIn: "Cursor", launchEditor: "Cursor", now: now, composer: composer,
                draft: .constant(""), focusRequest: 0, actions: ChatActions(), permissionModes: modes)
            try write("modes-session-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, panel: panel)
            }
        }

        // A question of a session in full access, in the notch then in the window.
        var request = WindowSample.editorPrompt
        request.fullAccess = true
        try write("modes-request-\(suffix).png", scheme: scheme, to: directory) {
            VStack(spacing: Theme.Space.s4) {
                RequestCard(request: request, now: now)
                    .frame(width: 560)
                WindowRequestCard(request: request, client: nil, now: now, onAction: { _ in })
                    .frame(width: 760)
            }
            .padding(Theme.Space.s4)
            .background(Palette.paper)
        }
    }
}

/// The core's words (core/src/permission_modes.rs).
@MainActor
enum PermissionModeSamples {
    static let options: [PermissionModeOption] = [
        PermissionModeOption(
            mode: nil, label: "Réglage de Claude Code (Auto)", detail: "comme dans un terminal", unavailable: nil),
        PermissionModeOption(
            mode: .supervised, label: "Supervisé",
            detail: "demande avant de modifier un fichier ou de lancer une commande", unavailable: nil),
        PermissionModeOption(
            mode: .acceptEdits, label: "Modifications acceptées",
            detail: "les fichiers changent sans demander, les commandes demandent", unavailable: nil),
        PermissionModeOption(
            mode: .auto, label: "Auto", detail: "Claude Code juge chaque action et demande pour les risquées",
            unavailable: nil),
        PermissionModeOption(
            mode: .fullAccess, label: "Accès complet", detail: "rien n’est demandé", unavailable: nil),
    ]

    static let hosted = HostedSessionView(
        sessionId: "s1", running: true, statusLabel: "Lancée dans Mirador, continue quand Mirador quitte",
        dialog: nil, screenTail: [], editorName: "Cursor", startedAt: WindowSample.now - 20 * WindowSample.minute)
}
