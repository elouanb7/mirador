import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_QUESTION=1 Mirador --bench-chat-switch <dir>`: a question with long options,
/// their descriptions and previews, in two tabs, as Claude Code asks it, on the overview's card in
/// a real window made up far from the real screens; the window narrows and widens; then the same
/// with the second option's preview (the taller) on show, and the card arriving in the list.
/// Pictures only: an option's text running over the next one shows a card measured for one width
/// and drawn at another (17 December, at 1512 pt with the second preview).
@MainActor
enum QuestionCheck {
    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        CheckActivation.pretend()
        let data = WindowSample()
        let session = data.snapshot.sessions.first { $0.tokens != nil }
        var request = sample
        if let session { request.sessionId = session.sessionId }
        let root = ScrollView {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                WindowRequestCard(request: request, client: nil, session: session, now: WindowSample.now, onAction: { _ in })
            }
            .padding(Theme.Space.s6)
        }
        .background(Palette.paper)
        let hosting = NSHostingController(rootView: root)
        hosting.sizingOptions = []
        let window = CheckWindow(
            contentRect: CGRect(x: -30_000, y: -30_000, width: 1500, height: 900),
            styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentViewController = hosting
        window.orderFrontRegardless()
        // The window's width changes under a card already drawn: full screen, the sidebar.
        for (step, width) in [1500.0, 1100.0, 1500.0, 900.0, 1300.0].enumerated() {
            window.setFrame(CGRect(x: -30_000, y: -30_000, width: width, height: 900), display: true)
            wait(1)
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("question-\(step + 1)-\(Int(width)).png"))
        }
        window.orderOut(nil)
        realWindow(to: directory)
        realWindow(to: directory, request: secondPreviewShown, name: "second")
        arrival(to: directory)
        print("Question: pictures in \(directory.path)")
    }

    /// The real window, dark, a MacBook's screen wide, the question on « Vue d'ensemble »; then the
    /// window narrows and widens again.
    private static func realWindow(to directory: URL, request shown: RequestView = sample, name: String = "real") {
        let model = BenchChatModel(conversations: [])
        var request = shown
        request.workspaceId = model.workspaces.first?.id
        if let session = model.snapshot.sessions.first(where: { $0.tokens != nil }) { request.sessionId = session.sessionId }
        model.pending = [request]
        let state = WindowState()
        let hosting = NSHostingController(rootView: MainWindowView(model: model, state: state))
        hosting.sizingOptions = []
        hosting.sceneBridgingOptions = [.toolbars, .title]
        let frame = CGRect(x: -30_000, y: -30_000, width: 1512, height: 945)
        let window = CheckWindow(
            contentRect: frame, styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: .darkAqua)
        window.contentViewController = hosting
        window.toolbarStyle = .unified
        window.titlebarAppearsTransparent = true
        window.titlebarSeparatorStyle = .none
        window.setFrame(frame, display: true)
        window.orderFrontRegardless()
        wait(1.5)
        ChatReadingCheck.capture(window, to: directory.appendingPathComponent("\(name)-1-open.png"))
        for (step, width) in [(2, 1200.0), (3, 1512.0)] {
            window.setFrame(CGRect(x: -30_000, y: -30_000, width: width, height: 945), display: true)
            wait(1)
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("\(name)-\(step)-\(Int(width)).png"))
        }
        window.orderOut(nil)
    }

    /// The question arriving while the list is open, as on « Vue d'ensemble » (its fade).
    private static func arrival(to directory: URL) {
        let probe = ArrivalProbe()
        let hosting = NSHostingController(rootView: ArrivalRoot(probe: probe))
        hosting.sizingOptions = []
        let frame = CGRect(x: -30_000, y: -30_000, width: 1300, height: 900)
        let window = CheckWindow(
            contentRect: frame, styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named: .darkAqua)
        window.contentViewController = hosting
        window.setFrame(frame, display: true)
        window.orderFrontRegardless()
        wait(1)
        probe.requests = [sample]
        for step in 1 ... 3 {
            wait(step == 1 ? 0.1 : 0.5)
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("arrival-\(step).png"))
        }
        window.orderOut(nil)
    }

    @MainActor @Observable
    final class ArrivalProbe {
        var requests: [RequestView] = []
    }

    private struct ArrivalRoot: View {
        let probe: ArrivalProbe

        var body: some View {
            ScrollView {
                RequestGrid(requests: probe.requests, workspaces: [], now: WindowSample.now, onRequest: { _, _ in }, onOpenWorkspace: { _ in })
                    .padding(Theme.Space.s6)
            }
            .background(Palette.paper)
        }
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }

    /// The second option's preview (the taller) on show, as under the pointer: the first option
    /// loses its preview so that the second one's shows.
    static var secondPreviewShown: RequestView {
        var request = sample
        request.questions[0].details[0].preview = nil
        return request
    }

    /// The question that spilled out of its card, 17 December: two tabs, the first with previews.
    static let sample = RequestView(
        id: 90,
        kind: .question,
        label: "Mirador · Internationalisation de l’application",
        workspaceId: nil,
        project: "Mirador",
        session: "Internationalisation de l’application",
        sentence: "Claude pose une question.",
        detail: nil,
        questions: [
            QuestionView(
                question: "Mirador ne montre nulle part Codex dans les Réglages : il lit ses sessions tout seul si ~/.codex existe, en lecture seule, et aucun autre outil d’IA n’est pris en charge. Où veux-tu régler les outils d’IA (Claude Code, Codex) ? Dans les deux cas : vraie icône si l’app est installée, « Installé » ou « Non installé », ce que Mirador en fait, et un interrupteur pour afficher ou non les sessions Codex.",
                header: "Outils d’IA",
                options: ["Onglet « Outils d’IA »", "Dans « Intégrations »"],
                multiSelect: false,
                details: [
                    QuestionOptionView(
                        label: "Onglet « Outils d’IA »",
                        description: "Un nouvel onglet dans Réglages, comme « Éditeurs » : Claude Code y passe (connexion des hooks, quotas, venus d’Intégrations), Codex en dessous. Intégrations ne garde que Linear et STATUS.md.",
                        preview: """
                        Réglages › Outils d’IA

                        ┌────────────────────────────────────────┐
                        │ [icône] Claude Code                     │
                        │         Installé · hooks connectés      │
                        │   Quotas demandés à Claude Code   [● ] │
                        ├────────────────────────────────────────┤
                        │ [ C ]   Codex                           │
                        │         Non installé                    │
                        │   Afficher les sessions Codex     [● ] │
                        └────────────────────────────────────────┘
                        """
                    ),
                    QuestionOptionView(
                        label: "Dans « Intégrations »",
                        description: "On garde l’onglet Intégrations tel quel et on ajoute une section Codex sous Claude Code, avec la même présentation.",
                        preview: """
                        Réglages › Intégrations

                        Claude Code
                          [icône] Claude Code · hooks connectés
                          Quotas demandés à Claude Code   [● ]

                        Codex
                          [ C ] Codex · Non installé
                          Afficher les sessions Codex     [● ]

                        Suivi des tâches dans STATUS.md
                          ...

                        Linear
                          ...
                        """
                    ),
                ]
            ),
            QuestionView(
                question: "Faut-il aussi lister des outils d’IA que Mirador ne prend pas encore en charge ?",
                header: "Autres outils",
                options: ["Non, seulement les vrais", "Oui, avec « À venir »"],
                multiSelect: false,
                details: [
                    QuestionOptionView(label: "Non, seulement les vrais", description: "Claude Code et Codex seulement.", preview: nil),
                    QuestionOptionView(label: "Oui, avec « À venir »", description: "Puis une liste grisée des outils prévus.", preview: nil),
                ]
            ),
        ],
        rules: [],
        fromSubagent: false,
        receivedAt: WindowSample.now - 60_000,
        sessionId: "s1",
        callsign: "MIRADOR"
    )
}
