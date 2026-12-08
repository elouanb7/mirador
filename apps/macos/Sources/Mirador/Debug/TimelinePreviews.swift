import AppKit
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// Day timeline, workspace page and sidebar anchors (step 2 and 3 of the redesign), and
    /// « Vue d’ensemble » with forty workspaces, by pages.
    @MainActor
    static func renderTimelinePreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let day = data.day()

        try write("window-timeline-overview-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble", height: 1720) {
                OverviewView(
                    pending: data.snapshot.pending,
                    pendingLabel: data.snapshot.pendingLabel,
                    workspaces: data.workspaces,
                    sessions: data.snapshot.sessions,
                    now: WindowSample.now,
                    onRequest: { _, _ in },
                    onOpenWorkspace: { _ in },
                    onDetect: {},
                    day: day
                )
                .pageBody
            }
        }

        // Narrow: the tokens under the timeline.
        try write("window-timeline-narrow-\(suffix).png", scheme: scheme, to: directory) {
            DaySection(day: day, width: 640)
                .padding(Theme.Space.s6)
                .frame(width: 700)
                .background(Palette.paper)
        }

        let portal = data.workspaces[0]
        try write("window-timeline-workspace-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .workspace(portal.id), title: portal.name, height: 1640) {
                WorkspacePage(
                    workspace: portal,
                    requests: data.requests(inWorkspace: portal.id),
                    sessions: data.sessions(inWorkspace: portal.id),
                    workspaces: data.workspaces,
                    now: WindowSample.now,
                    onRequest: { _, _ in },
                    onOpenSession: { _ in },
                    onNewSession: {},
                    day: data.portalDay()
                )
                .pageBody
            }
        }

        // Forty workspaces: every long list by pages, the sessions on their second page.
        let crowd = WindowSample.Crowd(data: data)
        var pages = ListPages()
        pages.show(1, of: "sessions")
        try write("window-overview-pages-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(
                data: data, snapshot: crowd.snapshot, workspaces: crowd.workspaces,
                selection: .overview, title: "Vue d’ensemble", height: 2900
            ) {
                OverviewView(
                    pending: crowd.snapshot.pending,
                    pendingLabel: crowd.snapshot.pendingLabel,
                    workspaces: crowd.workspaces,
                    sessions: crowd.snapshot.sessions,
                    now: WindowSample.now,
                    onRequest: { _, _ in },
                    onOpenWorkspace: { _ in },
                    onDetect: {},
                    day: crowd.day,
                    pages: .constant(pages)
                )
                .pageBody
            }
        }

        // A workspace with many sessions: its table by pages.
        let busy = crowd.workspaces[0]
        try write("window-workspace-pages-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(
                data: data, snapshot: crowd.snapshot, workspaces: crowd.workspaces,
                selection: .workspace(busy.id), title: busy.name, height: 1900
            ) {
                WorkspacePage(
                    workspace: busy,
                    requests: crowd.snapshot.pending.filter { $0.workspaceId == busy.id },
                    sessions: crowd.busySessions,
                    workspaces: crowd.workspaces,
                    now: WindowSample.now,
                    onRequest: { _, _ in },
                    onOpenSession: { _ in },
                    onNewSession: {},
                    day: crowd.busyDay
                )
                .pageBody
            }
        }
    }
}

// MARK: - Sample days

extension WindowSample {
    /// Milliseconds at `hour:minute` of the samples' day, on this Mac's clock.
    static func at(_ hour: Int, _ minute: Int = 0) -> Int64 {
        let date = Date(timeIntervalSince1970: Double(now) / 1000)
        let midnight = Calendar.current.startOfDay(for: date)
        return Int64(midnight.timeIntervalSince1970 * 1000) + Int64(hour * 60 + minute) * Self.minute
    }

    /// « 15:40 », now on this Mac's clock.
    static var nowLabel: String {
        let parts = Calendar.current.dateComponents([.hour, .minute], from: Date(timeIntervalSince1970: Double(now) / 1000))
        return String(format: "%d:%02d", parts.hour ?? 0, parts.minute ?? 0)
    }

    /// A stretch from `from` to `to` (« 9:05 », as hours and minutes), or to now when live.
    static func span(_ from: (Int, Int), _ to: (Int, Int)? = nil) -> TimelineSpanView {
        TimelineSpanView(start: at(from.0, from.1), end: to.map { at($0.0, $0.1) } ?? now, live: to == nil)
    }

    /// The axis of the day, 8:00 to 20:00, a tick every 2 hours.
    static func axisDay(rows: [TimelineRowView], tokens: String, cost: String, activity: String) -> DayTimelineView {
        let ranked = rows.filter { $0.tokens > 0 }.sorted { $0.tokens > $1.tokens }
        let most = Double(ranked.first?.tokens ?? 1)
        var lines = ranked.prefix(ranked.count > 8 ? 7 : 8).map { row in
            TimelineRankView(
                id: row.id, label: row.label, workspaceId: row.workspaceId, sessionId: row.sessionId,
                tokensShort: row.tokensShort, costShort: row.costShort, share: Double(row.tokens) / most)
        }
        if ranked.count > 8 {
            let rest = ranked.dropFirst(7)
            let total = rest.reduce(0) { $0 + $1.tokens }
            lines.append(TimelineRankView(
                id: "others", label: "\(rest.count) autres", workspaceId: nil, sessionId: nil,
                tokensShort: shortTokens(total), costShort: "≈\u{a0}\(String(format: "%.2f", Double(total) / 600_000).replacingOccurrences(of: ".", with: ","))\u{a0}$",
                share: min(Double(total) / most, 1)))
        }
        return DayTimelineView(
            start: at(8), end: at(20), rangeLabel: "8:00 – 20:00",
            ticks: stride(from: 8, through: 20, by: 2).map { TimelineTickView(at: at($0), label: "\($0)\u{a0}h") },
            now: now, nowLabel: nowLabel,
            rows: rows, ranked: lines,
            tokensShort: tokens, costShort: cost,
            tokensLabel: "\(tokens) tokens · \(cost) au tarif de l’API",
            activityLabel: activity
        )
    }

    /// « 4,2 M », « 860 k ».
    static func shortTokens(_ tokens: UInt64) -> String {
        if tokens >= 1_000_000 {
            return String(format: "%.1f", Double(tokens) / 1_000_000).replacingOccurrences(of: ".", with: ",") + "\u{a0}M"
        }
        return "\(tokens / 1000)\u{a0}k"
    }

    static func row(
        _ id: String, _ label: String, workspaceId: Int64? = nil, sessionId: String? = nil,
        segments: [TimelineSpanView], waits: [TimelineSpanView] = [], finishes: [Int64] = [],
        tokens: UInt64, cost: String, summary: String
    ) -> TimelineRowView {
        TimelineRowView(
            id: id, label: label, workspaceId: workspaceId, sessionId: sessionId,
            segments: segments, waits: waits, finishes: finishes, summary: summary,
            tokens: tokens, tokensShort: shortTokens(tokens), costShort: cost)
    }

    /// « Journée » of the sample « Vue d’ensemble »: one row per workspace that worked today.
    func day() -> DayTimelineView {
        let callsign = { (id: Int64) in workspaces.first { $0.id == id }?.callsign ?? "" }
        let at = Self.at
        let rows = [
            Self.row("workspace-1", callsign(1), workspaceId: 1,
                     segments: [Self.span((9, 5), (11, 40)), Self.span((13, 20))],
                     waits: [Self.span((10, 12), (10, 16)), Self.span((15, 38))],
                     finishes: [at(11, 40)],
                     tokens: 18_400_000, cost: "≈\u{a0}31,20\u{a0}$",
                     summary: "Actif 4 h 55 · 2 décisions attendues, 3 min en moyenne · 18,4 M tokens · ≈ 31,20 $"),
            Self.row("workspace-2", callsign(2), workspaceId: 2,
                     segments: [Self.span((9, 30), (10, 10)), Self.span((14, 50))],
                     waits: [Self.span((15, 39))],
                     finishes: [at(10, 10)],
                     tokens: 3_200_000, cost: "≈\u{a0}4,10\u{a0}$",
                     summary: "Actif 1 h 30 · 1 décision attendue, 1 min · 3,2 M tokens · ≈ 4,10 $"),
            Self.row("workspace-3", callsign(3), workspaceId: 3,
                     segments: [Self.span((8, 40), (12, 10)), Self.span((13, 40))],
                     waits: [Self.span((11, 2), (11, 5))],
                     finishes: [at(12, 10)],
                     tokens: 10_800_000, cost: "≈\u{a0}18,60\u{a0}$",
                     summary: "Actif 5 h 30 · 1 décision attendue, 3 min · 10,8 M tokens · ≈ 18,60 $"),
            Self.row("workspace-4", callsign(4), workspaceId: 4,
                     segments: [Self.span((10, 0), (12, 30)), Self.span((14, 0), (15, 10))],
                     finishes: [at(12, 30), at(15, 10)],
                     tokens: 4_800_000, cost: "≈\u{a0}7,40\u{a0}$",
                     summary: "Actif 3 h 40 · aucune décision attendue · 4,8 M tokens · ≈ 7,40 $"),
            Self.row("workspace-5", callsign(5), workspaceId: 5,
                     segments: [Self.span((9, 15), (9, 50))],
                     tokens: 1_100_000, cost: "≈\u{a0}1,70\u{a0}$",
                     summary: "Actif 35 min · aucune décision attendue · 1,1 M tokens · ≈ 1,70 $"),
            Self.row("workspace-8", callsign(8), workspaceId: 8,
                     segments: [Self.span((8, 20), (12, 0)), Self.span((13, 0))],
                     waits: [Self.span((9, 40), (9, 43)), Self.span((14, 2), (14, 10))],
                     finishes: [at(12, 0)],
                     tokens: 12_100_000, cost: "≈\u{a0}20,50\u{a0}$",
                     summary: "Actif 6 h 20 · 2 décisions attendues, 5 min en moyenne · 12,1 M tokens · ≈ 20,50 $"),
            Self.row("unsorted", "Non classé",
                     segments: [Self.span((15, 0), (15, 12))],
                     finishes: [at(15, 12)],
                     tokens: 200_000, cost: "≈\u{a0}0,30\u{a0}$",
                     summary: "Actif 12 min · aucune décision attendue · 0,2 M tokens · ≈ 0,30 $"),
            // The one-off sessions, apart from « Non classé ».
            Self.row("one-off", "Ponctuel",
                     segments: [Self.span((11, 10), (11, 35))],
                     finishes: [at(11, 35)],
                     tokens: 600_000, cost: "≈\u{a0}0,90\u{a0}$",
                     summary: "Actif 25 min · aucune décision attendue · 0,6 M tokens · ≈ 0,90 $"),
        ]
        return Self.axisDay(rows: rows, tokens: "51,2\u{a0}M", cost: "≈\u{a0}84,70\u{a0}$",
                            activity: "Actif 23 h 05 · 6 décisions attendues, 3 min en moyenne")
    }

    /// « Journée » of « Portail client »: one row per session.
    func portalDay() -> DayTimelineView {
        let at = Self.at
        let rows = [
            Self.row("session-s1", "Scope studio OIDC", workspaceId: 1, sessionId: "s1",
                     segments: [Self.span((13, 20), (14, 5)), Self.span((14, 30))],
                     waits: [Self.span((15, 38))],
                     tokens: 6_100_000, cost: "≈\u{a0}9,80\u{a0}$",
                     summary: "Actif 2 h 15 · 1 décision attendue, 2 min · 6,1 M tokens · ≈ 9,80 $"),
            Self.row("session-s2", "Refresh token vitrine", workspaceId: 1, sessionId: "s2",
                     segments: [Self.span((9, 5), (10, 30)), Self.span((14, 50))],
                     waits: [Self.span((10, 12), (10, 16))],
                     finishes: [at(10, 30)],
                     tokens: 9_900_000, cost: "≈\u{a0}17,30\u{a0}$",
                     summary: "Actif 2 h 15 · 1 décision attendue, 4 min · 9,9 M tokens · ≈ 17,30 $"),
            Self.row("session-s3", "Page de connexion", workspaceId: 1, sessionId: "s3",
                     segments: [Self.span((10, 40), (11, 40))],
                     finishes: [at(11, 40)],
                     tokens: 2_400_000, cost: "≈\u{a0}4,10\u{a0}$",
                     summary: "Actif 1 h · aucune décision attendue · 2,4 M tokens · ≈ 4,10 $"),
        ]
        return Self.axisDay(rows: rows, tokens: "18,4\u{a0}M", cost: "≈\u{a0}31,20\u{a0}$",
                            activity: "Actif 5 h 30 · 2 décisions attendues, 3 min en moyenne")
    }

    /// Forty invented workspaces, their sessions and requests: the lists of « Vue d’ensemble » go
    /// by pages.
    @MainActor
    struct Crowd {
        let workspaces: [WorkspaceView]
        let snapshot: CoreSnapshot
        let day: DayTimelineView
        /// The sessions of the first workspace, more than a page.
        let busySessions: [SessionView]
        let busyDay: DayTimelineView

        private static let names = [
            "Tournées", "Agenda partagé", "Archives", "Billetterie", "Boutique", "Caisse", "Catalogue",
            "Comptabilité", "Devis", "Entrepôt", "Facturation", "Fidélité", "Formulaires", "Inventaire",
            "Livraisons", "Messagerie", "Lettre d’information", "Paie", "Planning", "Réservations",
            "Stocks", "Support", "Tableau de bord", "Tarifs", "Traductions", "Vitrine", "Annuaire",
            "Badges", "Carte des sites", "Collecte", "Courrier", "Exports", "Galerie", "Imports",
            "Location", "Médiathèque", "Notes de frais", "Sondages", "Horaires", "Adhésions",
        ]
        private static let clients: [String?] = ["Coopérative du Vallon", "Atelier Nord", "Studio Bleu", "Maison Ocre", nil, "Perso"]
        private static let tasks = [
            "Export CSV des commandes", "Filtre par date", "Page de connexion", "Tests e2e du panier",
            "Migration de la base", "Relances par e-mail", "Recherche plein texte", "Import des tarifs",
            "Écran d’accueil", "Correctif du calcul de TVA", "Pagination de la liste", "Mode sombre",
        ]

        init(data: WindowSample) {
            let now = WindowSample.now
            let minute = WindowSample.minute
            // What each workspace does: three wait, eight run, six to read, two in error.
            let states: [(SessionState, String)] = (0..<Self.names.count).map { index in
                switch index {
                case 0, 7, 19: (.waiting, "En attente")
                case 1, 3, 5, 11, 14, 22, 26, 30: (.running, "En cours")
                case 2, 9, 16, 24, 28, 33: (.review, "À relire")
                case 12, 35: (.error, "Erreur")
                default: (.idle, "Au repos")
                }
            }
            let workspaces = Self.names.enumerated().map { index, name in
                let (state, label) = states[index]
                let client = Self.clients[index % Self.clients.count]
                let slug = name.lowercased().folding(options: .diacriticInsensitive, locale: nil)
                    .replacingOccurrences(of: " ", with: "-").replacingOccurrences(of: "’", with: "-")
                return WindowSample.workspace(
                    Int64(100 + index), name, client, slug,
                    state: state, label: label,
                    waiting: state == .waiting ? 1 : 0, running: state == .running ? 1 : 0,
                    lastLine: state == .idle ? "Aucune session ouverte." : "\(Self.tasks[index % Self.tasks.count]) — \(label.lowercased()).",
                    pinned: index == 4
                )
            }

            self.workspaces = workspaces

            // 43 sessions over the first workspaces, the first one with 14 of them.
            var sessions: [SessionView] = []
            for index in 0..<43 {
                let workspace = index < 14 ? workspaces[0] : workspaces[(index - 13) % workspaces.count]
                let task = Self.tasks[index % Self.tasks.count]
                let state: (SessionState, String) = index == 0 ? (.waiting, "En attente")
                    : index % 5 == 1 ? (.running, "En cours")
                    : index % 4 == 2 ? (.review, "À relire") : (.idle, "Au repos")
                let tokens = UInt64(200_000 + (index * 733_000) % 9_000_000)
                var session = SessionView(
                    sessionId: "c\(index)", workspaceId: workspace.id, label: "\(workspace.name) · \(task)",
                    state: state.0, stateLabel: state.1,
                    summary: index % 3 == 0 ? "Fait : \(task.lowercased()) · À valider : la PR." : nil,
                    lastActivityAt: now - Int64(index * 17) * minute, inEditor: state.0 != .idle,
                    folder: workspace.folders.first ?? "~/Code/projet")
                session.callsign = workspace.callsign
                session.startedAt = session.lastActivityAt - Int64(20 + index * 7) * minute
                session.tokens = SessionTokensView(
                    total: tokens, totalLabel: "\(WindowSample.shortTokens(tokens)) tokens", context: nil, contextLabel: nil,
                    detail: "", costLabel: "", costLines: [], costNote: "",
                    totalShort: WindowSample.shortTokens(tokens), contextShort: nil,
                    costShort: "≈\u{a0}\(String(format: "%.2f", Double(tokens) / 600_000).replacingOccurrences(of: ".", with: ","))\u{a0}$",
                    model: "Opus 5.5")
                sessions.append(session)
            }
            // Eight sessions no workspace covers.
            for index in 0..<8 {
                var session = SessionView(
                    sessionId: "u\(index)", workspaceId: nil, label: "Non classé · Script \(index + 1)",
                    state: index == 0 ? .running : .review, stateLabel: index == 0 ? "En cours" : "À relire",
                    summary: nil, lastActivityAt: now - Int64(30 + index * 40) * minute, inEditor: true,
                    folder: "~/Documents/outils/script-\(index + 1)")
                session.callsign = workspaceCallsign(name: "script-\(index + 1)", client: nil)
                session.startedAt = session.lastActivityAt - 25 * minute
                sessions.append(session)
            }
            let busySessions = sessions.filter { $0.workspaceId == workspaces[0].id }
            self.busySessions = busySessions

            // Six requests: more than a page of strips.
            let pending = (0..<6).map { index -> RequestView in
                var request = index % 2 == 0 ? WindowSample.permission : WindowSample.question
                let workspace = workspaces[[0, 7, 19, 0, 7, 19][index]]
                request.id = Int64(500 + index)
                request.workspaceId = workspace.id
                request.project = workspace.name
                request.label = "\(workspace.name) · \(Self.tasks[index])"
                request.session = Self.tasks[index]
                request.callsign = workspace.callsign
                request.sessionId = "c\(index)"
                request.receivedAt = now - Int64(index * 3 + 1) * minute
                return request
            }
            snapshot = CoreSnapshot(pending: pending, sessions: sessions, pendingLabel: "6 demandes", runningCount: 9)

            // Fourteen workspaces at work today: the timeline by pages, the tokens' smallest together.
            let rows = (0..<14).map { index -> TimelineRowView in
                let workspace = workspaces[index]
                let start = 8 + index % 5
                let tokens = UInt64(9_000_000 - index * 580_000)
                let live = workspace.state == .running || workspace.state == .waiting
                return WindowSample.row(
                    "workspace-\(workspace.id)", workspace.callsign, workspaceId: workspace.id,
                    segments: [WindowSample.span((start, 10 * (index % 4)), (start + 2, 5 * (index % 6))),
                               live ? WindowSample.span((14, 3 * index)) : WindowSample.span((13, 20), (14, 50))],
                    waits: workspace.state == .waiting ? [WindowSample.span((15, 30 + index % 8))] : [WindowSample.span((start + 1, 2), (start + 1, 6))],
                    finishes: [WindowSample.at(start + 2, 5 * (index % 6))],
                    tokens: tokens,
                    cost: "≈\u{a0}\(String(format: "%.2f", Double(tokens) / 600_000).replacingOccurrences(of: ".", with: ","))\u{a0}$",
                    summary: "\(workspace.name) · \(WindowSample.shortTokens(tokens)) tokens")
            }
            day = WindowSample.axisDay(rows: rows, tokens: "74,3\u{a0}M", cost: "≈\u{a0}123,80\u{a0}$",
                                       activity: "Actif 41 h 10 · 17 décisions attendues, 3 min en moyenne")

            let sessionRows = busySessions.prefix(12).enumerated().map { index, session -> TimelineRowView in
                let start = 8 + index % 9
                return WindowSample.row(
                    "session-\(session.sessionId)", Self.tasks[index % Self.tasks.count],
                    workspaceId: workspaces[0].id, sessionId: session.sessionId,
                    segments: [WindowSample.span((start, 5), (start + 1, 20))],
                    finishes: [WindowSample.at(start + 1, 20)],
                    tokens: session.tokens?.total ?? 0, cost: session.tokens?.costShort ?? "",
                    summary: session.label)
            }
            busyDay = WindowSample.axisDay(rows: sessionRows, tokens: "38,2\u{a0}M", cost: "≈\u{a0}63,70\u{a0}$",
                                           activity: "Actif 15 h 00 · 4 décisions attendues, 2 min en moyenne")
        }
    }
}
