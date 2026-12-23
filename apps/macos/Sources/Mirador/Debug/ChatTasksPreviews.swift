import MiradorCore
import SwiftUI

/// Invented agents and background tasks, in the core's words.
@MainActor
enum ChatTaskSamples {
    static func task(
        _ id: String, _ kind: SessionTaskKind, _ title: String, detail: String? = nil, _ state: SessionTaskState = .atWork,
        _ stateLabel: String = "En cours", time: String, lasted: String? = nil, tokens: UInt64? = nil,
        activity: String? = nil, parent: String? = nil
    ) -> SessionTaskView {
        SessionTaskView(
            id: id, kind: kind, title: title, detail: detail, state: state, stateLabel: stateLabel,
            startedAt: WindowSample.now - 4 * 60_000, endedAt: state == .atWork ? nil : WindowSample.now - 60_000,
            timeLabel: time, durationLabel: lasted, tokens: tokens, tokensLabel: tokens.map { "\($0 / 1000) k tokens" },
            activity: activity, parentId: parent == nil ? nil : "a1", parentLabel: parent.map { "Lancé par \($0)" })
    }

    static let agent = task(
        "a1", .agent, "Relire les routes du portail", detail: "Explore · Opus 5.5", time: "En cours depuis 4 min", lasted: "4 min",
        tokens: 380_000, activity: "Lecture · src/routes/orders.ts")
    static let server = task(
        "b1", .command, "Lancer le serveur de dev", detail: "npm run dev -- --port 4100", time: "En cours depuis 22 min",
        lasted: "22 min")
    static let failed = task(
        "b2", .command, "Lancer les tests de bout en bout", detail: "npx playwright test --project=studio", .failed,
        "Échec · code 1", time: "Échec il y a 6 min, après 1 min", lasted: "1 min")

    static let items: [SessionTaskView] = [
        agent,
        task("a2", .agent, "Chercher les appels à requireScope dans tous les services", detail: "Explore · Haiku 5.5",
             time: "En cours depuis 48 s", lasted: "48 s", tokens: 24_000, activity: "Recherche · requireScope",
             parent: "Relire les routes du portail"),
        server,
        task("m1", .monitor, "Erreurs du serveur de dev", detail: "tail -f dev.log | grep --line-buffered ERROR",
             time: "En cours depuis 21 min", lasted: "21 min", activity: "ERROR orders: scope manquant"),
        failed,
        task("a3", .agent, "Écrire la migration des clients existants", detail: "general-purpose · Opus 5.5", .done, "Terminé",
             time: "Terminé il y a 12 min, en 3 min", lasted: "3 min", tokens: 96_000),
        task("b3", .command, "psql $DEV_DB -c 'select count(*) from clients'", detail: "psql $DEV_DB -c 'select count(*) from clients'",
             .done, "Terminé", time: "Terminé il y a 14 min, en 1 s", lasted: "1 s"),
        task("b4", .command, "Construire l’image du portail", detail: "docker build -t portail .", .stopped, "Arrêté",
             time: "Arrêté il y a 31 min, après 2 min", lasted: "2 min"),
        task("o1", .other, "Relecture planifiée", .lost, "Interrompu", time: "Interrompu il y a 2 h"),
    ]

    static let atWork = TasksAtWorkView(agents: 2, commands: 1, monitors: 1, others: 0, total: 4, label: "2 agents, 1 commande, 1 surveillance")
    static let none = TasksAtWorkView(agents: 0, commands: 0, monitors: 0, others: 0, total: 0, label: "")

    static func list(_ items: [SessionTaskView] = items, older: String? = "45 plus anciens") -> SessionTasksView {
        SessionTasksView(items: items, atWork: items.contains { $0.state == .atWork } ? atWork : none, olderLabel: older)
    }

    /// What the agent was asked, then its work.
    static func agentMessages(now: Int64) -> [ChatMessageView] {
        var at = now - 5 * 60_000
        func next(_ id: String, _ role: ChatRole, _ text: String, tool: String? = nil, target: String? = nil, meta: String? = nil) -> ChatMessageView {
            at += 30_000
            var message = ChatMessageView(id: "agent-\(id)", role: role, text: text, detail: target, at: at)
            (message.toolName, message.toolTarget, message.toolMeta) = (tool, target, meta)
            return message
        }
        var tests = next("6", .tool, "Bash · npm test -- routes", tool: "Bash", target: "npm test -- routes", meta: "code 0")
        tests.output = " ✓ routes/orders.test.ts (9 tests) 22ms\n ✓ routes/clients.test.ts (4 tests) 8ms\n\n      Tests  13 passed (13)"
        return [
            next("1", .user, "Relis les routes du portail et liste celles qui ne vérifient aucun scope. Ne modifie rien : rends seulement la liste, avec le fichier et la ligne."),
            next("2", .assistant, "Je parcours `src/routes`, puis je compare avec les scopes déclarés dans `config/oidc.ts`."),
            next("3", .tool, "Lecture · config/oidc.ts", tool: "Read", target: "config/oidc.ts", meta: "182 lignes"),
            next("4", .tool, "Recherche · requireScope", tool: "Grep", target: "requireScope", meta: "6 fichiers"),
            next("5", .assistant, "Deux routes n’appellent pas `requireScope` :\n\n- `POST /orders/:id/export`, dans `src/routes/orders.ts`\n- `GET /clients/search`, dans `src/routes/clients.ts`"),
            tests,
        ]
    }

    static func content(of task: SessionTaskView, command: String? = nil, messages: [ChatMessageView] = [], output: String = "", note: String? = nil) -> SessionTaskContentView {
        SessionTaskContentView(task: task, command: command, messages: messages, output: output, outputNote: note)
    }

    static let serverOutput = (
        ["> portail@2.4.0 dev", "> vite --port 4100", "", "  VITE ready in 412 ms", "", "  ➜  Local:   http://localhost:4100/", ""]
            + (0..<40).map { n in
                "16:\(String(format: "%02d", n)):07  GET /orders?page=\(n) 200 in \(12 + n * 7 % 60) ms"
            }).joined(separator: "\n")

    static let testCommand = """
    PORTAL_URL=http://127.0.0.1:4100 SCOPE=studio:read CI=1 \\
      npx playwright test --project=studio --reporter=line --retries=1 \\
      --grep "commandes|clients" --workers=4 \\
      --output=.playwright/studio \\
      && npx playwright show-report --host 127.0.0.1 \\
      || echo "Des tests ont échoué"
    """
    static let testOutput = """
    Running 14 tests using 4 workers

      ✓  1 [studio] › orders.spec.ts:12:3 › liste les commandes (1.2s)
      ✓  2 [studio] › orders.spec.ts:31:3 › filtre par client (0.9s)
      ✘  3 [studio] › orders.spec.ts:48:3 › refuse une modification (5.0s)

      Error: expect(received).toBe(expected)

      Expected: 403
      Received: 200

      1 failed
      13 passed (18.4s)
    """

    /// The panel as after a click on the button, then on one of its rows.
    static func panel(_ session: String, list: Result<SessionTasksView, ChatComposeError>?, opened: SessionTaskContentView? = nil) -> ChatTasks {
        let tasks = ChatTasks()
        tasks.show(session: session)
        tasks.toggle()
        if let list { tasks.receive(list, for: session) }
        if let opened {
            tasks.open(opened.task)
            tasks.receive(.success(opened), of: opened.task.id, in: session)
        }
        return tasks
    }
}

extension WindowPreviews {
    /// « Agents et tâches » beside the thread: the list, an agent's conversation, outputs, then
    /// over the thread of a detached window, and in the smallest main window.
    @MainActor
    static func renderChatTasksPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        typealias Samples = ChatTaskSamples
        let now = WindowSample.now
        let conversations = ChatSamples.conversations(now: now)
        let shown = conversations[1]
        let id = shown.sessionId

        func chat(_ tasks: ChatTasks, atWork: TasksAtWorkView? = Samples.atWork, window: ChatWindowStyle? = nil) -> ChatPanel {
            ChatPanel(
                conversations: conversations, hasLoadedConversations: true, selection: .session(id), selected: shown, launched: nil,
                messages: ChatSamples.messages(now: now), isLoadingMessages: false, usage: ChatSamples.usage(now: now),
                modelLabel: "Opus 5.5 · effort très élevé", tokens: data.snapshot.sessions.first?.tokens, opensIn: "Cursor",
                launchEditor: "Cursor", now: now, composer: .followUp(isSending: false, outcome: nil), draft: .constant(""),
                focusRequest: 0, actions: ChatActions(), links: ChatToolSamples.links(now: now),
                changes: ChatSamples.changes(now: now), sidePanelTasks: tasks, tasksAtWork: atWork,
                tools: ChatComposerTools(info: ChatToolSamples.info(newSession: false)), window: window)
        }
        let agent = Samples.content(of: Samples.agent, messages: Samples.agentMessages(now: now))
        let server = Samples.content(
            of: Samples.server, command: "npm run dev -- --port 4100", output: Samples.serverOutput,
            note: "Seule la fin de la sortie est affichée.")
        let failed = Samples.content(of: Samples.failed, command: Samples.testCommand, output: Samples.testOutput)
        var quiet = Samples.server
        (quiet.timeLabel, quiet.durationLabel) = ("En cours depuis 3 s", "3 s")
        let all = Samples.list()
        // Nothing at work: the panel folded, its button still there.
        let folded = Samples.panel(id, list: .success(Samples.list(Samples.items.filter { $0.state != .atWork })))
        folded.toggle()

        let panels: [(String, ChatTasks, TasksAtWorkView?)] = [
            ("list", Samples.panel(id, list: .success(all)), Samples.atWork),
            ("empty", Samples.panel(id, list: .success(Samples.list([], older: nil))), nil),
            ("error", Samples.panel(id, list: .failure(ChatComposeError(message: "Conversation illisible : accès refusé"))), nil),
            ("agent", Samples.panel(id, list: .success(all), opened: agent), Samples.atWork),
            ("output", Samples.panel(id, list: .success(all), opened: server), Samples.atWork),
            ("failed", Samples.panel(id, list: .success(all), opened: failed), Samples.atWork),
            ("silent", Samples.panel(id, list: .success(all), opened: Samples.content(
                of: quiet, command: "npm run dev -- --port 4100", note: "Rien d’affiché pour l’instant.")), Samples.atWork),
            ("folded", folded, nil),
        ]
        for (name, tasks, atWork) in panels {
            try write("chat-tasks-\(name)-\(suffix).png", scheme: scheme, to: directory, settles: true) {
                ChatPreviewWindow(data: data, width: 1440, height: 860, panel: chat(tasks, atWork: atWork))
            }
        }
        // The smallest main window: a content goes over the thread.
        for (name, opened) in [("list", nil), ("agent", agent)] {
            try write("chat-tasks-small-\(name)-\(suffix).png", scheme: scheme, to: directory, settles: true) {
                ChatPreviewWindow(
                    data: data, width: 960, height: 640,
                    panel: chat(Samples.panel(id, list: .success(all), opened: opened)))
            }
        }
        // Too narrow for the header's buttons: they fold.
        for width in [960, 1040] as [CGFloat] {
            try write("chat-tasks-header-\(Int(width))-\(suffix).png", scheme: scheme, to: directory, settles: true) {
                ChatPreviewWindow(data: data, width: width, height: 640, panel: chat(folded))
            }
        }
        try write("chat-tasks-detached-\(suffix).png", scheme: scheme, to: directory, settles: true) {
            HStack(alignment: .top, spacing: 32) {
                ForEach(Array([nil, agent, server].enumerated()), id: \.offset) { _, opened in
                    DetachedReplica(size: CGSize(width: ChatWindowSize.initial.width, height: ChatWindowSize.initial.height)) {
                        chat(Samples.panel(id, list: .success(all), opened: opened), window: ChatWindowStyle())
                    }
                }
            }
            .padding(48)
            .background(Palette.desktop)
            .environment(\.chatStaticRendering, true)
            .environment(\.chatFixedNow, now)
        }
        // Just wide enough for the panel beside the thread.
        try write("chat-tasks-detached-beside-\(suffix).png", scheme: scheme, to: directory, settles: true) {
            DetachedReplica(size: CGSize(width: 800, height: 640)) {
                chat(Samples.panel(id, list: .success(all), opened: agent), window: ChatWindowStyle())
            }
            .padding(48)
            .background(Palette.desktop)
            .environment(\.chatStaticRendering, true)
            .environment(\.chatFixedNow, now)
        }
    }
}
