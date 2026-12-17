import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « File de tâches » (Window/TaskQueue.swift) and the alerts (Window/SessionAlerts.swift): a
    /// workspace's page with its queue, one task under the pointer, one being edited, then
    /// without a task; « Vue d’ensemble » with the plan's alert, a session's and the next task
    /// of the one that just finished, wide and narrow; a conversation with two alerts; the
    /// new-task panel, wide and narrow (tasks join a queue from the project's page only).
    @MainActor
    static func renderTaskQueuePreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let portal = data.workspaces[0]
        let tasks = TaskQueueSamples.tasks(in: portal.id)

        let workspacePage = { (editing: Int64?, hovered: Int64?) in
            WorkspacePage(
                workspace: portal,
                requests: [],
                sessions: data.sessions(inWorkspace: portal.id),
                workspaces: data.workspaces,
                now: now,
                onRequest: { _, _ in },
                onOpenSession: { _ in },
                onNewSession: {},
                previewQueueEditing: editing,
                previewQueueHovered: hovered
            )
            .pageBody
        }
        let portalAlerts = data.sessions(inWorkspace: portal.id).first.map {
            [TaskQueueSamples.failure(of: $0.sessionId, now: now)]
        } ?? []
        try write("queue-workspace-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .workspace(portal.id), title: portal.name, height: 1120) {
                workspacePage(tasks[2].id, tasks[1].id)
            }
            .environment(\.taskQueue, TaskQueueActions(tasks: tasks, launching: [tasks[0].id]))
            .environment(\.sessionAlerts, SessionAlertActions(alerts: portalAlerts))
        }
        try write("queue-workspace-empty-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .workspace(portal.id), title: portal.name, height: 980) {
                workspacePage(nil, nil)
            }
        }

        // The overview's first sessions: one finished with a task after it, one that fails.
        var sessions = data.snapshot.sessions
        guard sessions.count > 3 else { return }
        sessions[1].state = .review
        sessions[1].stateLabel = "À relire"
        let alerts = SessionAlertActions(alerts: [
            TaskQueueSamples.failure(of: sessions[0].sessionId, now: now),
            TaskQueueSamples.plan(now: now),
        ])
        let queue = TaskQueueActions(
            tasks: tasks,
            proposals: [TaskProposalView(sessionId: sessions[1].sessionId, task: tasks[0], then: UInt32(tasks.count - 1))])
        let snapshot = CoreSnapshot(pending: [], sessions: sessions, pendingLabel: "Aucune demande", runningCount: 2)
        let overview = OverviewView(
            pending: [],
            pendingLabel: "Aucune demande",
            workspaces: data.workspaces,
            sessions: sessions,
            now: now,
            onRequest: { _, _ in },
            onOpenWorkspace: { _ in },
            onDetect: {}
        )
        .pageBody
        .environment(\.taskQueue, queue)
        .environment(\.sessionAlerts, alerts)
        try write("queue-overview-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, snapshot: snapshot, selection: .overview, title: "Vue d’ensemble", height: 820) { overview }
        }
        // The notes alone, as narrow as the window lets the page (the table's columns follow the
        // measured width, which the renderer does not know).
        try write("queue-overview-narrow-\(suffix).png", scheme: scheme, to: directory) {
            VStack(spacing: 24) {
                PlanAlertNote()
                VStack(spacing: 0) {
                    ForEach(sessions.prefix(2), id: \.sessionId) { session in
                        SessionRowNotes(sessionId: session.sessionId, leading: StripTab.width, proposesNextTask: true)
                        Rectangle().fill(Palette.line).frame(height: 1)
                    }
                }
                .controlPanel()
            }
            .environment(\.taskQueue, queue)
            .environment(\.sessionAlerts, alerts)
            .padding(32)
            .frame(width: 560)
            .background(Palette.paper)
        }

        try renderTaskQueueChat(data: data, scheme: scheme, suffix: suffix, to: directory)
    }

    @MainActor
    private static func renderTaskQueueChat(
        data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL
    ) throws {
        let now = WindowSample.now
        let conversations = ChatSamples.conversations(now: now)
        let shown = conversations[0]
        var pick = ChatProjectPick(
            choices: Array(data.choices.prefix(3)), all: data.choices, selected: data.choices[0].id, isPicked: false,
            isSearching: false, hasQuery: true, isLaunching: false)
        let panel = { (selection: ChatSelection, composer: ChatComposerMode, draft: String, window: ChatWindowStyle?) in
            ChatPanel(
                conversations: conversations,
                hasLoadedConversations: true,
                selection: selection,
                selected: selection == .new ? nil : shown,
                launched: nil,
                messages: selection == .new ? [] : Array(ChatSamples.messages(now: now).prefix(4)),
                isLoadingMessages: false,
                usage: ChatSamples.usage(now: now),
                modelLabel: "Opus 5.5 · effort très élevé",
                opensIn: "Cursor",
                launchEditor: "Cursor",
                now: now,
                composer: composer,
                draft: .constant(draft),
                focusRequest: 0,
                actions: ChatActions(),
                tools: ChatComposerTools(info: ChatToolSamples.info(newSession: false)),
                window: window
            )
        }
        let request = "Ajouter un filtre par date à la liste des commandes"
        try write("queue-chat-new-\(suffix).png", scheme: scheme, to: directory) {
            ChatPreviewWindow(
                data: data, width: 1180, height: 640,
                panel: panel(.new, .newConversation(pick), request, nil))
        }
        pick.launchPlace = .mirador
        // The detached window, as narrow as it goes, then as it opens.
        try write("queue-chat-new-narrow-\(suffix).png", scheme: scheme, to: directory) {
            HStack(alignment: .top, spacing: 24) {
                ForEach([ChatWindowSize.minimum.width, ChatWindowSize.initial.width], id: \.self) { width in
                    panel(.new, .newConversation(pick), request, ChatWindowStyle())
                        .frame(width: width, height: 460)
                        .background(Palette.paper)
                }
            }
            .environment(\.chatStaticRendering, true)
        }
        let alerts = SessionAlertActions(alerts: [
            TaskQueueSamples.failure(of: shown.sessionId, now: now),
            TaskQueueSamples.context(of: shown.sessionId, now: now),
        ])
        let followUp = ChatComposerMode.followUp(isSending: false, outcome: nil)
        try write("queue-chat-alerts-\(suffix).png", scheme: scheme, to: directory) {
            ChatPreviewWindow(
                data: data, width: 1180, height: 760,
                panel: panel(.session(shown.sessionId), followUp, "", nil))
                .environment(\.sessionAlerts, alerts)
        }
        try write("queue-chat-alerts-narrow-\(suffix).png", scheme: scheme, to: directory) {
            panel(.session(shown.sessionId), followUp, "", ChatWindowStyle())
                .environment(\.sessionAlerts, alerts)
                .environment(\.chatStaticRendering, true)
                .frame(width: 400, height: 560)
                .background(Palette.paper)
        }
    }
}

/// Invented tasks and alerts, in the core's words (core/src/alerts/mod.rs).
@MainActor
enum TaskQueueSamples {
    static func tasks(in workspaceId: Int64) -> [QueuedTaskView] {
        [
            "Ajouter un filtre par date à la liste des commandes, avec la période choisie gardée d’une visite à l’autre",
            "Mettre à jour les tests du panier après le changement de TVA",
            "Écrire la page d’aide de l’export PDF",
            "Vérifier les contrastes de la page des tarifs",
        ].enumerated().map { index, text in
            QueuedTaskView(id: Int64(index + 1), workspaceId: workspaceId, text: text, createdAt: WindowSample.now)
        }
    }

    static func failure(of sessionId: String, now: Int64) -> AlertView {
        AlertView(
            sessionId: sessionId, kind: "repeated_failure", since: now - 6 * WindowSample.minute,
            sentence: "La commande « npm run test:e2e -- studio » a échoué 3 fois de suite.")
    }

    static func context(of sessionId: String, now: Int64) -> AlertView {
        AlertView(
            sessionId: sessionId, kind: "context_nearly_full", since: now - 300 * WindowSample.minute,
            sentence: "La conversation approche de sa limite : 338\u{a0}k tokens de contexte, pour un résumé automatique vers 367\u{a0}k.")
    }

    static func plan(now: Int64) -> AlertView {
        AlertView(
            sessionId: nil, kind: "plan_week", since: now + 4000 * WindowSample.minute,
            sentence: "À ce rythme, la limite de la semaine sera atteinte jeudi, avant sa reprise lundi.")
    }
}
