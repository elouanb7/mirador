import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// Codex's sessions beside Claude Code's (Window/AgentMark.swift): in « Sessions » and « Non
    /// classé » of the overview, in a workspace's page, in the chat's list, and their
    /// conversation, read only.
    @MainActor
    static func renderCodexPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let portal = data.workspaces[0]
        let working = CodexSamples.session(
            "c1", in: portal, title: "Traduire les messages d’erreur", state: .running, stateLabel: "En cours",
            summary: nil, at: now - 3 * WindowSample.minute)
        let done = CodexSamples.session(
            "c2", in: nil, title: "Nettoyer les journaux", state: .review, stateLabel: "À relire",
            summary: "Fait : journaux de plus de 30 jours retirés.", at: now - 50 * WindowSample.minute)

        try write("codex-overview-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble", height: 1500) {
                OverviewView(
                    pending: [],
                    pendingLabel: "Aucune demande",
                    workspaces: data.workspaces,
                    sessions: [working, done] + data.snapshot.sessions.suffix(5),
                    now: now,
                    onRequest: { _, _ in },
                    onOpenWorkspace: { _ in },
                    onDetect: {}
                )
                .pageBody
            }
        }

        try write("codex-workspace-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .workspace(portal.id), title: portal.name, height: 1000) {
                WorkspacePage(
                    workspace: portal,
                    requests: [],
                    sessions: [working] + data.sessions(inWorkspace: portal.id),
                    workspaces: data.workspaces,
                    now: now,
                    onRequest: { _, _ in },
                    onOpenSession: { _ in },
                    onNewSession: {}
                )
                .pageBody
            }
        }

        let selected = CodexSamples.conversation(working, in: portal, last: "Les tests passent.", at: now - 3 * WindowSample.minute)
        try write("codex-chat-\(suffix).png", scheme: scheme, to: directory) {
            ChatPreviewWindow(data: data, width: 1180, height: 820, panel: ChatPanel(
                conversations: [selected] + ChatSamples.conversations(now: now),
                hasLoadedConversations: true,
                selection: .session(selected.sessionId),
                selected: selected,
                launched: nil,
                messages: CodexSamples.messages(now: now),
                isLoadingMessages: false,
                usage: ChatSamples.usage(now: now),
                modelLabel: "gpt-5.5-codex · effort moyen",
                tokens: CodexSamples.tokens,
                opensIn: "Cursor",
                launchEditor: "Cursor",
                now: now,
                composer: .readOnly(agent: "Codex"),
                draft: .constant(""),
                focusRequest: 0,
                actions: ChatActions()
            ))
        }

        // Its tokens' popover: counted, not priced.
        try write("codex-tokens-\(suffix).png", scheme: scheme, to: directory) {
            TokenCostDetail(tokens: CodexSamples.tokens)
                .background(Palette.card)
        }
    }
}

/// Sessions of Codex as the core hands them over.
private enum CodexSamples {
    private static let minute: Int64 = 60_000

    /// The core's words for models it has no prices for.
    static let tokens = SessionTokensView(
        total: 1_240_000, totalLabel: "1,2\u{a0}M tokens", context: 62_000, contextLabel: "contexte 62\u{a0}k",
        detail: "1,1\u{a0}M lus en cache · 0 écrits en cache · 28\u{a0}k produits · 96\u{a0}k envoyés · 41 réponses",
        costLabel: "tarif inconnu",
        costLines: [
            TokenCostLineView(label: "gpt-5.5-codex · cache lu", amount: "1,1\u{a0}M", cost: "tarif inconnu"),
            TokenCostLineView(label: "gpt-5.5-codex · produits", amount: "28\u{a0}k", cost: "tarif inconnu"),
            TokenCostLineView(label: "gpt-5.5-codex · envoyés", amount: "96\u{a0}k", cost: "tarif inconnu"),
        ],
        costNote: "Mirador ne connaît pas les tarifs de ce modèle : il compte ses tokens sans en estimer le coût.",
        costTitle: "Équivalent API", totalShort: "1,2\u{a0}M", contextShort: "62\u{a0}k", costShort: "—", model: "gpt-5.5-codex")

    static func session(
        _ id: String, in workspace: WorkspaceView?, title: String, state: SessionState, stateLabel: String,
        summary: String?, at: Int64
    ) -> SessionView {
        SessionView(
            sessionId: id, workspaceId: workspace?.id, label: "\(workspace?.name ?? "Non classé") · \(title)",
            state: state, stateLabel: stateLabel, summary: summary, lastActivityAt: at, inEditor: false,
            folder: workspace?.folders.first ?? "~/scripts", tokens: tokens,
            callsign: workspace?.callsign ?? workspaceCallsign(name: "scripts", client: nil),
            startedAt: at - 25 * minute, title: title, agentLabel: "Codex", readOnly: true)
    }

    static func conversation(_ session: SessionView, in workspace: WorkspaceView, last: String, at: Int64) -> ConversationView {
        ConversationView(
            sessionId: session.sessionId, workspaceId: workspace.id, workspaceName: workspace.name,
            title: session.title, state: session.state, stateLabel: session.stateLabel, lastMessage: last,
            lastActivityAt: at, lastPromptAt: at, inEditor: false, folder: session.folder,
            callsign: session.callsign, agentLabel: "Codex", readOnly: true)
    }

    static func messages(now: Int64) -> [ChatMessageView] {
        func tool(_ id: String, _ name: String, _ target: String, _ word: String, meta: String?) -> ChatMessageView {
            var message = ChatMessageView(id: id, role: .tool, text: "\(word) · \(target)", detail: target, at: now - 4 * minute)
            message.toolName = name
            message.toolTarget = target
            message.toolMeta = meta
            return message
        }
        return [
            ChatMessageView(
                id: "c1:0", role: .user, text: "Traduis les messages d’erreur du portail en anglais.",
                detail: nil, at: now - 6 * minute),
            ChatMessageView(
                id: "c2:0", role: .assistant, text: "Je cherche d’abord où les messages sont écrits.",
                detail: nil, at: now - 5 * minute),
            tool("c3:0", "Bash", "rg -n \"Erreur\" src", "Bash", meta: "code 0"),
            tool("c4:0", "Edit", "src/errors.ts", "Modification", meta: nil),
            tool("c5:0", "Bash", "npm test", "Bash", meta: "code 0"),
            ChatMessageView(
                id: "c6:0", role: .assistant, text: "Les tests passent. Je vérifie les écrans de connexion.",
                detail: nil, at: now - 3 * minute),
        ]
    }
}
