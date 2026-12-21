import MiradorCore
import SwiftUI

/// An issue launched from Mirador (Linear/LinearLaunch.swift) and « Nouvelle issue »
/// (Linear/LinearNewIssue.swift).
extension WindowPreviews {
    /// The composer with an issue, whose copy takes its branch, with and without Linear's tools
    /// in Claude Code, then detached and narrow; a workspace's queue with the issues assigned to
    /// the user; the sheet empty, filled and refused, then without a team read.
    @MainActor
    static func renderLinearLaunchPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let task = LinearSamples.task
        var pick = ChatProjectPick(
            choices: Array(data.choices.prefix(3)),
            all: data.workspaces.map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) },
            selected: data.choices[0].id, isPicked: true, isSearching: false, hasQuery: true, isLaunching: false)
        pick.folder = ChatFolderPick(
            sources: [IsolationSamples.source], choice: ChatFolderChoice(isIsolated: true),
            defaultReason: "Une autre session travaille dans ce projet : la tâche part dans une copie.")
        pick.launchPlace = .mirador
        let panel = { (missing: LinearAgentTools?, window: ChatWindowStyle?) in
            ChatPanel(
                conversations: ChatSamples.conversations(now: now), hasLoadedConversations: true,
                selection: .new, selected: nil, launched: nil, messages: [], isLoadingMessages: false,
                usage: ChatSamples.usage(now: now), usageMissing: nil, modelLabel: "Opus 5.5", tokens: nil,
                opensIn: "Cursor", launchEditor: "Cursor", now: now,
                composer: .newConversation(pick), draft: .constant(task.request), focusRequest: 0, actions: ChatActions(),
                tools: ChatComposerTools(
                    info: ChatToolSamples.info(newSession: true), issue: task, missingIssueTools: missing),
                window: window)
        }
        for (name, missing) in [("", nil), ("-tools", LinearSamples.missingTools)] as [(String, LinearAgentTools?)] {
            try write("linear-launch\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, draft: task.request, panel: panel(missing, nil))
            }
        }
        try write("linear-launch-narrow-\(suffix).png", scheme: scheme, to: directory) {
            panel(LinearSamples.missingTools, ChatWindowStyle())
                .frame(width: ChatWindowSize.minimum.width, height: 620)
                .background(Palette.paper)
                .environment(\.chatStaticRendering, true)
        }

        let portal = data.workspaces[0]
        let section = TaskQueueSection(workspace: portal)
            .environment(\.taskQueue, TaskQueueActions(tasks: Array(TaskQueueSamples.tasks(in: portal.id).prefix(2))))
            .environment(\.drawsFieldsAsText, true)
        for (name, width, issues) in [
            ("queue", 940, LinearSamples.assigned), ("queue-narrow", 512, Array(LinearSamples.assigned.prefix(2))),
        ] as [(String, CGFloat, [LinearIssueView])] {
            try write("linear-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                section
                    .environment(\.linearToLaunch, LinearToLaunch(issues: issues))
                    .frame(width: width)
                    .padding(Theme.Space.s6)
                    .background(Palette.paper)
            }
        }

        try write("linear-new-issue-\(suffix).png", scheme: scheme, to: directory) {
            LinearNewIssuePreviews()
        }
    }
}

private struct LinearNewIssuePreviews: View {
    var body: some View {
        let source = LinearNewIssueSource(choices: { _ in LinearSamples.newIssueChoices })
        let unread = LinearNewIssueSource(
            choices: { _ in LinearNewIssueChoices(teams: [], priorities: [], assignees: []) })
        let filled = LinearNewIssueSeed(
            title: "Vérifier l’export PDF des tournées sur la recette",
            description: "Vérifier l’export PDF des tournées sur la recette : les colonnes de droite sont coupées sur A4.\n\nProjet : Portail client")
        HStack(alignment: .top, spacing: 24) {
            VStack(spacing: 24) {
                sheet(LinearNewIssueSeed(), source)
                sheet(LinearNewIssueSeed(), unread)
            }
            VStack(spacing: 24) {
                sheet(filled, source, projects: LinearSamples.newIssueProjects)
                sheet(filled, source, projects: LinearSamples.newIssueProjects,
                      error: "Issue non créée : Linear injoignable : vérifier la connexion.")
            }
        }
        .padding(28)
        .background(Palette.sunken)
        .environment(\.drawsFieldsAsText, true)
    }

    private func sheet(
        _ seed: LinearNewIssueSeed, _ source: LinearNewIssueSource, projects: [LinearFacetOption] = [], error: String? = nil
    ) -> some View {
        LinearNewIssueSheet(
            seed: seed, source: source, onDone: { _, _ in }, onCancel: {}, previewProjects: projects, previewError: error)
            .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
    }
}

extension LinearSamples {
    static let missingTools = LinearAgentTools(
        installed: false,
        label: "Claude Code n’a pas encore les outils de Linear : Claude ne peut pas lire l’issue. La commande se lance une fois dans un terminal, puis « /mcp » dans une session ouvre la connexion.",
        command: "claude mcp add --transport http --scope user linear https://mcp.linear.app/mcp")

    static let task = LinearIssueTask(
        issueId: "issue-POR-142", identifier: "POR-142", title: "Ajouter le scope studio au portail",
        request: "Prends l'issue POR-142 avec le MCP Linear. Pose-moi tes questions avant de commencer.",
        workspaceId: 1, branch: "elouan/por-142-ajouter-le-scope-studio-au-portail")

    static let issueChoices = LinearIssueChoices(
        priorities: priorities(selected: "1"),
        assignees: assignees(selected: "me"))

    static let newIssueChoices = LinearNewIssueChoices(
        teams: teams(selected: ["t4"]), priorities: priorities(selected: "0"), assignees: assignees(selected: "me"))

    static let newIssueProjects = [option("p1", "Portail client", selected: ["p1"]), option("p2", "Refonte des tarifs")]

    /// The issues assigned to the user in « Portail client », more than the queue shows at once.
    static let assigned: [LinearIssueView] = [
        issue("POR-142", "Ajouter le scope studio au portail", "Todo", .unstarted, workspace: 1, route: "Équipe POR",
              assignee: "Elouan", priority: "Urgente", due: "En retard, 3 décembre", overdue: true),
        issue("POR-147",
              "Afficher les factures du studio dans son espace, avec le détail des lignes, les avoirs et le lien vers le paiement en ligne",
              "Todo", .unstarted, workspace: 1, route: "Équipe POR", assignee: "Elouan", priority: "Haute", due: "Pour demain"),
        issue("POR-133", "Traduire les courriels du portail en anglais", "Backlog", .backlog, workspace: 1,
              route: "Équipe POR", assignee: "Elouan", priority: "Moyenne"),
        issue("POR-150", "Mettre à jour le logo", "Todo", .unstarted, workspace: 1, route: "Équipe POR", assignee: "Elouan"),
        issue("POR-151", "Page d’erreur du studio", "Todo", .unstarted, workspace: 1, route: "Équipe POR", assignee: "Elouan"),
        issue("POR-152", "Relire les textes d’aide", "Todo", .unstarted, workspace: 1, route: "Équipe POR", assignee: "Elouan"),
        issue("POR-153", "Retirer l’ancien export", "Todo", .unstarted, workspace: 1, route: "Équipe POR", assignee: "Elouan"),
    ]

    private static func priorities(selected: String) -> [LinearFacetOption] {
        [("0", "Sans priorité"), ("1", "Urgente"), ("2", "Haute"), ("3", "Moyenne"), ("4", "Basse")]
            .map { option($0.0, $0.1, selected: [selected]) }
    }

    private static func assignees(selected: String) -> [LinearFacetOption] {
        [
            option("none", "Sans assignation", selected: [selected]),
            option("me", "Moi", color: "#5e6ad2", initials: "EB", selected: [selected]),
            option("user-2", "Camille", color: "#26a269", initials: "CD", selected: [selected]),
        ]
    }
}
