import MiradorCore
import SwiftUI

// « Activité » (core `recap`): a day, a week or a month of Claude Code. Its figures, the tokens
// hour by hour and the thread of the day's workspaces (a day) or day by day (a week, a month), by
// workspace, and how the plan's windows were used. The core counts, scales and words everything
// (`RecapView`); this file only lays it out. Shapes only, nothing animates.

/// The page with its model: the reading starts when the page shows, and the period is read
/// again at every change of the core (`AppModel.reloadRecap`).
struct RecapScreen: View {
    let model: any RecapModel
    var onOpenWorkspace: (Int64) -> Void = { _ in }

    var body: some View {
        let state = model.recap
        RecapPage(
            recap: state.view,
            onKind: { kind in model.showRecap(kind: kind, offset: 0) },
            onOffset: { offset in model.showRecap(kind: state.kind, offset: offset) },
            onOpenWorkspace: onOpenWorkspace
        )
        .onAppear { model.openRecap() }
        .onDisappear { model.closeRecap() }
    }
}

/// « Activité »: the period and its controls, the figures, « Tokens par heure » and « Fil de la
/// journée » (a day) or « Tokens par jour » (a week, a month), then « Tokens par workspace » beside
/// « Forfait Claude » (under it when the page is narrow), and the notes.
struct RecapPage: View {
    let recap: RecapView?
    /// « Jour » / « Semaine » / « Mois »: the current one of that kind.
    var onKind: (RecapKind) -> Void = { _ in }
    /// The arrows: the offset asked for.
    var onOffset: (Int32) -> Void = { _ in }
    /// A line of « Tokens par workspace »: that workspace's page.
    var onOpenWorkspace: (Int64) -> Void = { _ in }

    /// The page's width when known beforehand (the previews: the renderer draws only once).
    var layoutWidth: CGFloat?

    @State private var measuredWidth: CGFloat = 1100

    private var width: CGFloat { layoutWidth ?? measuredWidth }

    /// Below it, « Forfait Claude » goes under « Tokens par workspace ».
    private static let sideBySideWidth: CGFloat = 860
    private static let quotaWidth: CGFloat = 320
    /// « Forfait Claude » on its own row: no wider than this (its strip and gauges stay short).
    private static let quotaAloneWidth: CGFloat = 560
    /// Below it, « Fil de la journée » leaves its active time to « Tokens par workspace »: the
    /// day's track keeps the room.
    private static let threadActiveWidth: CGFloat = 720

    var body: some View {
        WindowPage {
            header
        } content: {
            content
        }
    }

    /// The page without its scroll view, for the previews.
    var pageBody: some View {
        WindowPage {
            header
        } content: {
            content
        }
        .pageBody
    }

    @ViewBuilder
    private var header: some View {
        if let recap {
            RecapHeader(recap: recap, onKind: onKind, onOffset: onOffset)
        }
    }

    @ViewBuilder
    private var content: some View {
        if let recap {
            VStack(alignment: .leading, spacing: 0) {
                // The width offered to the page, whatever its content asks for.
                Color.clear
                    .frame(maxWidth: .infinity)
                    .frame(height: 0)
                    .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { measuredWidth = $0 }
                VStack(alignment: .leading, spacing: Theme.Space.s8) {
                    if let empty = recap.emptyLabel {
                        RecapEmptyPanel(text: empty)
                        if recap.quota.hasWindows {
                            quotaSection(recap.quota)
                                .frame(maxWidth: Self.quotaAloneWidth, alignment: .leading)
                        }
                    } else {
                        RecapFigures(figures: recap.figures, costNote: recap.costNote, width: width)
                        if recap.kind == .day {
                            hoursSection(recap)
                            if !recap.timeline.isEmpty {
                                timelineSection(recap)
                            }
                        } else {
                            daysSection(recap)
                        }
                        workspacesAndQuota(recap)
                    }
                    if let note = recap.historyNote {
                        HelpText(note)
                    }
                }
            }
        }
    }

    private func daysSection(_ recap: RecapView) -> some View {
        ControlSection(title: recap.daysTitle) {
            RecapDayChart(days: recap.days, kind: recap.kind, title: recap.daysTitle)
                .padding(.top, Theme.Space.s4)
                .padding(.bottom, 14)
                .padding(.horizontal, 20)
                .frame(maxWidth: .infinity)
                .controlPanel()
        }
    }

    private func hoursSection(_ recap: RecapView) -> some View {
        ControlSection(title: recap.hoursTitle) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                RecapHourChart(hours: recap.hours, hasTokens: recap.hasHourTokens, title: recap.hoursTitle)
                if !recap.hasHourTokens {
                    // A day kept before Mirador counted its hours: the bars are its active time.
                    Text(tr("Ce jour-là ne détaille pas ses tokens heure par heure : les barres montrent le temps actif."))
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(.top, Theme.Space.s4)
            .padding(.bottom, 14)
            .padding(.horizontal, 20)
            .frame(maxWidth: .infinity, alignment: .leading)
            .controlPanel()
        }
    }

    private func timelineSection(_ recap: RecapView) -> some View {
        ControlSection(title: recap.timelineTitle) {
            RecapDayThread(
                rows: recap.timeline,
                hours: recap.hours,
                nowMinute: recap.nowMinute,
                showsActive: width >= Self.threadActiveWidth,
                onOpenWorkspace: onOpenWorkspace
            )
        }
    }

    @ViewBuilder
    private func workspacesAndQuota(_ recap: RecapView) -> some View {
        if recap.workspaces.isEmpty {
            quotaSection(recap.quota)
                .frame(maxWidth: Self.quotaAloneWidth, alignment: .leading)
        } else if width >= Self.sideBySideWidth {
            HStack(alignment: .top, spacing: Theme.Space.s4) {
                workspacesSection(recap)
                quotaSection(recap.quota)
                    .frame(width: Self.quotaWidth)
            }
        } else {
            VStack(alignment: .leading, spacing: Theme.Space.s8) {
                workspacesSection(recap)
                quotaSection(recap.quota)
                    .frame(maxWidth: Self.quotaAloneWidth, alignment: .leading)
            }
        }
    }

    private func workspacesSection(_ recap: RecapView) -> some View {
        ControlSection(title: recap.workspacesTitle) {
            RecapWorkspaceTable(lines: recap.workspaces, costNote: recap.costNote, onOpenWorkspace: onOpenWorkspace)
        }
    }

    private func quotaSection(_ quota: RecapQuotaView) -> some View {
        ControlSection(title: quota.title) {
            RecapQuotaPanel(quota: quota)
        }
    }
}

// MARK: - Header

/// The period in words at the left, a quiet line while the history is read; « Jour | Semaine |
/// Mois » and the arrows at the right.
struct RecapHeader: View {
    let recap: RecapView
    let onKind: (RecapKind) -> Void
    let onOffset: (Int32) -> Void

    /// The core's own words when the page is empty for that reason: said once, there.
    private var syncingLine: String? {
        guard recap.syncing else { return nil }
        let words = tr("Lecture de l'historique des conversations…")
        return recap.emptyLabel == words ? nil : words
    }

    var body: some View {
        HStack(alignment: .center, spacing: Theme.Space.s3) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                Text(recap.label)
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .accessibilityAddTraits(.isHeader)
                if let syncingLine {
                    Text(syncingLine)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
            }
            Spacer(minLength: Theme.Space.s3)
            SegmentedControl(
                label: tr("Période"),
                options: [
                    (RecapKind.day, recap.dayLabel),
                    (RecapKind.week, recap.weekLabel),
                    (RecapKind.month, recap.monthLabel),
                ],
                selection: recap.kind,
                onSelect: onKind
            )
            HStack(spacing: Theme.Space.s1) {
                arrow("chevron.left", words: recap.previousLabel, isEnabled: recap.hasPrevious) {
                    onOffset(recap.offset - 1)
                }
                arrow("chevron.right", words: recap.nextLabel, isEnabled: recap.hasNext) {
                    onOffset(recap.offset + 1)
                }
            }
        }
    }

    private func arrow(_ symbol: String, words: String, isEnabled: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 12, weight: .semibold))
                .frame(width: 14)
        }
        .buttonStyle(.window(.secondary))
        .disabled(!isEnabled)
        .fixedSize()
        .help(words)
        .accessibilityLabel(words)
    }
}

// MARK: - Figures

/// The head of the page, in ruled boxes on one panel: label, value, the line under it. Five in
/// a row; three, then two, when the page is narrow.
struct RecapFigures: View {
    let figures: [RecapFigureView]
    /// What « Équivalent API » means, on its box.
    var costNote = ""
    /// The page's width.
    var width: CGFloat

    /// The core's order: tokens, API equivalent, active time, sessions, active days.
    private static let costIndex = 1

    var body: some View {
        let columns = width >= 720 ? max(figures.count, 1) : 3
        let rows = stride(from: 0, to: figures.count, by: columns).map { start in
            Array(figures.indices[start..<min(start + columns, figures.count)])
        }
        VStack(spacing: 0) {
            ForEach(rows.indices, id: \.self) { row in
                if row > 0 {
                    Rectangle().fill(Palette.line).frame(height: 1)
                }
                HStack(spacing: 0) {
                    ForEach(0..<columns, id: \.self) { column in
                        if column > 0 {
                            Rectangle().fill(Palette.line).frame(width: 1)
                        }
                        if column < rows[row].count {
                            cell(rows[row][column])
                        } else {
                            Color.clear.frame(maxWidth: .infinity)
                        }
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
            }
        }
        .controlPanel()
    }

    private func cell(_ index: Int) -> some View {
        let figure = figures[index]
        return VStack(alignment: .leading, spacing: 6) {
            Text(figure.label)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
            Text(figure.value)
                .font(.system(size: 24, weight: .semibold))
                .monospacedDigit()
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
            if let detail = figure.detail, !detail.isEmpty {
                Text(detail)
                    .font(.system(size: 11))
                    .monospacedDigit()
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(2)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, 14)
        .padding(.horizontal, Theme.Space.s4)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .contentShape(Rectangle())
        .help(index == Self.costIndex ? costNote : "")
        .accessibilityElement(children: .combine)
    }
}

// MARK: - Tokens par jour

/// One bar per day, as tall as its tokens against the busiest day's, on a faint track: today in
/// the accent, the others neutral, the days to come an empty track. The day under each bar (one
/// in two, or fewer, when a month's would touch), the tokens over it (every day of a week, the
/// busiest of a month). Each day tells its figures on hover.
struct RecapDayChart: View {
    let days: [RecapDayView]
    let kind: RecapKind
    /// « Tokens par jour », for the screen reader.
    var title = ""

    @State private var width: CGFloat = 800

    static let trackHeight: CGFloat = 168
    private static let lineHeight: CGFloat = 14
    /// Between the bars and their words.
    private static let gap: CGFloat = 6

    var body: some View {
        let slot = width / CGFloat(max(days.count, 1))
        let barWidth = Self.barWidth(slot: slot, kind: kind)
        let labelled = Self.labelled(days, slot: slot, kind: kind)
        let valued = Self.valued(days, kind: kind)
        HStack(alignment: .bottom, spacing: 0) {
            ForEach(Array(days.enumerated()), id: \.element.date) { index, day in
                column(day, barWidth: barWidth, showsLabel: labelled.contains(index), showsValue: valued.contains(index))
            }
        }
        .frame(maxWidth: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }

    private func column(_ day: RecapDayView, barWidth: CGFloat, showsLabel: Bool, showsValue: Bool) -> some View {
        VStack(spacing: Self.gap) {
            Overhanging {
                Text(showsValue ? day.tokensShort : "")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(day.isToday ? Palette.ink : Palette.ink3)
            }
            .frame(height: Self.lineHeight)
            track(day, barWidth: barWidth)
            Overhanging {
                Text(showsLabel ? day.label : "")
                    .font(.system(size: 11, weight: day.isToday ? .semibold : .regular))
                    .monospacedDigit()
                    .foregroundStyle(day.isToday ? Palette.ink : Palette.ink3)
                    .opacity(day.isFuture ? 0.6 : 1)
            }
            .frame(height: Self.lineHeight)
        }
        .frame(maxWidth: .infinity)
        .contentShape(Rectangle())
        .help("\(day.longLabel) · \(day.summary)")
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(day.longLabel), \(day.summary)")
    }

    private func track(_ day: RecapDayView, barWidth: CGFloat) -> some View {
        let shape = RoundedRectangle(cornerRadius: min(barWidth / 2, 4), style: .continuous)
        let height = day.isFuture ? 0 : Self.barHeight(day)
        return shape
            .fill(Palette.grid)
            .frame(width: barWidth, height: Self.trackHeight)
            .overlay(alignment: .bottom) {
                if height > 0 {
                    shape
                        .fill(day.isToday ? Palette.run : Palette.segmentLive)
                        .frame(height: height)
                }
            }
    }

    /// The day's share of the track; a sliver at least when it used a token.
    private static func barHeight(_ day: RecapDayView) -> CGFloat {
        guard day.tokens > 0 else { return 0 }
        return max(trackHeight * CGFloat(min(max(day.ratio, 0), 1)), 3)
    }

    /// Wide enough to read in a month, never a block in a week.
    static func barWidth(slot: CGFloat, kind: RecapKind) -> CGFloat {
        switch kind {
        case .week, .day: min(max(slot * 0.4, 12), 40)
        case .month: min(max(slot * 0.58, 3), 18)
        }
    }

    /// The days whose label shows: all when they fit, else one every `step`, today always (its
    /// neighbours then make room).
    static func labelled(_ days: [RecapDayView], slot: CGFloat, kind: RecapKind) -> Set<Int> {
        // « lun. 7 » in a week, « 30 » in a month, and some air.
        let widest: CGFloat = kind == .week ? 44 : 16
        let step = max(1, Int(((widest + 6) / max(slot, 1)).rounded(.up)))
        var shown = Set(stride(from: 0, to: days.count, by: step))
        if step > 1, let today = days.firstIndex(where: \.isToday) {
            shown = shown.filter { abs($0 - today) >= step }
            shown.insert(today)
        }
        return shown
    }

    /// The days whose tokens show over the bar: every day that used some in a week, the busiest
    /// in a month (the scale of the others).
    static func valued(_ days: [RecapDayView], kind: RecapKind) -> Set<Int> {
        let used = days.indices.filter { !days[$0].isFuture && days[$0].tokens > 0 }
        switch kind {
        case .week, .day:
            return Set(used)
        case .month:
            guard let busiest = used.max(by: { days[$0].tokens < days[$1].tokens }) else { return [] }
            return [busiest]
        }
    }
}

/// A word centered on its column, free to run past it (the column keeps its width).
private struct Overhanging<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        content
            .fixedSize()
            .frame(width: 0)
            .frame(maxWidth: .infinity)
    }
}

// MARK: - Tokens par heure

/// A day's 24 hours, as « Tokens par jour » draws a week's days: a bar as tall as the hour's tokens
/// against the busiest hour's (its active minutes when the day does not tell its tokens by the
/// hour), on a faint track; the hour now in the accent, the hours to come an empty track. The
/// hour under every third bar, the busiest hour's figure over its bar. Each hour tells its
/// figures on hover.
struct RecapHourChart: View {
    let hours: [RecapHourView]
    /// False for a day kept before Mirador counted its hours: the bars are the active minutes.
    var hasTokens = true
    /// « Tokens par heure », for the screen reader.
    var title = ""

    @State private var width: CGFloat = 800

    private static let lineHeight: CGFloat = 14
    private static let gap: CGFloat = 6
    /// 0 h, 3 h, 6 h…
    private static let labelStep: UInt32 = 3

    var body: some View {
        let slot = width / CGFloat(max(hours.count, 1))
        let barWidth = min(max(slot * 0.58, 3), 18)
        let busiest = busiestHour
        HStack(alignment: .bottom, spacing: 0) {
            ForEach(hours, id: \.hour) { hour in
                column(hour, barWidth: barWidth, showsValue: hour.hour == busiest)
            }
        }
        .frame(maxWidth: .infinity)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }

    private func column(_ hour: RecapHourView, barWidth: CGFloat, showsValue: Bool) -> some View {
        VStack(spacing: Self.gap) {
            Overhanging {
                Text(showsValue ? value(hour) : "")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(hour.isNow ? Palette.ink : Palette.ink3)
            }
            .frame(height: Self.lineHeight)
            track(hour, barWidth: barWidth)
            Overhanging {
                Text(hour.hour % Self.labelStep == 0 ? hour.label : "")
                    .font(.system(size: 11, weight: hour.isNow ? .semibold : .regular))
                    .monospacedDigit()
                    .foregroundStyle(hour.isNow ? Palette.ink : Palette.ink3)
                    .opacity(hour.isFuture ? 0.6 : 1)
            }
            .frame(height: Self.lineHeight)
        }
        .frame(maxWidth: .infinity)
        .contentShape(Rectangle())
        .help(hour.summary)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(hour.summary)
    }

    private func track(_ hour: RecapHourView, barWidth: CGFloat) -> some View {
        let shape = RoundedRectangle(cornerRadius: min(barWidth / 2, 4), style: .continuous)
        let height = hour.isFuture ? 0 : barHeight(hour)
        return shape
            .fill(Palette.grid)
            .frame(width: barWidth, height: RecapDayChart.trackHeight)
            .overlay(alignment: .bottom) {
                if height > 0 {
                    shape
                        .fill(hour.isNow ? Palette.run : Palette.segmentLive)
                        .frame(height: height)
                }
            }
    }

    /// The hour's share of the track; a sliver at least when it worked.
    private func barHeight(_ hour: RecapHourView) -> CGFloat {
        let (used, ratio) = hasTokens
            ? (hour.tokens > 0, hour.ratio)
            : (hour.activeMinutes > 0, hour.activeRatio)
        guard used else { return 0 }
        return max(RecapDayChart.trackHeight * CGFloat(min(max(ratio, 0), 1)), 3)
    }

    /// Over the busiest bar: its tokens, or its active time without them.
    private func value(_ hour: RecapHourView) -> String {
        hasTokens ? hour.tokensShort : hour.activeLabel
    }

    /// The tallest bar: the scale of the others.
    private var busiestHour: UInt32? {
        let past = hours.filter { !$0.isFuture }
        let busiest = hasTokens
            ? past.filter { $0.tokens > 0 }.max { $0.tokens < $1.tokens }
            : past.filter { $0.activeMinutes > 0 }.max { $0.activeMinutes < $1.activeMinutes }
        return busiest?.hour
    }
}

// MARK: - Fil de la journée

/// « Fil de la journée »: a line per workspace at work that day, in the order they started, laid
/// out as « Tokens par workspace »: the callsign in the sunken column, the day's 24 hours as a
/// track with the workspace's stretches at work (the overview's « Journée » segments), its active
/// time and its tokens. The hours over the track, a faint line every six hours, and today the
/// « now » line. A line with a workspace opens its page.
struct RecapDayThread: View {
    let rows: [RecapTimelineRowView]
    /// The day's hours, for their labels on the axis.
    let hours: [RecapHourView]
    /// Today, the local minute now.
    var nowMinute: UInt32?
    /// False on a narrow page: the active time is in « Tokens par workspace » under it.
    var showsActive = true
    var onOpenWorkspace: (Int64) -> Void = { _ in }

    static let labelWidth = RecapWorkspaceTable.labelWidth
    static let activeWidth: CGFloat = RecapWorkspaceTable.activeWidth
    static let tokensWidth: CGFloat = RecapWorkspaceTable.tokensWidth
    static let rowHeight: CGFloat = 36
    /// Between the track and the columns at its sides: 0 h and 24 h center on its ends.
    static let trackInset: CGFloat = Theme.Space.s4
    /// After the last column, as in « Tokens par workspace ».
    static let trailing: CGFloat = Theme.Space.s1
    static let minutesPerDay: CGFloat = 1440
    /// The hours named on the axis, a faint line at those between.
    static let axisHours: [UInt32] = [0, 6, 12, 18, 24]

    /// The figures' columns after the track, and the room after them.
    private var figuresWidth: CGFloat {
        Self.tokensWidth + (showsActive ? Self.activeWidth : 0) + Self.trailing
    }

    var body: some View {
        VStack(spacing: 0) {
            axis
            VStack(spacing: 0) {
                ForEach(rows, id: \.id) { row in
                    Rectangle().fill(Palette.line).frame(height: 1)
                    RecapThreadRow(
                        row: row,
                        showsActive: showsActive,
                        onOpen: row.workspaceId.map { id in { onOpenWorkspace(id) } }
                    )
                }
            }
            .background {
                RecapThreadLines(minutes: Self.axisHours.dropFirst().dropLast().map { $0 * 60 }, figuresWidth: figuresWidth)
                    .fill(Palette.grid)
                    .accessibilityHidden(true)
            }
            .overlay {
                if let nowMinute {
                    RecapThreadLines(minutes: [nowMinute], figuresWidth: figuresWidth)
                        .fill(Palette.ink.opacity(0.5))
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
            }
        }
        .background(alignment: .leading) {
            SunkenFill().frame(width: Self.labelWidth)
        }
        .controlPanel()
    }

    /// The hours over the track, « Temps actif » and « Tokens » over their columns.
    private var axis: some View {
        HStack(spacing: 0) {
            Spacer(minLength: Self.labelWidth)
            TimelineAxisLayout(inset: Self.trackInset) {
                ForEach(Self.axisHours, id: \.self) { hour in
                    Text(hourLabel(hour))
                        .font(.system(size: 11))
                        .monospacedDigit()
                        .foregroundStyle(Palette.ink3)
                        .fixedSize()
                        .layoutValue(key: TimelineFraction.self, value: CGFloat(hour) / 24)
                }
            }
            .frame(maxWidth: .infinity)
            if showsActive {
                title(tr("Temps actif"), width: Self.activeWidth)
            }
            title(tr("Tokens"), width: Self.tokensWidth)
        }
        .padding(.trailing, Self.trailing)
        .frame(height: 30)
        .accessibilityHidden(true)
    }

    /// « 6 h » as the core writes it; « 24 h », the end of the day, is not one of its hours.
    private func hourLabel(_ hour: UInt32) -> String {
        hours.first { $0.hour == hour }?.label ?? tr("\(hour) h", context: "heure du jour")
    }

    private func title(_ words: String, width: CGFloat) -> some View {
        Text(words)
            .font(.system(size: 11))
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: width, alignment: .trailing)
    }
}

private struct RecapThreadRow: View {
    let row: RecapTimelineRowView
    let showsActive: Bool
    /// nil for « Non classé ».
    let onOpen: (() -> Void)?

    @State private var isHovered = false

    private static let segmentHeight: CGFloat = 10
    /// Narrower than this, a stretch is widened: a minute of work stays visible.
    private static let shortestSegment: CGFloat = 2
    /// The room a stretch's help answers in, however short it is.
    private static let shortestTarget: CGFloat = 8

    var body: some View {
        HStack(spacing: 0) {
            label
                .padding(.horizontal, Theme.Space.s3)
                .frame(width: RecapDayThread.labelWidth, alignment: .leading)
            track
                .padding(.horizontal, RecapDayThread.trackInset)
                .frame(maxWidth: .infinity)
            if showsActive {
                figure(row.activeLabel, width: RecapDayThread.activeWidth, ink: Palette.ink3)
            }
            figure(row.tokensShort, width: RecapDayThread.tokensWidth, ink: Palette.ink)
        }
        .padding(.trailing, RecapDayThread.trailing)
        .frame(height: RecapDayThread.rowHeight)
        .background(isHovered && onOpen != nil ? Palette.hover : .clear)
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .onTapGesture { onOpen?() }
        .help(onOpen == nil ? "" : tr("Ouvrir la page du workspace"))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("\(row.label), \(row.tokensShort) tokens, actif \(row.activeLabel) : \(row.segments.map(\.label).joined(separator: ", "))"))
        .accessibilityAddTraits(onOpen == nil ? [] : .isButton)
    }

    /// A workspace by its callsign; « Non classé » in words.
    @ViewBuilder
    private var label: some View {
        if row.workspaceId == nil {
            Text(row.label)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
        } else {
            CallsignText(row.label)
                .foregroundStyle(Palette.ink2)
                .truncationMode(.middle)
        }
    }

    /// The stretches at work, placed on the day's minutes; each tells its hours on hover.
    private var track: some View {
        GeometryReader { geometry in
            let scale = geometry.size.width / RecapDayThread.minutesPerDay
            ForEach(row.segments, id: \.startMinute) { segment in
                let left = CGFloat(segment.startMinute) * scale
                let width = max(CGFloat(segment.endMinute - segment.startMinute) * scale, Self.shortestSegment)
                let target = max(width, Self.shortestTarget)
                RoundedRectangle(cornerRadius: 3, style: .continuous)
                    .fill(Palette.segmentLive)
                    .frame(width: width, height: Self.segmentHeight)
                    .frame(width: target, height: geometry.size.height)
                    .contentShape(Rectangle())
                    .help(segment.label)
                    .position(x: left + width / 2, y: geometry.size.height / 2)
            }
        }
    }

    private func figure(_ text: String, width: CGFloat, ink: Color) -> some View {
        Text(text)
            .font(.system(size: 12, design: .monospaced))
            .foregroundStyle(ink)
            .lineLimit(1)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: width, alignment: .trailing)
    }
}

/// Vertical lines, 1 pt, at minutes of the day across the thread's track (the same span as its
/// rows' tracks: after the label column, before the figures).
private struct RecapThreadLines: Shape {
    let minutes: [UInt32]
    /// The figures' columns at the right, and the room after them.
    let figuresWidth: CGFloat

    func path(in rect: CGRect) -> Path {
        let left = rect.minX + RecapDayThread.labelWidth + RecapDayThread.trackInset
        let right = rect.maxX - figuresWidth - RecapDayThread.trackInset
        guard right > left else { return Path() }
        var path = Path()
        for minute in minutes {
            let x = left + (right - left) * CGFloat(min(minute, 1440)) / RecapDayThread.minutesPerDay
            path.addRect(CGRect(x: x.rounded(.down), y: rect.minY, width: 1, height: rect.height))
        }
        return path
    }
}

// MARK: - Tokens par workspace

/// The workspaces, most tokens first: the callsign column sunken, a thin bar of its share, its
/// tokens, their API price, its active time. A line with a workspace opens its page.
struct RecapWorkspaceTable: View {
    let lines: [RecapWorkspaceView]
    var costNote = ""
    var onOpenWorkspace: (Int64) -> Void = { _ in }

    static let labelWidth: CGFloat = StripTab.width
    static let tokensWidth: CGFloat = 72
    static let costWidth: CGFloat = 104
    static let activeWidth: CGFloat = 96

    var body: some View {
        VStack(spacing: 0) {
            columnTitles
            ForEach(Array(lines.enumerated()), id: \.element.id) { index, line in
                Rectangle().fill(Palette.line).frame(height: 1)
                RecapWorkspaceRow(
                    line: line,
                    isFirst: index == 0,
                    costNote: costNote,
                    onOpen: line.workspaceId.map { id in { onOpenWorkspace(id) } }
                )
            }
        }
        .background(alignment: .leading) {
            SunkenFill().frame(width: Self.labelWidth)
        }
        .controlPanel()
    }

    /// « Tokens · Équivalent API · Temps actif » over the figures.
    private var columnTitles: some View {
        HStack(spacing: 0) {
            Spacer(minLength: Self.labelWidth)
            title(tr("Tokens"), width: Self.tokensWidth)
            title(tr("Équivalent API"), width: Self.costWidth)
                .help(costNote)
            title(tr("Temps actif"), width: Self.activeWidth)
        }
        .padding(.trailing, Theme.Space.s1)
        .frame(height: 30)
        .accessibilityHidden(true)
    }

    private func title(_ words: String, width: CGFloat) -> some View {
        Text(words)
            .font(.system(size: 11))
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: width, alignment: .trailing)
    }
}

private struct RecapWorkspaceRow: View {
    let line: RecapWorkspaceView
    let isFirst: Bool
    let costNote: String
    /// nil for « Non classé » and « 4 autres ».
    let onOpen: (() -> Void)?

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 0) {
            label
                .padding(.horizontal, Theme.Space.s3)
                .frame(width: RecapWorkspaceTable.labelWidth, alignment: .leading)
            ZStack(alignment: .leading) {
                Capsule().fill(Palette.grid)
                RecapShareBar(share: line.share)
                    .fill(isFirst ? Palette.ink2 : Palette.segmentLive)
            }
            .frame(height: 4)
            .padding(.horizontal, Theme.Space.s4)
            .frame(maxWidth: .infinity)
            figure(line.tokensShort, width: RecapWorkspaceTable.tokensWidth, ink: Palette.ink)
            figure(line.costShort, width: RecapWorkspaceTable.costWidth, ink: Palette.ink2)
            figure(line.activeLabel, width: RecapWorkspaceTable.activeWidth, ink: Palette.ink3)
        }
        .padding(.trailing, Theme.Space.s1)
        .frame(height: 40)
        .background(isHovered && onOpen != nil ? Palette.hover : .clear)
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .onTapGesture { onOpen?() }
        .help(onOpen == nil ? "" : tr("Ouvrir la page du workspace"))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("\(line.label), \(line.tokensShort) tokens, \(line.costShort), actif \(line.activeLabel)"))
        .accessibilityAddTraits(onOpen == nil ? [] : .isButton)
    }

    /// A workspace by its callsign; « Non classé » and « 4 autres » in words.
    @ViewBuilder
    private var label: some View {
        if line.workspaceId == nil {
            Text(line.label)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
        } else {
            CallsignText(line.label)
                .foregroundStyle(Palette.ink2)
                .truncationMode(.middle)
        }
    }

    private func figure(_ text: String, width: CGFloat, ink: Color) -> some View {
        Text(text)
            .font(.system(size: 12, design: .monospaced))
            .foregroundStyle(ink)
            .lineLimit(1)
            .padding(.horizontal, Theme.Space.s3)
            .frame(width: width, alignment: .trailing)
    }
}

/// A bar `share` of the width long, rounded; a sliver at least so the smallest still shows.
private struct RecapShareBar: Shape {
    let share: Double

    func path(in rect: CGRect) -> Path {
        let width = max(rect.width * min(max(share, 0), 1), rect.height)
        return Path(roundedRect: CGRect(x: rect.minX, y: rect.minY, width: width, height: rect.height), cornerRadius: rect.height / 2)
    }
}

// MARK: - Forfait Claude

/// How the period used the plan: its 5-hour windows as a strip of peaks (the ones that reached
/// the limit in the signal color) with their figures in words, then the weeks as gauges; the
/// note on where the readings come from at the foot.
struct RecapQuotaPanel: View {
    let quota: RecapQuotaView

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            fiveHours
            if !quota.weeks.isEmpty {
                weeks
            }
            Text(quota.note)
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, Theme.Space.s4)
        .padding(.horizontal, 20)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .controlPanel()
    }

    private var fiveHours: some View {
        VStack(alignment: .leading, spacing: 10) {
            subtitle(quota.fiveHourTitle)
            if quota.windows.isEmpty {
                if let empty = quota.emptyLabel {
                    quiet(empty)
                }
            } else {
                RecapQuotaStrip(windows: quota.windows)
                VStack(alignment: .leading, spacing: 3) {
                    if let used = quota.windowsLabel {
                        Text(used)
                            .font(.system(size: 12))
                            .monospacedDigit()
                            .foregroundStyle(Palette.ink2)
                    }
                    if let peaks = quota.peaksLabel {
                        quiet(peaks)
                    }
                    if let limit = quota.limitLabel {
                        HStack(spacing: 6) {
                            if quota.limitReached > 0 {
                                // The strip's mark for a window that reached the limit.
                                RoundedRectangle(cornerRadius: 1, style: .continuous)
                                    .fill(Palette.signal)
                                    .frame(width: 3, height: 10)
                                    .accessibilityHidden(true)
                            }
                            quiet(limit)
                        }
                    }
                }
            }
            if let since = quota.sinceLabel {
                Text(since)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var weeks: some View {
        VStack(alignment: .leading, spacing: 10) {
            subtitle(quota.weeklyTitle)
            ForEach(quota.weeks, id: \.start) { week in
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                        Text(week.label)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink)
                            .lineLimit(1)
                        Spacer(minLength: Theme.Space.s2)
                        Text(week.percentLabel)
                            .font(.system(size: 12, design: .monospaced))
                            .foregroundStyle(week.reachedLimit ? Palette.signalText : Palette.ink)
                            .fixedSize()
                    }
                    UsageBar(fraction: week.peak / 100, tint: week.reachedLimit ? Palette.signal : Palette.ink2)
                }
                .accessibilityElement(children: .combine)
            }
        }
    }

    private func subtitle(_ words: String) -> some View {
        Text(words)
            .font(.system(size: 12, weight: .medium))
            .foregroundStyle(Palette.ink2)
            .accessibilityAddTraits(.isHeader)
    }

    private func quiet(_ words: String) -> some View {
        Text(words)
            .font(.system(size: 12))
            .monospacedDigit()
            .foregroundStyle(Palette.ink3)
            .fixedSize(horizontal: false, vertical: true)
    }
}

/// The 5-hour windows, oldest first: a small bar each, as tall as its peak on a faint track,
/// `signal` when it reached the limit. Narrower bars when there are many.
private struct RecapQuotaStrip: View {
    let windows: [RecapQuotaWindowView]

    @State private var width: CGFloat = 280

    private static let height: CGFloat = 40

    var body: some View {
        let slot = width / CGFloat(max(windows.count, 1))
        let gap: CGFloat = slot >= 9 ? 3 : (slot >= 5 ? 2 : 1)
        let bar = min(max(slot - gap, 1), 12)
        HStack(alignment: .bottom, spacing: gap) {
            ForEach(windows, id: \.start) { window in
                windowBar(window, width: bar)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
    }

    private func windowBar(_ window: RecapQuotaWindowView, width: CGFloat) -> some View {
        let shape = RoundedRectangle(cornerRadius: min(width / 2, 2), style: .continuous)
        let height = max(Self.height * CGFloat(min(max(window.peak, 0), 100)) / 100, 2)
        return shape
            .fill(Palette.grid)
            .frame(width: width, height: Self.height)
            .overlay(alignment: .bottom) {
                shape
                    .fill(window.reachedLimit ? Palette.signal : Palette.segmentLive)
                    .frame(height: height)
            }
            .contentShape(Rectangle())
            .help("\(window.label) · \(window.percentLabel)")
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(window.label), \(window.percentLabel)")
    }
}

// MARK: - Empty

/// A period without activity, or the history still being read: the core's sentence, alone.
private struct RecapEmptyPanel: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.bodyText)
            .foregroundStyle(Palette.ink2)
            .multilineTextAlignment(.center)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 20)
            .frame(maxWidth: .infinity, minHeight: 160)
            .controlPanel()
    }
}

extension RecapQuotaView {
    /// Something to show for the plan, even in a period without tokens.
    var hasWindows: Bool { !windows.isEmpty || !weeks.isEmpty }
}
