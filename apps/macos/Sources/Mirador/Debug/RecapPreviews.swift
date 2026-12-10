import Foundation
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « Activité » (RecapPage.swift): the current week (today and the days to come, a 5-hour
    /// window at the limit), a past month (30 bars, labels thinned when narrow), the first
    /// reading of the history (empty, syncing), a past week without activity but with quota
    /// readings, the header while the history is read, and the week in a narrow window.
    @MainActor
    static func renderRecapPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        try write("recap-week-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .activity, title: "Activité", height: 1120) {
                RecapPage(recap: RecapSamples.week).pageBody
            }
        }

        try write("recap-month-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .activity, title: "Activité", height: 1160) {
                RecapPage(recap: RecapSamples.month).pageBody
            }
        }

        try write("recap-syncing-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .activity, title: "Activité", height: 560) {
                RecapPage(recap: RecapSamples.firstReading).pageBody
            }
        }

        try write("recap-empty-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .activity, title: "Activité", height: 760) {
                RecapPage(recap: RecapSamples.quietWeek).pageBody
            }
        }

        // The history still being read, with figures already there: the quiet line by the title.
        try write("recap-header-syncing-\(suffix).png", scheme: scheme, to: directory) {
            var week = RecapSamples.week
            week.syncing = true
            return RecapHeader(recap: week, onKind: { _ in }, onOffset: { _ in })
                .padding(Theme.Space.s6)
                .frame(width: 940)
                .background(Palette.paper)
        }

        // The narrowest page (the window's 560 pt): the figures on two rows, the plan under the
        // workspaces, and a month's labels one in two. The page alone: the replica's toolbar
        // does not fit so narrow.
        try write("recap-narrow-\(suffix).png", scheme: scheme, to: directory) {
            RecapPage(recap: RecapSamples.week, layoutWidth: 512).pageBody
                .frame(width: 560)
                .background(Palette.paper)
        }
        try write("recap-narrow-month-\(suffix).png", scheme: scheme, to: directory) {
            RecapDayChart(days: RecapSamples.month.days, kind: .month)
                .padding(.vertical, Theme.Space.s4)
                .padding(.horizontal, 20)
                .frame(width: 512)
                .controlPanel()
                .padding(Theme.Space.s6)
                .background(Palette.paper)
        }
    }
}

/// Plausible weeks and months, in the core's words: the week of Monday 7 December 2026 (today
/// Thursday 10), November 2026, and empty periods.
@MainActor
enum RecapSamples {
    static let costNote = "Ce que ces tokens coûteraient facturés par l'API d'Anthropic, aux tarifs publics du 1er décembre 2026. Un abonnement Claude (Pro, Max, Ultra) ne les facture pas ainsi : il compte en quotas."
    static let quotaNote = "Relevés pendant que Claude Code tourne : une fenêtre sans relevé n'apparaît pas."
    static let historyNote = "Historique depuis le 14 octobre : Mirador garde ces chiffres même après le nettoyage des conversations par Claude Code."

    /// Dollars of API for a million tokens, minutes of work for a million tokens (about).
    private static let dollarsPerMillion = 1.68
    private static let minutesPerMillion = 21.0
    private static let hour: Int64 = 3_600_000
    /// Monday 7 December 2026, 00:00 (UTC: the labels are written by hand).
    private static let weekStart: Int64 = 1_796_601_600_000
    /// Sunday 1 November 2026, 00:00.
    private static let monthStart: Int64 = weekStart - 36 * 24 * hour

    // MARK: Words

    /// « 8,4 M », « 191 M », « 600 k ».
    static func tokens(_ millions: Double) -> String {
        if millions >= 100 { return "\(Int(millions.rounded())) M" }
        if millions < 1 { return "\(Int((millions * 1000).rounded())) k" }
        return String(format: "%.1f M", millions).replacingOccurrences(of: ".", with: ",")
    }

    /// « ≈ 14,20 $ ».
    static func cost(_ dollars: Double) -> String {
        "≈ " + String(format: "%.2f $", dollars).replacingOccurrences(of: ".", with: ",")
    }

    /// « 3 h 10 », « 45 min ».
    static func active(_ minutes: Int) -> String {
        minutes < 60 ? "\(minutes) min" : "\(minutes / 60) h \(String(format: "%02d", minutes % 60))"
    }

    private static func figures(
        millions: Double, comparison: String?, minutes: Int, sessions: Int, answers: String, activeDays: Int, elapsed: Int
    ) -> [RecapFigureView] {
        [
            RecapFigureView(label: "Tokens", value: tokens(millions), detail: comparison),
            RecapFigureView(label: "Équivalent API", value: cost(millions * dollarsPerMillion), detail: nil),
            RecapFigureView(label: "Temps actif", value: active(minutes), detail: nil),
            RecapFigureView(label: "Sessions", value: "\(sessions)", detail: answers),
            RecapFigureView(label: "Jours actifs", value: "\(activeDays)", detail: "sur \(elapsed)"),
        ]
    }

    // MARK: Days

    private static let weekdays = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."]
    private static let weekdayNames = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"]

    /// `millions` nil: a day to come.
    private static func days(
        _ millions: [Double?], month: String, monthNumber: Int, firstWeekday: Int, firstDay: Int, isWeek: Bool, today: Int?
    ) -> [RecapDayView] {
        let most = millions.compactMap { $0 }.max() ?? 0
        return millions.enumerated().map { index, value in
            let day = firstDay + index
            let weekday = (firstWeekday + index) % 7
            let used = value ?? 0
            let minutes = Int(used * minutesPerMillion)
            let summary = value == nil ? "À venir"
                : used == 0 ? "Pas d'activité"
                : "\(tokens(used)) tokens · \(cost(used * dollarsPerMillion)) · actif \(active(minutes))"
            return RecapDayView(
                date: String(format: "2026-%02d-%02d", monthNumber, day),
                label: isWeek ? "\(weekdays[weekday]) \(day)" : "\(day)",
                longLabel: "\(weekdayNames[weekday]) \(day == 1 ? "1er" : "\(day)") \(month)",
                tokens: UInt64(used * 1_000_000),
                tokensShort: tokens(used),
                cost: used * dollarsPerMillion,
                costShort: cost(used * dollarsPerMillion),
                activeMinutes: UInt32(minutes),
                activeLabel: active(minutes),
                sessions: used > 0 ? UInt32(max(1, used / 2)) : 0,
                ratio: most > 0 ? used / most : 0,
                activeRatio: most > 0 ? used / most : 0,
                isToday: day == today,
                isFuture: value == nil,
                summary: summary
            )
        }
    }

    // MARK: Workspaces

    private static func workspaces(_ lines: [(String, String, Int64?, Double)]) -> [RecapWorkspaceView] {
        let most = lines.map(\.3).max() ?? 1
        return lines.map { id, label, workspaceId, millions in
            let minutes = Int(millions * minutesPerMillion)
            return RecapWorkspaceView(
                id: id, label: label, workspaceId: workspaceId,
                tokens: UInt64(millions * 1_000_000), tokensShort: tokens(millions),
                cost: millions * dollarsPerMillion, costShort: cost(millions * dollarsPerMillion),
                activeMinutes: UInt32(minutes), activeLabel: active(minutes),
                sessions: UInt32(max(1, millions / 3)), share: millions / most
            )
        }
    }

    // MARK: Quota

    private static func window(_ start: Int64, hours: Int64 = 5, peak: Double, label: String) -> RecapQuotaWindowView {
        RecapQuotaWindowView(
            start: start, end: start + hours * hour, peak: peak, percentLabel: "\(Int(peak.rounded())) %",
            label: label, reachedLimit: peak >= 99.5)
    }

    private static func quota(windows: [RecapQuotaWindowView], weeks: [RecapQuotaWindowView], emptyLabel: String? = nil, sinceLabel: String? = nil) -> RecapQuotaView {
        let peaks = windows.map(\.peak)
        let average = peaks.isEmpty ? nil : peaks.reduce(0, +) / Double(peaks.count)
        let highest = peaks.max()
        let limit = windows.count(where: \.reachedLimit)
        let count = windows.count
        return RecapQuotaView(
            title: "Forfait Claude",
            fiveHourTitle: "Fenêtres de 5 heures",
            weeklyTitle: "Quota hebdomadaire",
            windowsUsed: UInt32(count),
            averagePeak: average,
            highestPeak: highest,
            limitReached: UInt32(limit),
            windowsLabel: count == 0 ? nil : (count == 1 ? "1 fenêtre de 5 heures utilisée" : "\(count) fenêtres de 5 heures utilisées"),
            peaksLabel: average.flatMap { average in highest.map { "Pic moyen \(Int(average.rounded())) % · plus haut \(Int($0.rounded())) %" } },
            limitLabel: count == 0 ? nil : (limit == 0 ? "Limite jamais atteinte" : (limit == 1 ? "Limite atteinte dans 1 fenêtre" : "Limite atteinte dans \(limit) fenêtres")),
            windows: windows,
            weeks: weeks,
            emptyLabel: count == 0 ? emptyLabel : nil,
            sinceLabel: sinceLabel,
            note: quotaNote
        )
    }

    // MARK: Periods

    private static func view(
        kind: RecapKind, offset: Int32, label: String, first: String, last: String, hasPrevious: Bool,
        figures: [RecapFigureView], millions: Double, minutes: Int, days: [RecapDayView],
        workspaces: [RecapWorkspaceView], quota: RecapQuotaView, historyNote: String?, emptyLabel: String? = nil,
        syncing: Bool = false
    ) -> RecapView {
        let isWeek = kind == .week
        return RecapView(
            kind: kind,
            offset: offset,
            title: "Activité",
            dayLabel: "Jour",
            weekLabel: "Semaine",
            monthLabel: "Mois",
            label: label,
            firstDay: first,
            lastDay: last,
            hasPrevious: hasPrevious,
            hasNext: offset < 0,
            previousLabel: isWeek ? "Semaine précédente" : "Mois précédent",
            nextLabel: isWeek ? "Semaine suivante" : "Mois suivant",
            tokens: UInt64(millions * 1_000_000),
            tokensShort: tokens(millions),
            cost: millions * dollarsPerMillion,
            costShort: cost(millions * dollarsPerMillion),
            costNote: costNote,
            activeMinutes: UInt32(minutes),
            activeLabel: active(minutes),
            sessions: 0,
            answers: 0,
            activeDays: UInt32(days.count { $0.tokens > 0 }),
            elapsedDays: UInt32(days.count { !$0.isFuture }),
            dayCount: UInt32(days.count),
            figures: figures,
            comparison: nil,
            daysTitle: "Tokens par jour",
            days: days,
            hoursTitle: "Tokens par heure",
            hours: [],
            hasHourTokens: false,
            timelineTitle: "Fil de la journée",
            timeline: [],
            nowMinute: nil,
            workspacesTitle: "Tokens par workspace",
            workspaces: workspaces,
            quota: quota,
            historyNote: historyNote,
            emptyLabel: emptyLabel,
            syncing: syncing
        )
    }

    /// The week of 7 December 2026, today Thursday 10: three days done, today, three to come; a
    /// 5-hour window at the limit on Tuesday.
    static var week: RecapView {
        let millions: [Double?] = [8.4, 11.2, 6.1, 4.7, nil, nil, nil]
        let total = millions.compactMap { $0 }.reduce(0, +)
        let minutes = Int(total * minutesPerMillion)
        let day = 24 * hour
        let windows = [
            window(weekStart + 9 * hour, peak: 62, label: "lun. 7 · 09:00–14:00"),
            window(weekStart + 14 * hour, peak: 48, label: "lun. 7 · 14:00–19:00"),
            window(weekStart + day + 8 * hour, peak: 100, label: "mar. 8 · 08:30–13:30"),
            window(weekStart + day + 14 * hour, peak: 71, label: "mar. 8 · 14:00–19:00"),
            window(weekStart + 2 * day + 9 * hour, peak: 55, label: "mer. 9 · 09:30–14:30"),
            window(weekStart + 2 * day + 15 * hour, peak: 38, label: "mer. 9 · 15:00–20:00"),
            window(weekStart + 3 * day + 9 * hour, peak: 44, label: "jeu. 10 · 09:00–14:00"),
        ]
        let weeks = [
            window(weekStart - 4 * day + 9 * hour, hours: 168, peak: 74, label: "Semaine du 3 déc."),
            window(weekStart + 3 * day + 9 * hour, hours: 168, peak: 9, label: "Semaine du 10 déc."),
        ]
        return view(
            kind: .week, offset: 0, label: "Semaine du 7 au 13 décembre", first: "2026-12-07", last: "2026-12-13",
            hasPrevious: true,
            figures: figures(
                millions: total, comparison: "+12 % par rapport à la semaine précédente", minutes: minutes,
                sessions: 14, answers: "1 240 réponses", activeDays: 4, elapsed: 4),
            millions: total, minutes: minutes,
            days: days(millions, month: "décembre", monthNumber: 12, firstWeekday: 0, firstDay: 7, isWeek: true, today: 10),
            workspaces: workspaces([
                ("workspace-1", "ATE·PORTAIL-CLIENT", 1, 11.4),
                ("workspace-8", "MIRADOR", 8, 8.1),
                ("workspace-3", "STU·COMMISSIONS", 3, 5.2),
                ("workspace-4", "ATE·GESTION-FLOTTE", 4, 2.9),
                ("workspace-2", "ATE·BORNES", 2, 1.3),
                ("unsorted", "Non classé", nil, 0.6),
                ("others", "2 autres", nil, 0.9),
            ]),
            quota: quota(windows: windows, weeks: weeks),
            historyNote: historyNote
        )
    }

    /// November 2026, a past month: 30 bars, quiet weekends, two 5-hour windows at the limit.
    static var month: RecapView {
        let millions: [Double] = [
            0.8, 7.9, 9.6, 11.2, 6.4, 5.1, 0, 1.6, 8.8, 12.7, 10.4, 9.1, 4.3, 2.2, 0,
            6.9, 13.4, 11.8, 7.5, 6.2, 0.5, 0, 9.3, 10.9, 8.1, 12.2, 5.8, 1.1, 0, 7.4,
        ]
        let total = millions.reduce(0, +)
        let minutes = Int(total * minutesPerMillion)
        let day = 24 * hour
        var windows: [RecapQuotaWindowView] = []
        for (index, used) in millions.enumerated() where used > 0 {
            let number = index + 1
            let weekday = weekdays[(6 + index) % 7]
            let start = monthStart + Int64(index) * day
            windows.append(window(
                start + 9 * hour, peak: min(used * 6.5 + 8, 97),
                label: "\(weekday) \(number) · 09:00–14:00"))
            if used > 5 {
                let atLimit = number == 10 || number == 17
                windows.append(window(
                    start + 14 * hour, peak: atLimit ? 100 : min(used * 5 + 12, 96),
                    label: "\(weekday) \(number) · 14:30–19:30"))
            }
        }
        let weeks = [
            window(monthStart - 3 * day + 9 * hour, hours: 168, peak: 41, label: "Semaine du 29 oct."),
            window(monthStart + 4 * day + 9 * hour, hours: 168, peak: 83, label: "Semaine du 5 nov."),
            window(monthStart + 11 * day + 9 * hour, hours: 168, peak: 92, label: "Semaine du 12 nov."),
            window(monthStart + 18 * day + 9 * hour, hours: 168, peak: 100, label: "Semaine du 19 nov."),
            window(monthStart + 25 * day + 9 * hour, hours: 168, peak: 67, label: "Semaine du 26 nov."),
        ]
        return view(
            kind: .month, offset: -1, label: "Novembre 2026", first: "2026-11-01", last: "2026-11-30",
            hasPrevious: true,
            figures: figures(
                millions: total, comparison: "−8 % par rapport au mois précédent", minutes: minutes,
                sessions: 86, answers: "7 412 réponses", activeDays: millions.count { $0 > 0 }, elapsed: 30),
            millions: total, minutes: minutes,
            days: days(millions, month: "novembre", monthNumber: 11, firstWeekday: 6, firstDay: 1, isWeek: false, today: nil),
            workspaces: workspaces([
                ("workspace-1", "ATE·PORTAIL-CLIENT", 1, 58.2),
                ("workspace-8", "MIRADOR", 8, 44.7),
                ("workspace-3", "STU·COMMISSIONS", 3, 31.5),
                ("workspace-4", "ATE·GESTION-FLOTTE", 4, 21.9),
                ("workspace-2", "ATE·BORNES", 2, 14.6),
                ("workspace-5", "STU·REFONTE-SITE", 5, 9.8),
                ("unsorted", "Non classé", nil, 5.1),
                ("others", "4 autres", nil, 5.4),
            ]),
            quota: quota(windows: windows, weeks: weeks),
            historyNote: historyNote
        )
    }

    /// The first opening: nothing kept yet, the conversations being read.
    static var firstReading: RecapView {
        let millions: [Double?] = (1...31).map { $0 <= 10 ? 0 : nil }
        return view(
            kind: .month, offset: 0, label: "Décembre 2026", first: "2026-12-01", last: "2026-12-31",
            hasPrevious: false,
            figures: figures(millions: 0, comparison: nil, minutes: 0, sessions: 0, answers: "", activeDays: 0, elapsed: 10),
            millions: 0, minutes: 0,
            days: days(millions, month: "décembre", monthNumber: 12, firstWeekday: 1, firstDay: 1, isWeek: false, today: 10),
            workspaces: [],
            quota: quota(
                windows: [], weeks: [],
                emptyLabel: "Aucun quota relevé pour l'instant : Claude Code les transmet à Mirador pendant qu'il tourne."),
            historyNote: nil,
            emptyLabel: "Lecture de l'historique des conversations…",
            syncing: true
        )
    }

    /// A past week without a token, but with the plan's readings (a session kept open).
    static var quietWeek: RecapView {
        let millions: [Double?] = [0, 0, 0, 0, 0, 0, 0]
        let start = weekStart - 14 * 24 * hour
        return view(
            kind: .week, offset: -2, label: "Semaine du 23 au 29 novembre", first: "2026-11-23", last: "2026-11-29",
            hasPrevious: true,
            figures: figures(millions: 0, comparison: nil, minutes: 0, sessions: 0, answers: "", activeDays: 0, elapsed: 7),
            millions: 0, minutes: 0,
            days: days(millions, month: "novembre", monthNumber: 11, firstWeekday: 0, firstDay: 23, isWeek: true, today: nil),
            workspaces: [],
            quota: quota(
                windows: [], weeks: [window(start - 4 * 24 * hour, hours: 168, peak: 67, label: "Semaine du 19 nov.")],
                emptyLabel: "Aucun relevé de quota sur cette période."),
            historyNote: historyNote,
            emptyLabel: "Aucune activité cette semaine-là."
        )
    }
}
