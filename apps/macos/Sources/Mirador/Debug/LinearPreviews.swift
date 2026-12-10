import MiradorCore
import SwiftUI

/// Fictional Linear issues for the previews, in the core's words (Linear/). The workspace ids
/// are those of the window previews' sample: 1 Portail client, 2 Bornes interactives,
/// 3 Commissions, 4 Gestion de flotte, 8 Mirador.
@MainActor
enum LinearSamples {
    static let toLaunchCount: UInt32 = 3

    static func board(workspaces: [WorkspaceView]) -> LinearBoardView {
        let name = { (id: Int64) in workspaces.first { $0.id == id }?.name }
        let choice = { (id: Int64) -> WorkspaceChoice? in
            workspaces.first { $0.id == id }.map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) }
        }
        let toLaunch = [
            issue("POR-142", "Ajouter le scope studio au portail", "Todo", .toLaunch,
                  workspace: 1, name: name(1), route: "Projet Portail client",
                  team: "Portail", priority: "Urgente", due: "En retard, 3 décembre", overdue: true),
            issue("MIR-151", "Afficher la version de l’app dans le pied de page", "Backlog", .toLaunch,
                  route: "Workspace à choisir", choices: [8, 1].compactMap(choice),
                  team: "Mirador", organization: "Elouan"),
            issue("COM-31", "Arrondir les commissions au centime près", "Todo", .toLaunch,
                  workspace: 3, name: name(3), route: "Équipe COM",
                  team: "Commissions", priority: "Haute", due: "Pour le 12 décembre"),
        ]
        let withClaude = [
            issue("BOR-143", "Export USB des réponses de la borne", "In Progress", .withClaude,
                  workspace: 2, name: name(2), route: "Lancée depuis Mirador",
                  session: "s5", state: .waiting, status: "En attente",
                  team: "Bornes", priority: "Moyenne"),
            issue("FLO-9", "Importer le parc véhicules depuis le CSV", "In Progress", .withClaude,
                  workspace: 4, name: name(4), route: "Lancée depuis Mirador",
                  session: "s8", state: .running, status: "En cours",
                  team: "Flotte", due: "Pour demain"),
            issue("MIR-12", "Résumé des sessions dans l’encoche", "In Progress", .withClaude,
                  workspace: 8, name: name(8), route: "Lancée depuis Mirador", status: "Session attendue",
                  team: "Mirador", organization: "Elouan", priority: "Basse"),
        ]
        let inReview = [
            issue("POR-128", "Refresh token OIDC du studio", "In Review", .inReview,
                  workspace: 1, name: name(1), route: "Équipe POR", status: "PR #214 à relire",
                  pullRequest: "https://github.com/atelier/portail/pull/214",
                  team: "Portail"),
        ]
        return LinearBoardView(
            connected: true,
            subtitle: "Issues au label « claude », lues il y a 2 min.",
            error: nil,
            syncing: false,
            columns: [
                LinearColumnView(column: .toLaunch, title: "À lancer", emptyLabel: "Aucune issue à lancer.", issues: toLaunch),
                LinearColumnView(column: .withClaude, title: "Avec Claude", emptyLabel: "Aucune issue avec Claude.", issues: withClaude),
                LinearColumnView(column: .inReview, title: "En review", emptyLabel: "Aucune issue en review.", issues: inReview),
            ],
            toLaunchCount: toLaunchCount,
            facets: facets,
            sorts: sorts,
            hiddenLabel: nil,
            emptyTitle: noKeyTitle,
            emptyMessage: noKeyMessage
        )
    }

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
                option("org-atelier", "Atelier Nord", count: 5),
                option("org-elouan", "Elouan", count: 2),
            ]),
        LinearFacet(kind: .team, title: "Équipe", label: "Toutes les équipes", active: false, options: teams(selected: [])),
        LinearFacet(
            kind: .project, title: "Projet", label: "Tous les projets", active: false,
            options: [
                option("p1", "Portail client", section: "Atelier Nord", count: 2),
                option("none", "Sans projet", count: 5),
            ]),
    ]

    static func teams(selected: Set<String>) -> [LinearFacetOption] {
        [
            option("t1", "Bornes", detail: "BOR", section: "Atelier Nord", count: 1, selected: selected),
            option("t2", "Commissions", detail: "COM", section: "Atelier Nord", count: 1, selected: selected),
            option("t3", "Flotte", detail: "FLO", section: "Atelier Nord", count: 1, selected: selected),
            option("t4", "Portail", detail: "POR", section: "Atelier Nord", count: 2, selected: selected),
            option("t5", "Mirador", detail: "MIR", section: "Elouan", count: 2, selected: selected),
        ]
    }

    private static func option(
        _ id: String, _ title: String, detail: String? = nil, section: String? = nil, count: UInt32,
        selected: Set<String> = []
    ) -> LinearFacetOption {
        LinearFacetOption(
            id: id, title: title, detail: detail, section: section, count: count, selected: selected.contains(id))
    }

    /// « Portail » and « Commissions » chosen: the others are hidden.
    static func filteredBoard(workspaces: [WorkspaceView]) -> LinearBoardView {
        var board = board(workspaces: workspaces)
        board.facets[1].active = true
        board.facets[1].label = "2 équipes"
        board.facets[1].options = teams(selected: ["t2", "t4"])
        board.columns = board.columns.map { column in
            var column = column
            column.issues = column.issues.filter { ["POR-142", "COM-31", "POR-128"].contains($0.identifier) }
            column.emptyLabel = "Aucune issue avec ces filtres."
            return column
        }
        board.hiddenLabel = "4 issues masquées"
        return board
    }

    /// Linear could not be read: the last issues stay, with the sentence. Nothing in review.
    static func offlineBoard(workspaces: [WorkspaceView]) -> LinearBoardView {
        var board = board(workspaces: workspaces)
        board.error = "Linear injoignable : vérifier la connexion."
        board.subtitle = "Issues au label « claude », lues il y a 14 min."
        board.columns[2].issues = []
        return board
    }

    static let noKeyTitle = "Aucune clé Linear enregistrée."
    static let noKeyMessage = "La clé personnelle Linear s'enregistre dans Réglages › Clés API. Les issues au label « claude » s'affichent ensuite ici."

    static let emptyBoard = LinearBoardView(
        connected: false,
        subtitle: "Issues au label « claude ».",
        error: nil,
        syncing: false,
        columns: [],
        toLaunchCount: 0,
        facets: [],
        sorts: sorts,
        hiddenLabel: nil,
        emptyTitle: noKeyTitle,
        emptyMessage: noKeyMessage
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
        labelPlaceholder: "claude"
    )

    static func issue(
        _ identifier: String,
        _ title: String,
        _ state: String,
        _ column: LinearColumn,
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
        priority: String? = nil,
        due: String? = nil,
        overdue: Bool = false
    ) -> LinearIssueView {
        LinearIssueView(
            id: "issue-\(identifier)",
            identifier: identifier,
            title: title,
            url: "https://linear.app/atelier/issue/\(identifier)",
            column: column,
            stateLabel: state,
            workspaceId: workspace,
            workspaceName: name,
            routeLabel: route,
            choices: choices,
            sessionId: session,
            sessionState: sessionState,
            statusLabel: status,
            pullRequestUrl: pullRequest,
            teamName: team,
            organizationName: organization,
            priorityLabel: priority,
            urgent: priority == "Urgente",
            dueLabel: due,
            overdue: overdue,
            canLaunch: column == .toLaunch
        )
    }
}

/// The Linear pieces outside the page: the sidebar row, the key in Réglages (without, with,
/// refused), a workspace's Linear settings, the bar over an issue in the embedded Linear, an
/// issue whose workspace is being launched.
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
                    LinearIssueCard(issue: board.columns[0].issues[1], workspaces: workspaces, picked: 8)
                        .frame(width: 330)
                    LinearIssueCard(issue: board.columns[0].issues[0], workspaces: workspaces, isLaunching: true)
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

            ZStack(alignment: .bottom) {
                FakeLinearPage()
                LinearLaunchBar(issue: board.columns[0].issues[0], workspaces: workspaces)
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
