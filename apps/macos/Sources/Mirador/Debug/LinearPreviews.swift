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
                  workspace: 1, name: name(1), route: "Projet Portail client"),
            issue("MIR-151", "Afficher la version de l’app dans le pied de page", "Backlog", .toLaunch,
                  route: "Workspace à choisir", choices: [8, 1].compactMap(choice)),
            issue("COM-31", "Arrondir les commissions au centime près", "Todo", .toLaunch,
                  workspace: 3, name: name(3), route: "Équipe COM"),
        ]
        let withClaude = [
            issue("BOR-143", "Export USB des réponses de la borne", "In Progress", .withClaude,
                  workspace: 2, name: name(2), route: "Lancée depuis Mirador",
                  session: "s5", state: .waiting, status: "En attente"),
            issue("FLO-9", "Importer le parc véhicules depuis le CSV", "In Progress", .withClaude,
                  workspace: 4, name: name(4), route: "Lancée depuis Mirador",
                  session: "s8", state: .running, status: "En cours"),
            issue("MIR-12", "Résumé des sessions dans l’encoche", "In Progress", .withClaude,
                  workspace: 8, name: name(8), route: "Lancée depuis Mirador", status: "Session attendue"),
        ]
        let inReview = [
            issue("POR-128", "Refresh token OIDC du studio", "In Review", .inReview,
                  workspace: 1, name: name(1), route: "Équipe POR", status: "PR #214 à relire",
                  pullRequest: "https://github.com/atelier/portail/pull/214"),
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
            emptyTitle: noKeyTitle,
            emptyMessage: noKeyMessage
        )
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
        emptyTitle: noKeyTitle,
        emptyMessage: noKeyMessage
    )

    static let keyAbsent = LinearKeyStatus(state: .absent, label: "Aucune clé enregistrée.", error: nil)
    static let keyPresent = LinearKeyStatus(state: .present, label: "Clé enregistrée pour Camille.", error: nil)
    static let keyRefused = LinearKeyStatus(
        state: .present, label: "Clé enregistrée pour Camille.",
        error: "Clé Linear refusée : une autre clé s'enregistre dans Réglages › Clés API.")

    static let workspaceSettings = LinearWorkspaceSettings(
        workspaceId: 1,
        team: "",
        project: "Portail client",
        label: "",
        teamPlaceholder: "POR (mirador.json)",
        projectPlaceholder: "Nom du projet Linear",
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
        pullRequest: String? = nil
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

            LinearWorkspaceFields(settings: LinearSamples.workspaceSettings)
                .frame(width: 680)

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
