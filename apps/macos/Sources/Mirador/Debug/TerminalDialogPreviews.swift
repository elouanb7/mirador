import AppKit
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// A session Mirador runs, stopped on a screen of Claude Code's (Sessions sans éditeur): in
    /// the notch with the requests, by time of arrival, and in « En attente » of the window.
    /// First the folder-trust prompt of a first session, then a permission asked in the terminal
    /// (its hook's wait ran out), its command as code.
    @MainActor
    static func renderTerminalDialogPreviews(
        data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL
    ) throws {
        let notched = NotchGeometry(hardwareNotchWidth: 185, notchHeight: 32)

        try write("notch-terminal-trust-\(suffix).png", scheme: scheme, to: directory) {
            TerminalNotchScene {
                NotchView(
                    pendingLabel: "2 demandes",
                    requests: [TerminalSample.trust, NotchPreviews.Sample.permission],
                    runningCount: 1,
                    geometry: notched,
                    isExpanded: true,
                    sessions: NotchPreviews.Sample.sessions,
                    fixedNow: TerminalSample.now,
                    onAction: { _ in }
                )
            }
        }
        try write("notch-terminal-permission-\(suffix).png", scheme: scheme, to: directory) {
            TerminalNotchScene {
                NotchView(
                    pendingLabel: "1 demande",
                    requests: [TerminalSample.permission],
                    runningCount: 0,
                    geometry: notched,
                    isExpanded: true,
                    fixedNow: TerminalSample.now,
                    onAction: { _ in }
                )
            }
        }
        // Collapsed: the screen counts like a request (wings, square, count).
        try write("notch-terminal-collapsed-\(suffix).png", scheme: scheme, to: directory) {
            TerminalNotchScene {
                NotchView(
                    pendingLabel: "1 demande",
                    requests: [TerminalSample.trust],
                    runningCount: 0,
                    geometry: notched,
                    isExpanded: false,
                    onAction: { _ in }
                )
            }
        }
        // The window's « En attente »: the same cards, by time of arrival.
        let pending = [TerminalSample.trust, TerminalSample.permission] + data.snapshot.pending.prefix(1)
        try write("window-overview-terminal-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble", height: 1100) {
                OverviewView(
                    pending: pending,
                    pendingLabel: "3 demandes",
                    workspaces: data.workspaces,
                    sessions: data.snapshot.sessions,
                    now: TerminalSample.now,
                    onRequest: { _, _ in },
                    onOpenWorkspace: { _ in },
                    onDetect: {}
                )
                .pageBody
            }
        }
    }
}

/// The notch hanging from a menu bar, on the desktop of the theme.
private struct TerminalNotchScene<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        content
            .fixedSize()
            .padding(.horizontal, 48)
            .padding(.bottom, 48)
            .frame(width: 680, alignment: .top)
            .background(alignment: .top) {
                ZStack(alignment: .top) {
                    Palette.desktop
                    Palette.ink.opacity(0.06).frame(height: 32)
                }
            }
    }
}

/// Screens of Claude Code's, as the core words them (core/src/hosted/screen.rs) and lists them
/// (ffi/src/hosted.rs: a negative id, « Mirador » as where it opens).
enum TerminalSample {
    static let now = NotchPreviews.Sample.now

    static let trust = RequestView(
        id: -21,
        kind: .terminal,
        label: "Portail client · Scope studio",
        workspaceId: 1,
        project: "Portail client",
        session: "Scope studio",
        sentence: "Claude Code demande s’il peut faire confiance à ce dossier",
        detail: nil,
        questions: [],
        rules: [],
        fromSubagent: false,
        receivedAt: now - 20_000,
        opensIn: "Mirador",
        sessionId: "hosted-trust",
        callsign: "ATE·PORTAIL",
        terminal: TerminalDialogView(
            kind: .folderTrust,
            title: "Claude Code demande s’il peut faire confiance à ce dossier",
            detail: "Première session de Claude Code dans ce dossier : il demande si son contenu est sûr avant d’en lire les réglages. « Faire confiance au dossier » répond oui, comme dans un terminal ; sinon, arrêter la session.",
            actions: ["Faire confiance au dossier"],
            id: 21,
            prompt: []
        )
    )

    static let permission = RequestView(
        id: -22,
        kind: .terminal,
        label: "Site vitrine · Export des commandes",
        workspaceId: 2,
        project: "Site vitrine",
        session: "Export des commandes",
        sentence: "Claude Code demande une autorisation dans son terminal",
        detail: "Bash command\n  pnpm test --filter export\n  Run the export tests",
        questions: [],
        rules: [],
        fromSubagent: false,
        receivedAt: now - 3 * 60_000,
        opensIn: "Mirador",
        sessionId: "hosted-permission",
        callsign: "BRU·SITE",
        terminal: TerminalDialogView(
            kind: .permission,
            title: "Claude Code demande une autorisation dans son terminal",
            detail: "La demande n’est pas passée par Mirador (hooks absents, ou attente dépassée). « Autoriser » accepte cette fois seulement ; « Refuser » répond non.",
            actions: ["Autoriser", "Refuser"],
            id: 22,
            prompt: ["Bash command", "  pnpm test --filter export", "  Run the export tests"]
        )
    )
}
