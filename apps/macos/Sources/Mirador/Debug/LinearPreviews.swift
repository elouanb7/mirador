import MiradorCore
import SwiftUI

/// Fictional Linear issues for the previews, in the core's words (Linear/). The workspace ids
/// are those of the window previews' sample: 1 Portail client, 2 Bornes interactives,
/// 3 Commissions, 4 Gestion de flotte, 8 Mirador.
@MainActor
enum LinearSamples {
    static let toLaunchCount: UInt32 = 3

    private static let labelColors = [
        "Bug": "#eb5757", "Feature": "#bb87fc", "Amélioration": "#4ea7fc", "claude": "#26b5ce", "i18n": "#4cb782",
        "Design": "#f2c94c",
    ]
    private static let stateColors = [
        "Backlog": "#bec2c8", "Todo": "#8a8f98", "In Progress": "#f2c94c", "In Review": "#4cb782",
        "Done": "#5e6ad2", "Canceled": "#95a2b3",
    ]
    private static let teamColors = [
        "Portail": "#5e6ad2", "Commissions": "#26b5ce", "Flotte": "#4cb782", "Bornes": "#bb87fc",
        "Mirador": "#eb5757",
    ]
    static let people = [
        "Elouan": LinearPerson(id: "me", name: "Elouan", initials: "EB", color: "#5e6ad2"),
        "Camille": LinearPerson(id: "user-2", name: "Camille", initials: "CD", color: "#26a269"),
    ]
    static let labels = { (names: [String]) in
        names.map { LinearLabel(name: $0, color: labelColors[$0] ?? "#95a2b3") }
    }

    static func board(workspaces: [WorkspaceView]) -> LinearBoardView {
        let name = { (id: Int64) in workspaces.first { $0.id == id }?.name }
        let choice = { (id: Int64) -> WorkspaceChoice? in
            workspaces.first { $0.id == id }.map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) }
        }
        let backlog = [
            issue("MIR-151", "Afficher la version de l’app dans le pied de page", "Backlog", .backlog,
                  route: "Workspace à choisir", choices: [8, 1].compactMap(choice),
                  team: "Mirador", organization: "Elouan", labels: ["Feature"]),
            issue("POR-133", "Traduire les courriels du portail en anglais", "Backlog", .backlog,
                  workspace: 1, name: name(1), route: "Équipe POR",
                  team: "Portail", labels: ["i18n"]),
        ]
        let todo = [
            issue("POR-142", "Ajouter le scope studio au portail", "Todo", .unstarted,
                  workspace: 1, name: name(1), route: "Projet Portail client",
                  team: "Portail", assignee: "Elouan", labels: ["claude", "Bug"],
                  priority: "Urgente", due: "En retard, 3 décembre", overdue: true),
            issue("COM-31", "Arrondir les commissions au centime près", "Todo", .unstarted,
                  workspace: 3, name: name(3), route: "Équipe COM",
                  team: "Commissions", assignee: "Elouan", priority: "Haute", due: "Pour le 12 décembre"),
            issue("FLO-14",
                  "Prévenir le garage et le conducteur dès qu’un contrôle technique approche, puis relancer chaque semaine tant que le rendez-vous n’est pas pris, avec le détail du véhicule et la liste des garages proches",
                  "Todo", .unstarted,
                  workspace: 4, name: name(4), route: "Équipe FLO",
                  team: "Flotte", assignee: "Camille", labels: ["Feature", "Amélioration", "Design", "i18n"],
                  priority: "Basse"),
        ]
        let started = [
            issue("BOR-143", "Export USB des réponses de la borne", "In Progress", .started,
                  workspace: 2, name: name(2), route: "Lancée depuis Mirador",
                  session: "s5", state: .waiting, status: "En attente",
                  team: "Bornes", assignee: "Elouan", priority: "Moyenne", canLaunch: false),
            issue("FLO-9", "Importer le parc véhicules depuis le CSV", "In Progress", .started,
                  workspace: 4, name: name(4), route: "Lancée depuis Mirador",
                  session: "s8", state: .running, status: "En cours",
                  team: "Flotte", assignee: "Elouan", due: "Pour demain", canLaunch: false),
            issue("COM-29", "Relevé mensuel des commissions en PDF", "In Progress", .started,
                  workspace: 3, name: name(3), route: "Équipe COM",
                  team: "Commissions", assignee: "Camille", labels: ["Amélioration"]),
        ]
        let review = [
            issue("POR-128", "Refresh token OIDC du studio", "In Review", .started,
                  workspace: 1, name: name(1), route: "Équipe POR", status: "PR #214 à relire",
                  pullRequest: "https://github.com/atelier/portail/pull/214",
                  team: "Portail", assignee: "Elouan", canLaunch: false),
        ]
        let done = [
            issue("POR-120", "Page de connexion du studio", "Done", .completed,
                  workspace: 1, name: name(1), route: "Équipe POR",
                  team: "Portail", assignee: "Elouan", canLaunch: false),
            issue("BOR-140", "Mettre en veille la borne la nuit", "Done", .completed,
                  workspace: 2, name: name(2), route: "Équipe BOR",
                  team: "Bornes", assignee: "Camille", canLaunch: false),
        ]
        let canceled = [
            issue("FLO-3", "Synchroniser les plannings avec l’ancien outil", "Canceled", .canceled,
                  workspace: 4, name: name(4), route: "Équipe FLO",
                  team: "Flotte", canLaunch: false),
        ]
        return LinearBoardView(
            connected: true,
            subtitle: "Issues lues il y a 2 min.",
            error: nil,
            syncing: false,
            columns: [
                column("backlog:backlog", "Backlog", .backlog, backlog),
                column("unstarted:todo", "Todo", .unstarted, todo, more: true),
                column("started:in progress", "In Progress", .started, started),
                column("started:in review", "In Review", .started, review),
                column("completed:done", "Done", .completed, done, more: true),
                column("canceled:canceled", "Canceled", .canceled, canceled),
            ],
            columnOptions: columnOptions(),
            toLaunchCount: toLaunchCount,
            facets: facets,
            sorts: sorts,
            emptyTitle: noKeyTitle,
            emptyMessage: noKeyMessage
        )
    }

    static func column(
        _ key: String, _ title: String, _ kind: LinearStateKind, _ issues: [LinearIssueView],
        more: Bool = false, loading: Bool = false
    ) -> LinearColumnView {
        LinearColumnView(
            key: key, title: title, kind: kind, color: stateColors[title] ?? "#95a2b3", emptyLabel: "Aucune issue.", issues: issues, more: more,
            loading: loading)
    }

    static func columnOptions(hidden: Set<String> = []) -> [LinearColumnOption] {
        let columns: [(String, String, LinearStateKind)] = [
            ("backlog:backlog", "Backlog", .backlog), ("unstarted:todo", "Todo", .unstarted),
            ("started:in progress", "In Progress", .started), ("started:in review", "In Review", .started),
            ("completed:done", "Done", .completed), ("canceled:canceled", "Canceled", .canceled),
        ]
        return columns.map { key, title, kind in
            LinearColumnOption(
                key: key, title: title, kind: kind, color: stateColors[title] ?? "#95a2b3", shown: !hidden.contains(key))
        }
    }

    /// Every column of the sample teams, in the board's order.
    static let columnKeys = [
        "backlog:backlog", "unstarted:todo", "started:in progress", "started:in review", "completed:done",
        "canceled:canceled",
    ]

    static let sorts = [
        LinearSortOption(sort: .updated, title: "Dernière modification"),
        LinearSortOption(sort: .priority, title: "Priorité"),
        LinearSortOption(sort: .dueDate, title: "Échéance"),
        LinearSortOption(sort: .team, title: "Équipe"),
    ]

    /// Two Linear workspaces, nothing chosen.
    static let facets = [
        LinearFacet(
            kind: .organization, title: "Workspace Linear", label: "Tous les workspaces Linear", active: false,
            options: [
                option("org-atelier", "Atelier Nord"),
                option("org-elouan", "Elouan"),
            ]),
        LinearFacet(kind: .team, title: "Équipe", label: "Toutes les équipes", active: false, options: teams(selected: [])),
        LinearFacet(
            kind: .project, title: "Projet", label: "Tous les projets", active: false,
            options: [
                option("p1", "Portail client", section: "Atelier Nord", color: "#5e6ad2"),
                option("none", "Sans projet"),
            ]),
        LinearFacet(
            kind: .label, title: "Label", label: "Tous les labels", active: false,
            options: [
                option("bug", "Bug", color: "#eb5757"),
                option("claude", "claude", color: "#26b5ce"),
                option("feature", "Feature", color: "#bb87fc"),
                option("i18n", "i18n", color: "#4cb782"),
                option("none", "Sans label"),
            ]),
        LinearFacet(
            kind: .assignee, title: "Assignation", label: "Toutes les assignations", active: false,
            options: [
                option("me", "Moi", color: "#5e6ad2", initials: "EB"),
                option("none", "Sans assignation"),
                option("user-2", "Camille", section: "Atelier Nord", color: "#26a269", initials: "CD"),
            ]),
    ]

    static func teams(selected: Set<String>) -> [LinearFacetOption] {
        [
            option("t1", "Bornes", detail: "BOR", section: "Atelier Nord", color: teamColors["Bornes"], selected: selected),
            option("t2", "Commissions", detail: "COM", section: "Atelier Nord", color: teamColors["Commissions"], selected: selected),
            option("t3", "Flotte", detail: "FLO", section: "Atelier Nord", color: teamColors["Flotte"], selected: selected),
            option("t4", "Portail", detail: "POR", section: "Atelier Nord", color: teamColors["Portail"], selected: selected),
            option("t5", "Mirador", detail: "MIR", section: "Elouan", color: teamColors["Mirador"], selected: selected),
        ]
    }

    static func option(
        _ id: String, _ title: String, detail: String? = nil, section: String? = nil, color: String? = nil,
        initials: String? = nil, selected: Set<String> = []
    ) -> LinearFacetOption {
        LinearFacetOption(
            id: id, title: title, detail: detail, section: section, color: color, initials: initials,
            selected: selected.contains(id))
    }

    /// « Portail » and « Commissions » chosen, « Moi » for the assignee: Linear read the columns
    /// again for them; « Todo » is still being read.
    static func filteredBoard(workspaces: [WorkspaceView]) -> LinearBoardView {
        var board = board(workspaces: workspaces)
        board.facets[1].active = true
        board.facets[1].label = "2 équipes"
        board.facets[1].options = teams(selected: ["t2", "t4"])
        board.facets[4].active = true
        board.facets[4].label = "Moi"
        board.facets[4].options[0].selected = true
        let kept: Set<String> = ["POR-142", "COM-31", "POR-128", "POR-120"]
        board.columns = board.columns.map { column in
            var column = column
            column.issues = column.issues.filter { kept.contains($0.identifier) }
            column.emptyLabel = "Aucune issue avec ces filtres."
            column.more = false
            return column
        }
        board.columns[1].more = true
        board.columns[1].loading = true
        return board
    }

    /// « Ajouter le scope studio au portail » in full.
    static func opened(on board: LinearBoardView) -> LinearOpenedIssue {
        let issue = board.columns[1].issues[0]
        let related = { (identifier: String, title: String, state: String, kind: LinearStateKind) in
            LinearRelatedIssue(
                id: identifier, identifier: identifier, title: title, url: "https://linear.app/atelier/issue/\(identifier)",
                stateLabel: state, stateKind: kind, stateColor: stateColors[state] ?? "#95a2b3")
        }
        let detail = LinearIssueDetail(
            issue: issue,
            description: """
            Le studio se connecte au portail avec les mêmes comptes, mais il ne doit voir que ses propres projets.

            ## À faire
            - Ajouter `studio` aux scopes demandés à la connexion
            - Refuser un jeton sans ce scope
            - **Documenter** la démarche pour les autres clients

            Les jetons déjà émis restent valables jusqu’à leur expiration.
            """,
            createdLabel: "Créée le 1 décembre par Camille", updatedLabel: "Modifiée il y a 2 h",
            parent: related("POR-101", "Ouvrir le portail aux studios", "In Progress", .started),
            children: [
                related("POR-143", "Déclarer le scope côté serveur", "Done", .completed),
                related("POR-144", "Écran d’erreur quand le scope manque", "Todo", .unstarted),
            ],
            comments: [
                LinearComment(
                    id: "c1", author: people["Camille"]!, body: "Le studio attend ça pour **jeudi** : c’est le seul point bloquant.",
                    atLabel: "il y a 3 h"),
                LinearComment(id: "c2", author: people["Elouan"]!, body: "Je le prends ce matin.", atLabel: "il y a 2 h"),
            ],
            moreComments: false,
            attachments: [
                LinearAttachment(title: "Maquette du sélecteur de studio", subtitle: "Figma", url: "https://example.com/maquette"),
            ])
        return LinearOpenedIssue(id: issue.id, issue: issue, detail: detail, choices: issueChoices)
    }

    /// Linear could not be read: the last issues stay, with the sentence.
    static func offlineBoard(workspaces: [WorkspaceView]) -> LinearBoardView {
        var board = board(workspaces: workspaces)
        board.error = "Linear injoignable : vérifier la connexion."
        board.subtitle = "Issues lues il y a 14 min."
        return board
    }

    static let noKeyTitle = "Aucune clé Linear enregistrée."
    static let noKeyMessage = "Une clé personnelle Linear ouvre son workspace Linear : ses issues s'affichent ici, une colonne par état, comme dans Linear."

    static let emptyBoard = LinearBoardView(
        connected: false,
        subtitle: "Issues de Linear.",
        error: nil,
        syncing: false,
        columns: [],
        columnOptions: [],
        toLaunchCount: 0,
        facets: [],
        sorts: sorts,
        emptyTitle: noKeyTitle,
        emptyMessage: noKeyMessage
    )

    static let keyInfo = ApiKeyView(
        kind: .linear,
        name: "Linear",
        usage: "La page Linear",
        purpose: "Une clé ouvre un seul workspace Linear : une clé pour chacun.",
        saved: true,
        locked: false,
        status: "Connecté à Atelier Nord et Elouan.", isAbsent: false,
        whereToGet: "https://linear.app/settings/account/security",
        getKeyLabel: "Créer une clé"
    )

    static let keyAbsent = LinearKeyStatus(state: .absent, label: "Aucune clé enregistrée.", error: nil)
    static let keyPresent = LinearKeyStatus(state: .present, label: "Connecté à Atelier Nord et Elouan.", error: nil)
    static let keyRefused = LinearKeyStatus(
        state: .present, label: "Connecté à Atelier Nord et Elouan.",
        error: "Elouan : Clé Linear refusée : une autre clé s'enregistre dans Réglages › Clés API.")

    static let connections = [
        LinearConnectionView(id: "org-atelier", name: "Atelier Nord", label: "Clé enregistrée pour Camille.", error: nil),
        LinearConnectionView(
            id: "org-elouan", name: "Elouan", label: "Clé enregistrée pour Camille.",
            error: "Clé Linear refusée : une autre clé s'enregistre dans Réglages › Clés API."),
    ]

    static let workspaceSettings = LinearWorkspaceSettings(
        workspaceId: 1,
        organization: "org-atelier",
        team: "POR",
        project: "",
        label: "",
        linkLabel: "Atelier Nord, Portail (POR)",
        linked: true,
        links: [],
        projectLabel: "Tous les projets",
        projects: [LinearProjectOption(organization: "org-atelier", section: "Atelier Nord", name: "Portail client", selected: false)],
        labelPlaceholder: "Aucun"
    )

    static func issue(
        _ identifier: String,
        _ title: String,
        _ state: String,
        _ kind: LinearStateKind,
        workspace: Int64? = nil,
        name: String? = nil,
        route: String,
        choices: [WorkspaceChoice] = [],
        session: String? = nil,
        state sessionState: SessionState? = nil,
        status: String? = nil,
        pullRequest: String? = nil,
        team: String = "",
        organization: String = "Atelier Nord",
        assignee: String? = nil,
        labels: [String] = [],
        priority: String? = nil,
        due: String? = nil,
        overdue: Bool = false,
        canLaunch: Bool? = nil
    ) -> LinearIssueView {
        LinearIssueView(
            id: "issue-\(identifier)",
            identifier: identifier,
            title: title,
            url: "https://linear.app/atelier/issue/\(identifier)",
            column: "\(kindKey(kind)):\(state.lowercased())",
            stateLabel: state,
            stateKind: kind,
            stateColor: stateColors[state] ?? "#95a2b3",
            workspaceId: workspace,
            workspaceName: name,
            routeLabel: route,
            choices: choices,
            sessionId: session,
            sessionState: sessionState,
            statusLabel: status,
            pullRequestUrl: pullRequest,
            teamName: team,
            teamKey: String(identifier.prefix(3)),
            teamColor: teamColors[team],
            projectName: team == "Portail" ? "Portail client" : nil,
            projectColor: team == "Portail" ? "#5e6ad2" : nil,
            organizationName: organization,
            assignee: assignee.flatMap { people[$0] },
            labels: self.labels(labels),
            priority: ["Urgente": .urgent, "Haute": .high, "Moyenne": .medium, "Basse": .low][priority ?? ""] ?? .none,
            priorityLabel: priority,
            urgent: priority == "Urgente",
            dueLabel: due,
            overdue: overdue,
            updatedLabel: "il y a 2 h",
            canLaunch: canLaunch ?? (kind != .completed && kind != .canceled),
            columns: columnKeys
        )
    }

    private static func kindKey(_ kind: LinearStateKind) -> String {
        switch kind {
        case .triage: "triage"
        case .backlog: "backlog"
        case .unstarted: "unstarted"
        case .started: "started"
        case .completed: "completed"
        case .canceled: "canceled"
        case .other: "other"
        }
    }
}

/// The lists opened from a card and from the bar: an issue's workspace (none yet, chosen,
/// searched), then who it is assigned to.
struct LinearChoicesSheet: View {
    let workspaces: [WorkspaceView]

    var body: some View {
        let issues = LinearSamples.board(workspaces: workspaces).columns
        HStack(alignment: .top, spacing: 24) {
            list(issues[0].issues[0], chosen: nil)
            list(issues[1].issues[0], chosen: issues[1].issues[0].workspaceId)
            list(issues[1].issues[0], chosen: issues[1].issues[0].workspaceId, query: "com")
            panel(
                LinearFacetList(
                    facet: LinearSamples.board(workspaces: workspaces).facets.first { $0.kind == .assignee }!,
                    onToggle: { _ in }, onClear: {}))
        }
        .padding(28)
        .background(Palette.paper)
    }

    private func list(_ issue: LinearIssueView, chosen: Int64?, query: String = "") -> some View {
        panel(LinearWorkspaceList(issue: issue, workspaces: workspaces, chosen: chosen, query: query) { _ in })
    }

    private func panel(_ content: some View) -> some View {
        content
            .background(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous).fill(Palette.overlay))
            .environment(\.drawsScrollsAsClips, true)
            .environment(\.drawsFieldsAsText, true)
    }
}

/// The Linear pieces outside the page: the sidebar row, the key in Réglages (without, with,
/// refused), a workspace's Linear settings, « Ajouter un workspace Linear » (a key pasted, a key
/// refused), the bar over an issue in the embedded Linear, an issue whose workspace is being
/// launched.
struct LinearPartsSheet: View {
    let workspaces: [WorkspaceView]

    var body: some View {
        let board = LinearSamples.board(workspaces: workspaces)
        VStack(alignment: .leading, spacing: 24) {
            HStack(alignment: .top, spacing: 24) {
                VStack(alignment: .leading, spacing: 4) {
                    SidebarOverviewRow(pendingCount: 2)
                        .padding(.horizontal, 8)
                        .frame(height: 28)
                    SidebarLinearRow(count: Int(LinearSamples.toLaunchCount))
                        .padding(.horizontal, 8)
                        .frame(height: 28)
                        .background(RoundedRectangle(cornerRadius: Theme.Radius.md).fill(Palette.controlFillHover))
                }
                .font(.system(size: 13))
                .frame(width: 220)
                .padding(8)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.xl).fill(Palette.sidebar))

                VStack(alignment: .leading, spacing: 10) {
                    LinearIssueCard(issue: board.columns[0].issues[0], workspaces: workspaces, picked: 8)
                        .frame(width: 330)
                    LinearIssueCard(issue: board.columns[1].issues[0], workspaces: workspaces)
                        .frame(width: 330)
                }
            }

            WindowSection(title: "Intégrations") {
                VStack(alignment: .leading, spacing: 10) {
                    SettingsPanel { LinearConnectionRow(status: LinearSamples.keyAbsent, onOpenKey: {}) }
                    SettingsPanel { LinearConnectionRow(status: LinearSamples.keyPresent, onOpenKey: {}) }
                    SettingsPanel { LinearConnectionRow(status: LinearSamples.keyRefused, onOpenKey: {}) }
                }
            }
            .frame(width: 680)

            HStack(alignment: .top, spacing: 24) {
                LinearWorkspaceFields(settings: LinearSamples.workspaceSettings)
                    .frame(width: 560)
                LinearFacetList(
                    facet: LinearFacet(
                        kind: .team, title: "Équipe", label: "2 équipes", active: true,
                        options: LinearSamples.teams(selected: ["t2", "t4"])),
                    onToggle: { _ in }, onClear: {}
                )
                .background(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous).fill(Palette.card))
                .environment(\.drawsScrollsAsClips, true)
            }

            VStack(alignment: .leading, spacing: 24) {
                LinearKeySheet(
                    info: LinearSamples.keyInfo, save: { _ in .connected("") }, onDone: { _ in }, onCancel: {},
                    previewText: "lin_api_0123456789abcdef")
                LinearKeySheet(
                    info: LinearSamples.keyInfo, save: { _ in .connected("") }, onDone: { _ in }, onCancel: {},
                    previewText: "lin_api_0123",
                    previewError: "Clé Linear refusée : vérifier qu'elle est entière.")
            }

            ZStack(alignment: .bottom) {
                FakeLinearPage()
                LinearLaunchBar(issue: board.columns[1].issues[0], workspaces: workspaces)
                    .padding(.bottom, 18)
                    .padding(.horizontal, Theme.Space.s6)
            }
            .frame(width: 900, height: 300)
            .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
        }
        .padding(28)
        .frame(width: 960, alignment: .leading)
        .background(Palette.paper)
        .environment(\.drawsFieldsAsText, true)
    }
}

/// A stand-in for linear.app's issue page (a web view cannot be drawn offscreen).
private struct FakeLinearPage: View {
    var body: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 10) {
                ForEach(0..<7, id: \.self) { index in
                    RoundedRectangle(cornerRadius: 4)
                        .fill(Palette.controlFill)
                        .frame(width: index == 0 ? 120 : 150, height: 10)
                }
            }
            .padding(18)
            .frame(width: 200, alignment: .topLeading)
            .frame(maxHeight: .infinity, alignment: .top)
            .background(Palette.sunken)
            VStack(alignment: .leading, spacing: 12) {
                Text("POR-142").font(.code).foregroundStyle(Palette.ink3)
                Text("Ajouter le scope studio au portail")
                    .font(.system(size: 20, weight: .semibold))
                    .foregroundStyle(Palette.ink)
                ForEach(0..<4, id: \.self) { index in
                    RoundedRectangle(cornerRadius: 4)
                        .fill(Palette.controlFill)
                        .frame(width: [420, 380, 440, 260][index], height: 10)
                }
            }
            .padding(28)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .background(Palette.card)
        }
    }
}
