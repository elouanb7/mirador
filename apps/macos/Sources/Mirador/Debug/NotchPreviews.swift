import AppKit
import MiradorCore
import SwiftUI

/// Renders the notch in its states to PNG files, without a screen (`Mirador --render-previews <dir>`).
enum NotchPreviews {
    enum Failure: Error {
        case render(String)
        case encode(String)
    }

    /// A 14-inch MacBook Pro notch, in points.
    private static let notched = NotchGeometry(hardwareNotchWidth: 185, notchHeight: 32)
    private static let noNotch = NotchGeometry(hardwareNotchWidth: 0, notchHeight: 24)
    /// The 2026 OLED MacBook Pro: a hole in the screen, macOS's island over it.
    private static let island = NotchGeometry(hardwareNotchWidth: 59, notchHeight: 40)

    @MainActor
    static func render(to directory: URL) throws {
        let pending = [Sample.permission, Sample.question, Sample.notice, Sample.extra(10), Sample.extra(11)]
        // A notch at rest with sessions at work, and the capsule's three states.

        try write(
            "notch-rest.png",
            scene(geometry: notched, height: 90) {
                NotchView(pendingLabel: "Aucune demande", requests: [], runningCount: 3,
                          geometry: notched, isExpanded: false, onAction: { _ in })
            },
            to: directory
        )
        try write(
            "notch-signal.png",
            scene(geometry: notched, height: 90) {
                NotchView(pendingLabel: "2 demandes", requests: [Sample.permission, Sample.question], runningCount: 3,
                          geometry: notched, isExpanded: false, onAction: { _ in })
            },
            to: directory
        )
        // The room of a 14-inch MacBook Pro: the three strips fit, one under the other.
        try write(
            "notch-expanded.png",
            scene(geometry: notched) {
                NotchView(pendingLabel: "5 demandes", requests: pending, runningCount: 3,
                          geometry: notched, isExpanded: true, sessions: Sample.sessions, fixedNow: Sample.now,
                          availableHeight: 900, onAction: { _ in })
            },
            to: directory,
            settles: true
        )
        try write(
            "notch-long-command.png",
            scene(geometry: notched) {
                NotchView(pendingLabel: "2 demandes", requests: [Sample.longCommand, Sample.notice], runningCount: 0,
                          geometry: notched, isExpanded: true, fixedNow: Sample.now, onAction: { _ in })
            },
            to: directory
        )
        try write(
            "notch-question-multi.png",
            scene(geometry: notched) {
                NotchView(pendingLabel: "1 demande", requests: [Sample.multiQuestion], runningCount: 2,
                          geometry: notched, isExpanded: true, fixedNow: Sample.now, onAction: { _ in })
            },
            to: directory
        )
        // A short screen (520 pt down to the Dock): three requests no longer fit one under the
        // other, so they queue; the oldest stays open, the two others fold to a row.
        try write(
            "notch-queue.png",
            scene(geometry: notched, height: Self.shortScreen + 40) {
                NotchView(pendingLabel: "3 demandes", requests: [Sample.multiQuestion, Sample.question, Sample.permission],
                          runningCount: 2, geometry: notched, isExpanded: true, fixedNow: Sample.now,
                          availableHeight: Self.shortScreen, onAction: { _ in })
            },
            to: directory,
            settles: true
        )
        // One request taller than the room: its body scrolls, head and actions stay in view.
        try write(
            "notch-tall-request.png",
            scene(geometry: notched, height: Self.shortScreen + 40) {
                NotchView(pendingLabel: "1 demande", requests: [WindowSample.detailedQuestion],
                          runningCount: 0, geometry: notched, isExpanded: true, fixedNow: WindowSample.now,
                          availableHeight: Self.shortScreen, onAction: { _ in })
            },
            to: directory,
            settles: true
        )
        try write(
            "notch-empty.png",
            scene(geometry: notched) {
                NotchView(pendingLabel: "Aucune demande", requests: [], runningCount: 3,
                          geometry: notched, isExpanded: true, sessions: Sample.sessions, fixedNow: Sample.now, onAction: { _ in })
            },
            to: directory
        )
        try write(
            "capsule-no-notch.png",
            scene(geometry: noNotch, height: 90) {
                VStack(spacing: 0) {
                    NotchView(pendingLabel: "2 demandes", requests: [Sample.permission, Sample.question], runningCount: 3,
                              geometry: noNotch, isExpanded: false, onAction: { _ in })
                }
            },
            to: directory
        )
        try write(
            "capsule-no-notch-running.png",
            scene(geometry: noNotch, height: 90) {
                NotchView(pendingLabel: "Aucune demande", requests: [], runningCount: 3,
                          geometry: noNotch, isExpanded: false, onAction: { _ in })
            },
            to: directory
        )
        try write(
            "capsule-no-notch-rest.png",
            scene(geometry: noNotch, height: 90) {
                NotchView(pendingLabel: "Aucune demande", requests: [], runningCount: 0,
                          geometry: noNotch, isExpanded: false, onAction: { _ in })
            },
            to: directory
        )
        try write("notch-buttons.png", buttonSheet.environment(\.colorScheme, .dark), to: directory)
        try renderIsland(to: directory)
        try renderLight(to: directory)
    }

    /// Around an island, macOS's own drawn over Mirador as the screen does: at rest, with
    /// requests (macOS's as it is, then widened by the microphone), open, and open in light.
    @MainActor
    private static func renderIsland(to directory: URL) throws {
        let two = [Sample.permission, Sample.question]
        func notch(_ requests: [RequestView], isExpanded: Bool = false) -> NotchView {
            NotchView(pendingLabel: requests.isEmpty ? "Aucune demande" : "2 demandes", requests: requests, runningCount: 3,
                      geometry: island, isExpanded: isExpanded, sessions: Sample.sessions, fixedNow: Sample.now,
                      availableHeight: 900, onAction: { _ in })
        }
        try write("island-rest.png", scene(geometry: island, height: 90, scheme: .light) { notch([]) }, to: directory)
        try write("island-signal.png", scene(geometry: island, height: 90, scheme: .light) { notch(two) }, to: directory)
        try write(
            "island-signal-microphone.png",
            scene(geometry: island, height: 90, scheme: .light, islandWidth: 140) { notch(two) }, to: directory)
        try write(
            "island-expanded.png", scene(geometry: island) { notch(two, isExpanded: true) }, to: directory, settles: true)
        ThemeState.shared.apply(settings: SampleSettingsModel.settings(notchAppearance: .light), light: nil, dark: nil)
        defer { ThemeState.shared.apply(settings: SampleSettingsModel.settings(), light: nil, dark: nil) }
        try write(
            "island-light-expanded.png",
            scene(geometry: island, scheme: .light) { notch(two, isExpanded: true) }, to: directory, settles: true)
    }

    /// « Thème de l’encoche : Clair »: the open notch, the capsule of a Mac without notch, the
    /// buttons; folded around the hardware notch, it stays black. « Comme l’app » in a light app
    /// draws the same.
    @MainActor
    private static func renderLight(to directory: URL) throws {
        ThemeState.shared.apply(settings: SampleSettingsModel.settings(notchAppearance: .light), light: nil, dark: nil)
        defer { ThemeState.shared.apply(settings: SampleSettingsModel.settings(), light: nil, dark: nil) }
        try write(
            "notch-light-signal.png",
            scene(geometry: notched, height: 90, scheme: .light) {
                NotchView(pendingLabel: "2 demandes", requests: [Sample.permission, Sample.question], runningCount: 3,
                          geometry: notched, isExpanded: false, onAction: { _ in })
            },
            to: directory
        )
        try write(
            "notch-light-expanded.png",
            scene(geometry: notched, scheme: .light) {
                NotchView(pendingLabel: "5 demandes",
                          requests: [Sample.permission, Sample.question, Sample.notice, Sample.extra(10), Sample.extra(11)],
                          runningCount: 3, geometry: notched, isExpanded: true, sessions: Sample.sessions,
                          fixedNow: Sample.now, availableHeight: 900, onAction: { _ in })
            },
            to: directory,
            settles: true
        )
        try write(
            "notch-light-queue.png",
            scene(geometry: notched, height: Self.shortScreen + 40, scheme: .light) {
                NotchView(pendingLabel: "3 demandes", requests: [Sample.multiQuestion, Sample.question, Sample.permission],
                          runningCount: 2, geometry: notched, isExpanded: true, fixedNow: Sample.now,
                          availableHeight: Self.shortScreen, onAction: { _ in })
            },
            to: directory,
            settles: true
        )
        try write(
            "capsule-light-no-notch.png",
            scene(geometry: noNotch, height: 90, scheme: .light) {
                NotchView(pendingLabel: "2 demandes", requests: [Sample.permission, Sample.question], runningCount: 3,
                          geometry: noNotch, isExpanded: false, onAction: { _ in })
            },
            to: directory
        )
        try write("notch-light-buttons.png", buttonSheet.environment(\.colorScheme, .light), to: directory)
    }

    /// Every notch button, enabled, selected and disabled, on a notch card.
    @MainActor
    private static var buttonSheet: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: Theme.Space.s2) {
                Button("Autoriser") {}.buttonStyle(.notch(.primary))
                Button("Toujours") {}.buttonStyle(.notch(.secondary))
                Button("Refuser") {}.buttonStyle(.notch(.deny))
                Button("Ouvrir dans Cursor") {}.buttonStyle(.notch(.quiet))
            }
            HStack(spacing: Theme.Space.s2) {
                Button("Autoriser") {}.buttonStyle(.notch(.primary, size: .md))
                Button("Toujours") {}.buttonStyle(.notch(.secondary, size: .md))
                Button("Refuser") {}.buttonStyle(.notch(.deny, size: .md))
                PulsingMark()
            }
            HStack(spacing: Theme.Space.s2) {
                Button("Linear") {}.buttonStyle(.notch(.secondary, isSelected: true))
                Button("Cursor") {}.buttonStyle(.notch(.secondary))
                Button("Envoyer") {}.buttonStyle(.notch(.primary))
                Button("Toujours") {}.buttonStyle(.notch(.secondary)).disabled(true)
                Button("Réduire") {}.buttonStyle(.notchLink)
            }
            HStack(spacing: Theme.Space.s2) {
                Button("Autoriser") {}.buttonStyle(.notch(.primary, size: .md))
                Button("Toujours autoriser") {}.buttonStyle(.notch(.secondary, size: .md))
                Button("Refuser") {}.buttonStyle(.notch(.deny, size: .md))
                Mark(size: 18, tone: .monoReverse)
                MarkGlyph(size: 12, ink: Palette.notchSignal)
                RestRing()
            }
        }
        .padding(16)
        .background(RoundedRectangle(cornerRadius: 14).fill(Palette.notchSurface))
        .padding(20)
        .background(Palette.notchBg)
    }

    // MARK: - Scene

    /// A desktop with a menu bar, the notch hanging from the top center, like on screen. An open
    /// light notch shows the screen's own black notch over it, as a screen does.
    @MainActor
    private static func scene<Content: View>(
        geometry: NotchGeometry,
        width: CGFloat = 760,
        height: CGFloat? = nil,
        scheme: ColorScheme = .dark,
        islandWidth: CGFloat = 60,
        @ViewBuilder content: () -> Content
    ) -> some View {
        content()
            .fixedSize()
            .overlay(alignment: .top) {
                if geometry.isIsland {
                    // Outlined, as macOS does on a dark screen: where it is must be seen here.
                    Capsule().fill(.black).strokeBorder(Color.blue.opacity(0.5), lineWidth: 0.5)
                        .frame(width: islandWidth, height: 33)
                        .padding(.top, 6)
                } else if scheme == .light, geometry.hasHardwareNotch {
                    UnevenRoundedRectangle(
                        bottomLeadingRadius: Theme.Radius.notchCollapsed,
                        bottomTrailingRadius: Theme.Radius.notchCollapsed,
                        style: .continuous
                    )
                    .fill(.black)
                    .frame(width: geometry.hardwareNotchWidth, height: geometry.notchHeight)
                }
            }
            .padding(.bottom, 80)
            .frame(width: width, height: height, alignment: .top)
            .background(alignment: .top) {
                ZStack(alignment: .top) {
                    Palette.desktop
                    // The menu bar, so the silhouette of the notch reads against it.
                    (scheme == .dark ? Color.white.opacity(0.07) : .white.opacity(0.35))
                        .frame(height: geometry.hasHardwareNotch ? geometry.notchHeight : 24)
                }
            }
            .environment(\.colorScheme, scheme)
            .environment(\.drawsScrollsAsClips, true)
    }

    /// The room of the short screen in the queue previews, top to Dock.
    private static let shortScreen: CGFloat = 520

    /// `settles`: a first pass lets the view measure itself (the queue decides on what it
    /// measured), then the picture is taken.
    @MainActor
    private static func write(_ name: String, _ view: some View, to directory: URL, settles: Bool = false) throws {
        let renderer = ImageRenderer(content: view)
        renderer.scale = 2
        if settles {
            _ = renderer.cgImage
            RunLoop.main.run(until: Date().addingTimeInterval(0.2))
        }
        guard let image = renderer.cgImage else { throw Failure.render(name) }
        let bitmap = NSBitmapImageRep(cgImage: image)
        guard let data = bitmap.representation(using: .png, properties: [:]) else { throw Failure.encode(name) }
        try data.write(to: directory.appendingPathComponent(name))
        print("Wrote \(name) (\(image.width / 2)x\(image.height / 2) pt)")
    }

    // MARK: - Sample requests

    /// Invented requests and sessions, for the previews of the notch and of Réglages › Encoche.
    enum Sample {
        static let now: Int64 = 1_764_600_000_000

        static let permission = RequestView(
            id: 1,
            kind: .permission,
            label: "Portail client · Migration des tournées vers la nouvelle API",
            workspaceId: 1,
            project: "Portail client",
            session: "Migration des tournées vers la nouvelle API",
            sentence: "Claude veut lancer une commande.",
            detail: "pnpm prisma migrate deploy --schema apps/api/prisma/schema.prisma",
            questions: [],
            rules: ["Bash(pnpm prisma migrate:*) · ce projet"],
            fromSubagent: false,
            receivedAt: now - 4 * 60_000,
            tool: "Bash",
            callsign: "ATE·PORTAIL"
        )

        static let question = RequestView(
            id: 2,
            kind: .question,
            label: "Site vitrine · Export des commandes",
            workspaceId: 2,
            project: "Site vitrine",
            session: "Export des commandes",
            sentence: "Claude pose une question.",
            detail: nil,
            questions: [
                QuestionView(
                    question: "Quel format pour la colonne date de l’export ?",
                    header: "Export",
                    options: ["07/12/2026, format français", "2026-12-07, ISO 8601"],
                    multiSelect: false
                ),
            ],
            rules: [],
            fromSubagent: true,
            receivedAt: now - 60_000,
            callsign: "BRU·SITE"
        )

        static let notice = RequestView(
            id: 3,
            kind: .notice,
            label: "Bornes interactives · Mode hors ligne",
            workspaceId: 3,
            project: "Bornes interactives",
            session: "Mode hors ligne",
            sentence: "Claude attend un retour dans Cursor.",
            detail: nil,
            questions: [],
            rules: [],
            fromSubagent: false,
            receivedAt: now - 2 * 60_000,
            callsign: "ATE·BORNES"
        )

        static func extra(_ id: Int64) -> RequestView {
            RequestView(
                id: id,
                kind: .permission,
                label: "Mirador · Cœur",
                workspaceId: 4,
                project: "Mirador",
                session: "Cœur",
                sentence: "Claude veut modifier un fichier.",
                detail: "core/src/socket.rs",
                questions: [],
                rules: [],
                fromSubagent: false,
                receivedAt: now - 5 * 60_000,
                tool: "Edit",
                callsign: "MIR·COEUR"
            )
        }

        static let multiQuestion = RequestView(
            id: 4,
            kind: .question,
            label: "Mirador · Réglages",
            workspaceId: 4,
            project: "Mirador",
            session: "Réglages",
            sentence: "Claude pose 2 questions.",
            detail: nil,
            questions: [
                QuestionView(
                    question: "Quelles intégrations activer au premier lancement ?",
                    header: "Intégrations",
                    options: ["Linear", "Cursor", "VS Code", "Son à l’arrivée d’une demande"],
                    multiSelect: true
                ),
                QuestionView(
                    question: "Quel thème par défaut ?",
                    header: "Apparence",
                    options: ["Auto", "Clair", "Sombre"],
                    multiSelect: false
                ),
            ],
            rules: [],
            fromSubagent: false,
            receivedAt: now,
            callsign: "MIR·APP"
        )

        /// A long command, to see the code wrap and scroll.
        static let longCommand = RequestView(
            id: 5,
            kind: .permission,
            label: "Gestion de flotte · Archives",
            workspaceId: 5,
            project: "Gestion de flotte",
            session: "Rotation des archives",
            sentence: "Claude veut lancer une commande.",
            detail: "find ./archives -name '*.tar.gz' -mtime +30 -print0 | xargs -0 -I{} aws s3 cp {} s3://flotte-archives/$(date +%Y)/ --storage-class GLACIER && rm -f ./archives/*.tar.gz",
            questions: [],
            rules: [],
            fromSubagent: false,
            receivedAt: now - 12 * 60_000,
            tool: "Bash",
            callsign: "FLO·FLOTTE"
        )

        static let sessions = [
            SessionView(sessionId: "r1", workspaceId: 4, label: "Mirador · Diff des outils dans le chat", state: .running,
                        stateLabel: "En cours", summary: nil, lastActivityAt: now, inEditor: true, folder: "~/Code/projet",
                        callsign: "MIR·APP"),
        ]
    }
}
