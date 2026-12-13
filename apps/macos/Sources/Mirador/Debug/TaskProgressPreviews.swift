import Foundation
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « En cours » of a STATUS.md (TaskProgress.swift): a workspace's page where two sessions
    /// write their own section of the same file (each with its session's name), a page with
    /// three folders (two STATUS.md: the newest open with its task, the other folded), « Vue
    /// d’ensemble » with the compact gauges and « +1 », a session's chat header with its own
    /// task only and the bubble of its steps; then « Suivi des tâches dans STATUS.md » as a step
    /// of the first launch.
    @MainActor
    static func renderTaskProgressPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let portal = TaskSamples.portal(data.workspaces[0], now: now)
        let portalFolders = TaskSamples.portalFolders(data.workspaces[0], now: now)
        let workspaces = TaskSamples.workspaces(data.workspaces, now: now)

        // Two sessions in the same repository: « Scope studio OIDC » (s1) and « Refresh token
        // vitrine » (s2), each its section; a third written by hand, without a session.
        try write("task-workspace-two-sessions-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, workspaces: workspaces, selection: .workspace(portal.id), title: portal.name, height: 1900) {
                WorkspacePage(
                    workspace: portal,
                    requests: data.requests(inWorkspace: portal.id),
                    sessions: data.sessions(inWorkspace: portal.id),
                    workspaces: workspaces,
                    now: now,
                    onRequest: { _, _ in },
                    onOpenSession: { _ in },
                    onNewSession: {}
                )
                .pageBody
            }
        }

        try write("task-workspace-folders-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, workspaces: workspaces, selection: .workspace(portalFolders.id), title: portalFolders.name, height: 1560) {
                WorkspacePage(
                    workspace: portalFolders,
                    requests: data.requests(inWorkspace: portalFolders.id),
                    sessions: data.sessions(inWorkspace: portalFolders.id),
                    workspaces: workspaces,
                    now: now,
                    onRequest: { _, _ in },
                    onOpenSession: { _ in },
                    onNewSession: {}
                )
                .pageBody
            }
        }

        try write("task-overview-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, workspaces: workspaces, selection: .overview, title: "Vue d’ensemble", height: 1500) {
                OverviewView(
                    pending: data.snapshot.pending,
                    pendingLabel: data.snapshot.pendingLabel,
                    workspaces: workspaces,
                    sessions: data.snapshot.sessions,
                    now: now,
                    onRequest: { _, _ in },
                    onOpenWorkspace: { _ in },
                    onDetect: {}
                )
                .pageBody
            }
        }

        // The bubble a click on the portal's gauge opens in « Vue d’ensemble »: its three
        // tasks, the newest first.
        if let first = workspaces.first(where: { $0.id == portal.id }) {
            try write("task-overview-steps-\(suffix).png", scheme: scheme, to: directory) {
                TaskProgressDetail(tasks: first.overviewTasks)
                    .background(Palette.overlay)
                    .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
                    .padding(24)
                    .background(Palette.paper)
            }
        }

        // The conversation of session s2: its own section (« Refresh token vitrine »), not s1's,
        // though both work in the same folder; the core chooses.
        let conversations = ChatSamples.conversations(now: now)
        let base = conversations[0]
        let selected = ChatSamples.conversation(
            "s2", 1, "Portail client", "Refresh token de la vitrine", .running, "En cours",
            last: "Tests du refresh token en cours.", at: now - 3 * WindowSample.minute,
            folder: base.folder)
        let tasks = portal.sessionTasks(sessionId: selected.sessionId, cwd: selected.folder)
        let panel = ChatPanel(
            conversations: [selected] + conversations,
            hasLoadedConversations: true,
            selection: .session(selected.sessionId),
            selected: selected,
            launched: nil,
            messages: ChatSamples.messages(now: now),
            isLoadingMessages: false,
            usage: ChatSamples.usage(now: now),
            modelLabel: "Opus 5.5 · effort très élevé",
            tokens: data.snapshot.sessions.first?.tokens,
            tasks: tasks,
            opensIn: "Cursor",
            launchEditor: "Cursor",
            now: now,
            composer: .followUp(isSending: false, outcome: nil),
            draft: .constant(""),
            focusRequest: 0,
            actions: ChatActions(),
            tools: ChatComposerTools(info: ChatToolSamples.info(newSession: false))
        )
        try write("task-chat-session-\(suffix).png", scheme: scheme, to: directory) {
            ChatPreviewWindow(data: data, width: 1180, height: 820, panel: panel)
        }
        // The bubble a click on the header's gauge opens.
        if !tasks.isEmpty {
            try write("task-chat-steps-\(suffix).png", scheme: scheme, to: directory) {
                TaskProgressDetail(tasks: tasks)
                    .background(Palette.overlay)
                    .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
                    .padding(24)
                    .background(Palette.paper)
            }
        }

        // The first launch with its step « Suivi des tâches dans STATUS.md », the text unfolded.
        try write("setup-status-rule-\(suffix).png", scheme: scheme, to: directory) {
            SetupSheet(
                settings: setupSettings,
                loadEditors: { [] },
                onDone: { _ in },
                onConnect: { _ in },
                previewEditors: sampleEditors,
                previewStatusRule: StatusRuleSamples.missing,
                previewShowsRuleText: true
            )
        }
        // The STATUS.md rule already there: the box of the closing lines, and its own button.
        try write("setup-status-rule-closing-\(suffix).png", scheme: scheme, to: directory) {
            SetupSheet(
                settings: setupSettings,
                loadEditors: { [] },
                onDone: { _ in },
                onConnect: { _ in },
                previewEditors: sampleEditors,
                previewStatusRule: StatusRuleSamples.statusOnly,
                previewShowsRuleText: true
            )
        }
        // The same once added: « Déjà en place », nothing more to click.
        try write("setup-status-rule-added-\(suffix).png", scheme: scheme, to: directory) {
            SetupSheet(
                settings: setupSettings,
                loadEditors: { [] },
                onDone: { _ in },
                onConnect: { _ in },
                previewEditors: sampleEditors,
                previewStatusRule: StatusRuleSamples.added
            )
        }
    }
}

/// « Suivi des tâches dans STATUS.md » in the core's words, read from sample files in a
/// temporary folder (never `~/.claude`).
enum StatusRuleSamples {
    private static let folder: URL = {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("mirador-previews-status-rule-\(ProcessInfo.processInfo.processIdentifier)")
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }()

    private static func read(_ name: String, text: String?) -> StatusRuleView {
        let file = folder.appendingPathComponent(name)
        if let text {
            try? text.write(to: file, atomically: true, encoding: .utf8)
        } else {
            try? FileManager.default.removeItem(at: file)
        }
        var view = statusRuleAt(path: file.path)
        // Shown as the app shows the real file.
        view.path = "~/.claude/CLAUDE.md"
        return view
    }

    /// No CLAUDE.md yet: « Ajouter à CLAUDE.md ».
    static let missing = read("missing.md", text: nil)
    /// A rule of the user's own about STATUS.md and « En cours ».
    static let personal = read("personal.md", text: """
        À la fin de chaque tâche, mets à jour STATUS.md à la racine du repo.
        Pour une tâche en plusieurs étapes, écris ses étapes sous « ## En cours : <tâche> ».
        """)
    /// Mirador's blocks in place, the closing lines too.
    static let added: StatusRuleView = {
        let text = "Répondre en français.\n\n" + missing.ruleText + "\n\n" + missing.closingLines.ruleText + "\n"
        return read("added.md", text: text)
    }()
    /// The STATUS.md rule in place, the closing lines not yet.
    static let statusOnly: StatusRuleView = {
        let text = "Répondre en français.\n\n" + missing.ruleText + "\n"
        return read("status-only.md", text: text)
    }()
}

/// « En cours » in the core's words, on the window previews' sample workspaces.
@MainActor
enum TaskSamples {
    static func task(
        _ title: String, _ steps: [(String, Bool)], folder: String? = nil, session: (String, String)? = nil
    ) -> TaskProgressView {
        let done = steps.filter(\.1).count
        let stepsLabel = done < 2 ? "\(done) étape faite sur \(steps.count)" : "\(done) étapes faites sur \(steps.count)"
        let summary = [folder, title, stepsLabel].compactMap { $0 }.joined(separator: " · ")
        return TaskProgressView(
            title: title,
            steps: steps.map { TaskStepView(text: $0.0, done: $0.1) },
            doneCount: UInt32(done),
            totalCount: UInt32(steps.count),
            progressLabel: "\(done)/\(steps.count)",
            summaryLabel: summary,
            sessionId: session?.0,
            sessionName: session?.1
        )
    }

    static let studioSteps: [(String, Bool)] = [
        ("Migration 014 : table des scopes", true),
        ("Scope `studio:read` dans le fournisseur OIDC", true),
        ("`GET /orders` protégé par le scope", true),
        ("Migration 014 sur la base de dev", false),
        ("Tests e2e du studio", false),
        ("Page de connexion du studio", false),
        ("PR et notes de version", false),
    ]

    static let refreshSteps: [(String, Bool)] = [
        ("Durée du refresh token dans la config", true),
        ("Renouvellement silencieux côté vitrine", false),
        ("Tests du refresh token", false),
    ]

    /// The portal, one STATUS.md: two sessions each write their own section (s1 then s2, under
    /// it), and one section was written by hand.
    static func portal(_ base: WorkspaceView, now: Int64) -> WorkspaceView {
        var workspace = base
        guard var status = base.projectStatus else { return base }
        status.tasks = [
            task("Scope studio OIDC", studioSteps, session: ("s1", "Scope studio OIDC")),
            task("Refresh token vitrine", refreshSteps, session: ("s2", "Refresh token vitrine")),
            task("Relire les textes de la page d’accueil", [("Mentions légales", false)]),
        ]
        status.updatedAt = now - 4 * WindowSample.minute
        workspace.projectStatus = status
        workspace.taskProgress = status.tasks[1]
        workspace.tasksInProgress = [status.tasks[1], status.tasks[0], status.tasks[2]]
        workspace.otherTaskCount = 2
        workspace.otherTasksLabel = "+ 2 autres tâches en cours"
        workspace.folderStatuses = [FolderStatusView(
            name: "portail", folder: base.folders.first ?? "~/Code/atelier/portail", status: status,
            countsLabel: "2 à valider", tasksLabel: "3 tâches en cours")]
        return workspace
    }

    /// The portal with three folders: « studio » written last, with its task; « portail »
    /// earlier, with what waits for validation and a blocker; « vitrine » without STATUS.md.
    static func portalFolders(_ base: WorkspaceView, now: Int64) -> WorkspaceView {
        var workspace = base
        workspace.folders = ["~/Code/atelier/portail", "~/Code/atelier/studio", "~/Code/atelier/vitrine"]
        workspace.foldersLabel = "portail · studio · vitrine"
        let studio = ProjectStatusView(
            done: ["Fournisseur OIDC du studio configuré en dev."],
            toValidate: [],
            next: ["Brancher la vitrine sur le portail."],
            blockers: [],
            updatedAt: now - 3 * WindowSample.minute,
            tasks: [task("Scope studio OIDC", studioSteps, folder: "studio", session: ("s1", "Scope studio OIDC"))]
        )
        let portail = ProjectStatusView(
            done: ["Refresh token OIDC corrigé pour le studio."],
            toValidate: ["PR #42 : nouveau scope « studio », à tester en staging.", "Migration 014 sur la base de dev."],
            next: ["Écrire les tests e2e du portail."],
            blockers: ["Accès au serveur de recette."],
            updatedAt: now - 2 * 60 * WindowSample.minute
        )
        workspace.folderStatuses = [
            FolderStatusView(name: "studio", folder: "~/Code/atelier/studio", status: studio, countsLabel: "", tasksLabel: nil),
            FolderStatusView(name: "portail", folder: "~/Code/atelier/portail", status: portail, countsLabel: "2 à valider · 1 bloquant", tasksLabel: nil),
        ]
        workspace.projectStatus = portail
        workspace.taskProgress = studio.tasks.first
        workspace.otherTaskCount = 0
        workspace.otherTasksLabel = nil
        return workspace
    }

    /// The overview's workspaces: tasks in the portal (three, two sessions), « Commissions »
    /// (and one more) and « Mirador ».
    static func workspaces(_ base: [WorkspaceView], now: Int64) -> [WorkspaceView] {
        base.map { workspace in
            var copy = workspace
            switch workspace.id {
            case 1:
                copy = portal(workspace, now: now)
            case 3:
                copy.taskProgress = task("Règles de commission du T4", [
                    ("Barème du T4", true), ("Calcul des paliers", false), ("Tests e2e", false), ("Export PDF", false),
                ], folder: "commissions-app", session: ("s6", "Règles de commission du T4"))
                copy.otherTasksLabel = "+ 1 autre tâche en cours"
                copy.otherTaskCount = 1
            case 8:
                copy.taskProgress = task("Jauge d’avancement", [
                    ("Cœur : section « En cours »", true), ("Relecture à chaque case cochée", true),
                    ("FFI", true), ("Page du workspace", true), ("Vue d’ensemble", true),
                    ("En-tête du chat", false), ("App Tauri", false), ("Aperçus", false),
                ])
            default:
                break
            }
            return copy
        }
    }
}
