import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « Renommer… » and « Épingler » (Window/SessionNaming.swift): the chat's list with
    /// « Épinglées » on top, a session renamed in Claude Code, a bookmark mark and a row in
    /// « Renommer… »; the same marks and field in « Sessions » of « Vue d’ensemble » and of a
    /// workspace's page.
    @MainActor
    static func renderSessionNamingPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        var conversations = ChatSamples.conversations(now: now)
        // The fleet import, pinned, with answers bookmarked in Claude Code.
        conversations[3].pinned = true
        conversations[3].bookmarked = true
        // The PDF export, pinned and renamed in Claude Code (`custom-title`).
        conversations[6].pinned = true
        conversations[6].title = "Export PDF — commandes"
        // The sidebar's session: a bookmark only.
        conversations[1].bookmarked = true
        let selected = conversations[6]
        let panel = ChatPanel(
            conversations: conversations,
            hasLoadedConversations: true,
            selection: .session(selected.sessionId),
            selected: selected,
            launched: nil,
            messages: Array(ChatSamples.messages(now: now).prefix(2)),
            isLoadingMessages: false,
            usage: ChatSamples.usage(now: now),
            modelLabel: "Opus 5.5 · effort très élevé",
            opensIn: "Cursor",
            launchEditor: "Cursor",
            now: now,
            composer: .followUp(isSending: false, outcome: nil),
            draft: .constant(""),
            focusRequest: 0,
            actions: ChatActions(),
            // The commissions' session, its title a field.
            renamingSessionId: conversations[2].sessionId
        )
        try write("names-chat-\(suffix).png", scheme: scheme, to: directory) {
            ChatPreviewWindow(data: data, width: 1180, height: 820, panel: panel)
        }

        // « Sessions » of « Vue d’ensemble »: a pin, a bookmark, a name from Claude Code, and a
        // row in « Renommer… ».
        var sessions = data.snapshot.sessions
        if sessions.count > 3 {
            sessions[0].pinned = true
            sessions[0].title = "Scope studio OIDC"
            sessions[1].bookmarked = true
            sessions[3].pinned = true
            sessions[3].bookmarked = true
        }
        let renamed = sessions.count > 2 ? sessions[2].sessionId : nil
        let snapshot = CoreSnapshot(pending: [], sessions: sessions, pendingLabel: "Aucune demande", runningCount: 2)
        try write("names-overview-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, snapshot: snapshot, selection: .overview, title: "Vue d’ensemble", height: 760) {
                OverviewView(
                    pending: [],
                    pendingLabel: "Aucune demande",
                    workspaces: data.workspaces,
                    sessions: sessions,
                    now: now,
                    onRequest: { _, _ in },
                    onOpenWorkspace: { _ in },
                    onDetect: {},
                    previewRenaming: renamed
                )
                .pageBody
            }
        }

        // A workspace's « Sessions »: the same marks, its first session in « Renommer… ».
        let portal = data.workspaces[0]
        var portalSessions = data.sessions(inWorkspace: portal.id)
        if portalSessions.count > 1 {
            portalSessions[1].pinned = true
            portalSessions[1].bookmarked = true
        }
        try write("names-workspace-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .workspace(portal.id), title: portal.name, height: 1120) {
                WorkspacePage(
                    workspace: portal,
                    requests: [],
                    sessions: portalSessions,
                    workspaces: data.workspaces,
                    now: now,
                    onRequest: { _, _ in },
                    onOpenSession: { _ in },
                    onNewSession: {},
                    previewRenaming: portalSessions.first?.sessionId
                )
                .pageBody
            }
        }
    }
}
