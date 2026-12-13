import MiradorCore
import SwiftUI

/// Fictional conversations for the ⌘K chat's previews, in the core's words (Chat/). The
/// workspace ids are those of the window previews' sample: 1 Portail client, 3 Commissions,
/// 4 Gestion de flotte, 8 Mirador.
@MainActor
enum ChatSamples {
    static let minute: Int64 = 60_000

    static func conversations(now: Int64) -> [ConversationView] {
        [
            conversation("s1", 1, "Portail client", "Ajouter le scope studio au portail", .waiting, "En attente",
                         last: "Claude veut lancer une migration sur la base de dev.", at: now - 2 * minute,
                         folder: "~/Code/atelier/portail"),
            conversation("s9", 8, "Mirador", "Fenêtre principale : barre latérale", .running, "En cours",
                         last: "Compilation de la barre latérale.", at: now - minute, folder: "~/Code/mirador"),
            conversation("s6", 3, "Commissions", "Règles de commission du T4", .running, "En cours",
                         last: "Tests e2e en cours, 14 sur 22.", at: now - 6 * minute, folder: "~/Code/commissions-app"),
            conversation("s8", 4, "Gestion de flotte", "Importer le parc véhicules depuis le CSV", .review, "À relire",
                         last: "PR #12 prête à relire.", at: now - 40 * minute, folder: "~/Code/flotte-api"),
            conversation("s11", nil, "Ponctuelle", "Convertir les factures en CSV", .idle, "Au repos",
                         last: "42 factures converties.", at: now - 90 * minute, folder: "~/Mirador",
                         oneOff: true, callsign: "Mirador"),
            conversation("s10", nil, "Non classé", "Script de sauvegarde", .review, "À relire",
                         last: "Rotation des archives en place.", at: now - 3 * 60 * minute,
                         folder: "~/Documents/outils/sauvegarde"),
            conversation("s4", 1, "Portail client", "Corriger l’export PDF des commandes", .idle, "Au repos",
                         last: nil, at: now - 3 * 24 * 60 * minute, inEditor: false, folder: "~/Code/atelier/portail"),
        ]
    }

    /// The conversation with Claude about the studio scope: requests, answers, tools (the
    /// edit and the tests drawn open, as the core gives them).
    static func messages(now: Int64) -> [ChatMessageView] {
        var at = now - 30 * minute
        func next(_ id: String, _ role: ChatRole, _ text: String, _ detail: String? = nil) -> ChatMessageView {
            at += minute
            return ChatMessageView(id: id, role: role, text: text, detail: detail, at: at)
        }
        func tool(_ id: String, _ text: String, _ name: String, _ target: String, _ detail: String?, meta: String? = nil) -> ChatMessageView {
            var message = next(id, .tool, text, detail)
            message.toolName = name
            message.toolTarget = target
            message.toolMeta = meta
            return message
        }
        return [
            {
                var prompt = next("m1", .user, "Ajoute le scope `studio` au portail : le studio doit pouvoir lire les commandes, sans les modifier.")
                prompt.images = [ChatImageView(path: "/nonexistent/image.png", name: "image.png", sizeLabel: "735×112")]
                return prompt
            }(),
            next("m2", .assistant, "Je regarde d’abord la configuration OIDC du portail.\n\nLe scope se déclare dans `config/oidc.ts` et se vérifie dans le middleware `requireScope`."),
            tool("m3", "Lecture · config/oidc.ts", "Read", "config/oidc.ts", "~/Code/atelier/portail/config/oidc.ts", meta: "182 lignes"),
            tool("m4", "Recherche · requireScope", "Grep", "requireScope", "requireScope", meta: "6 fichiers"),
            {
                var edit = tool("m5", "Modification · config/oidc.ts", "Edit", "config/oidc.ts", "~/Code/atelier/portail/config/oidc.ts")
                edit.diff = [
                    DiffLineView(kind: .context, text: "export const scopes = [", number: 12),
                    DiffLineView(kind: .context, text: "  'orders:read',", number: 13),
                    DiffLineView(kind: .removed, text: "  'orders:write'", number: 14),
                    DiffLineView(kind: .added, text: "  'orders:write',", number: 14),
                    DiffLineView(kind: .added, text: "  'studio:read'", number: 15),
                    DiffLineView(kind: .context, text: "]", number: 16),
                ]
                edit.added = 2
                edit.removed = 1
                edit.output = "Fichier modifié."
                return edit
            }(),
            next("m6", .assistant, """
            ## Plan

            1. Ajouter `studio:read` à la liste des scopes.
            2. Protéger `GET /orders` avec `requireScope('studio:read')`.
            3. Écrire la migration **014** pour les clients existants.
            """),
            {
                var tests = tool("m7", "Bash · npm test -- oidc", "Bash", "npm test -- oidc", "npm test -- oidc --reporter=dot", meta: "code 0")
                tests.output = " ✓ config/oidc.test.ts (12 tests) 31ms\n ✓ middleware/scope.test.ts (6 tests) 9ms\n\n Test Files  2 passed (2)\n      Tests  18 passed (18)\n   Duration  1.42s"
                return tests
            }(),
            next("m8", .user, "Parfait. Lance la migration sur la base de dev."),
            next("m9", .assistant, "Les 18 tests passent. Il reste la migration 014 sur la base de dev : l’autorisation attend dans Mirador."),
            tool("m10", "Bash · psql $DEV_DB -f migrations/014_studio_scope.sql", "Bash", "psql $DEV_DB -f migrations/014_stu…",
                 "psql $DEV_DB -f migrations/014_studio_scope.sql"),
        ]
    }

    /// Its names in the interface's language, as the core writes them: the language check sees
    /// them follow a change.
    static func usage(now: Int64) -> UsageView {
        UsageView(
            windows: [
                UsageWindowView(name: tr("5 heures"), usedPercent: 42, resetsAt: now + 90 * minute, detail: "42 % · reprise à 16:00"),
                UsageWindowView(name: tr("Semaine"), usedPercent: 18, resetsAt: now + 4 * 24 * 60 * minute, detail: "18 % · reprise lundi"),
            ],
            updatedAt: now
        )
    }

    /// The clients of the window previews' sample workspaces.
    private static let clients: [String: String?] = [
        "Portail client": "Atelier Nord", "Commissions": "Studio Bleu",
        "Gestion de flotte": "Atelier Nord", "Mirador": nil,
    ]

    static func conversation(
        _ id: String, _ workspaceId: Int64?, _ workspace: String, _ title: String,
        _ state: SessionState, _ label: String, last: String?, at: Int64,
        inEditor: Bool = true, folder: String, oneOff: Bool = false, callsign: String? = nil
    ) -> ConversationView {
        ConversationView(
            sessionId: id, workspaceId: workspaceId, workspaceName: workspace, oneOff: oneOff, title: title, state: state,
            stateLabel: label, lastMessage: last, lastActivityAt: at, inEditor: inEditor, folder: folder,
            callsign: callsign ?? (workspaceId == nil
                ? "sauvegarde"
                : workspaceCallsign(name: workspace, client: clients[workspace] ?? nil))
        )
    }
}

/// The chat as it sits over the window: the veil (ImageRenderer cannot draw the blur of
/// `ChatScrim`, a frosted tint stands for it), the panel 12 pt under the toolbar.
struct ChatPreviewOverlay: View {
    let panel: ChatPanel
    /// The window's content below the toolbar.
    let contentSize: CGSize
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        ZStack(alignment: .top) {
            Palette.paper.opacity(colorScheme == .dark ? 0.3 : 0.45)
            Color.black.opacity(colorScheme == .dark ? 0.28 : 0.1)
            panel
                .frame(
                    width: ChatPanelSize.width(in: contentSize),
                    height: ChatPanelSize.height(in: contentSize)
                )
                .padding(.top, Theme.Space.s3)
        }
        .environment(\.chatStaticRendering, true)
        // « Claude travaille · 1 min 12 s » counts from the samples' clock.
        .environment(\.chatFixedNow, WindowSample.now)
    }
}
