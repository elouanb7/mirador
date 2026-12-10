import MiradorCore
import SwiftUI

// « Journée » (docs/decisions.md, « tour de contrôle »): the day's timeline. One row per
// workspace on « Vue d’ensemble », one per session on a workspace's page: when Claude worked
// (segments, the live one darker), when a decision was awaited (signal marks), when a turn
// ended (ticks), and the « now » line. Every figure and word comes from the core
// (`DayTimelineView`); this file only places them. Shapes only, nothing animates.

/// The chart: the label column, the hour axis, the rows with their marks, the « now » line and
/// its time under the rows.
struct DayTimelineChart: View {
    let day: DayTimelineView
    /// 148 pt for callsigns, 240 pt for session titles.
    var labelWidth: CGFloat = 148
    /// 32 pt for workspaces, 36 pt for sessions.
    var rowHeight: CGFloat = 32
    /// Callsigns in mono; session titles in the text face.
    var monoLabels = true
    /// A click on a row (its workspace's page).
    var onSelect: ((TimelineRowView) -> Void)?

    /// Axis height, and the room between it and the rows.
    private static let axisHeight: CGFloat = 16
    private static let axisGap: CGFloat = 8
    /// Room under the rows for the time of « now ».
    private static let nowLabelHeight: CGFloat = 24

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            axis
                .frame(height: Self.axisHeight)
                .padding(.leading, labelWidth)
            rows
                .padding(.top, Self.axisGap)
            nowLabel
                .frame(height: Self.nowLabelHeight)
                .padding(.leading, labelWidth)
        }
        .overlay {
            if let now = day.now {
                // From just above the rows to the top of its time.
                NowLine(fraction: fraction(now), leading: labelWidth, top: Self.axisHeight + 4, bottom: Self.nowLabelHeight - 2)
                    .fill(Palette.ink.opacity(0.5))
                    .allowsHitTesting(false)
                    .accessibilityHidden(true)
            }
        }
    }

    // MARK: Axis

    private var axis: some View {
        TimelineAxisLayout {
            ForEach(day.ticks, id: \.at) { tick in
                Text(tick.label)
                    .font(.system(size: 11))
                    .monospacedDigit()
                    .foregroundStyle(Palette.ink3)
                    .fixedSize()
                    .layoutValue(key: TimelineFraction.self, value: fraction(tick.at))
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(day.rangeLabel)
    }

    @ViewBuilder
    private var nowLabel: some View {
        if let now = day.now {
            TimelineAxisLayout {
                Text(day.nowLabel)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink)
                    .fixedSize()
                    .padding(.top, 6)
                    .layoutValue(key: TimelineFraction.self, value: fraction(now))
            }
            .accessibilityLabel(tr("Maintenant, \(day.nowLabel)"))
        } else {
            Color.clear
        }
    }

    // MARK: Rows

    private var rows: some View {
        VStack(spacing: 0) {
            ForEach(day.rows, id: \.id) { row in
                rowView(row)
            }
        }
        .overlay(alignment: .topLeading) {
            marks
                .padding(.leading, labelWidth)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
    }

    private func rowView(_ row: TimelineRowView) -> some View {
        HStack(spacing: 0) {
            Group {
                if monoLabels && !row.isInWords {
                    DayCallsign(text: row.label)
                        .foregroundStyle(Palette.ink2)
                } else if monoLabels {
                    // « Non classé », « Ponctuel » in words.
                    Text(row.label)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink2)
                        .lineLimit(1)
                } else {
                    Text(row.label)
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .truncationMode(.tail)
                }
            }
            .padding(.trailing, monoLabels ? Theme.Space.s2 : Theme.Space.s4)
            .frame(width: labelWidth, alignment: .leading)
            Color.clear
        }
        .frame(height: rowHeight)
        .overlay(alignment: .top) {
            Rectangle().fill(Palette.grid).frame(height: 1)
        }
        .contentShape(Rectangle())
        .onTapGesture { onSelect?(row) }
        .help(row.summary)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(row.label), \(row.summary)")
        .accessibilityAddTraits(onSelect == nil ? [] : .isButton)
    }

    /// Every row's marks, one shape per kind: grid, past and live segments, finished turns,
    /// decisions awaited on top.
    private var marks: some View {
        ZStack {
            TimelineMarks(day: day, kind: .grid, rowHeight: rowHeight).fill(Palette.grid)
            TimelineMarks(day: day, kind: .segments(live: false), rowHeight: rowHeight).fill(Palette.segment)
            TimelineMarks(day: day, kind: .segments(live: true), rowHeight: rowHeight).fill(Palette.segmentLive)
            TimelineMarks(day: day, kind: .finishes, rowHeight: rowHeight).fill(Palette.ink2)
            TimelineMarks(day: day, kind: .waits, rowHeight: rowHeight).fill(Palette.signal)
        }
    }

    private func fraction(_ at: Int64) -> CGFloat {
        TimelineMarks.fraction(at, start: day.start, end: day.end)
    }
}

/// The legend under a chart: a swatch and its words for each kind of mark.
struct DayTimelineLegend: View {
    /// « Session active » on « Vue d’ensemble », « Claude travaille » on a workspace's page
    /// (French texts, translated where shown).
    var active = trKey("Session active")
    /// « Session terminée » on « Vue d’ensemble », « Réponse terminée » on a workspace's page.
    var finished = trKey("Session terminée")

    var body: some View {
        HStack(spacing: 20) {
            item(tr(key: active)) {
                RoundedRectangle(cornerRadius: 3, style: .continuous)
                    .fill(Palette.segmentLive)
                    .frame(width: 20, height: 8)
            }
            item(tr("Décision attendue")) {
                RoundedRectangle(cornerRadius: 2, style: .continuous)
                    .fill(Palette.signal)
                    .frame(width: 4, height: 14)
            }
            item(tr(key: finished)) {
                RoundedRectangle(cornerRadius: 1, style: .continuous)
                    .fill(Palette.ink2)
                    .frame(width: 2, height: 14)
            }
        }
        .font(.system(size: 11))
        .foregroundStyle(Palette.ink3)
    }

    private func item<Swatch: View>(_ words: String, @ViewBuilder swatch: () -> Swatch) -> some View {
        HStack(spacing: Theme.Space.s2) {
            swatch()
            Text(words)
        }
    }
}

/// « Tokens par workspace »: the rows that used tokens today, most first, each with a thin
/// bar, its tokens and their API price; the note on what that price means at the foot.
struct DayTokensPanel: View {
    let ranked: [TimelineRankView]
    var title = trKey("Tokens par workspace")
    var onSelect: ((TimelineRankView) -> Void)?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(tr(key: title))
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Palette.ink2)
            if ranked.isEmpty {
                Text(tr("Aucun token compté aujourd’hui."))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .padding(.top, Theme.Space.s3)
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(ranked.enumerated()), id: \.element.id) { index, rank in
                        row(rank, isFirst: index == 0)
                            .padding(.top, Theme.Space.s3)
                    }
                }
                .padding(.top, Theme.Space.s1)
            }
            Spacer(minLength: Theme.Space.s4)
            Text(tr("Équivalent au tarif public de l’API, à titre indicatif : le forfait ne se paie pas au token"))
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, Theme.Space.s4)
        .padding(.horizontal, 20)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .controlPanel()
    }

    private func row(_ rank: TimelineRankView, isFirst: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                if rank.isOthers {
                    // « 5 autres »: the smallest rows together, in words.
                    Text(rank.label)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink2)
                } else if TimelineRowView.wordIds.contains(rank.id) {
                    Text(rank.label)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink)
                } else {
                    DayCallsign(text: rank.label)
                        .foregroundStyle(Palette.ink)
                }
                Spacer(minLength: Theme.Space.s2)
                Text(rank.tokensShort)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .fixedSize()
                Text(rank.costShort)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .frame(minWidth: 72, alignment: .trailing)
                    .fixedSize()
            }
            ZStack(alignment: .leading) {
                Capsule().fill(Palette.grid)
                ShareBar(share: rank.share)
                    .fill(isFirst ? Palette.ink2 : Palette.segmentLive)
            }
            .frame(height: 4)
        }
        .contentShape(Rectangle())
        .onTapGesture { onSelect?(rank) }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("\(rank.label), \(rank.tokensShort) tokens, \(rank.costShort)"))
        .accessibilityAddTraits(onSelect == nil || rank.workspaceId == nil ? [] : .isButton)
    }
}

/// The header of a « Journée » section: its title, the axis's hours in mono, and a quiet line
/// at the right.
struct DaySectionHeader<Trailing: View>: View {
    let rangeLabel: String
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Text(tr("Journée"))
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(Palette.ink)
                .accessibilityAddTraits(.isHeader)
            Text(rangeLabel)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink3)
            Spacer(minLength: Theme.Space.s2)
            trailing
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
        }
    }
}

/// « 41,7 M tokens · ≈ 68,50 $ au tarif de l’API », figures in mono.
struct DayTokensLine: View {
    let day: DayTimelineView

    var body: some View {
        if day.tokensLabel != nil {
            Text(line)
                .accessibilityLabel(day.tokensLabel ?? "")
        }
    }

    /// The sentence in the interface's language, its two figures in mono.
    private var line: AttributedString {
        var line = AttributedString(tr("\(day.tokensShort) tokens · \(day.costShort) au tarif de l’API"))
        for figure in [day.tokensShort, day.costShort] where !figure.isEmpty {
            if let range = line.range(of: figure) {
                line[range].font = .system(size: 12, design: .monospaced)
            }
        }
        return line
    }
}

/// « Journée » of « Vue d’ensemble »: the timeline beside « Tokens par workspace », or above it
/// when the page is narrow. Ten rows a page.
struct DaySection: View {
    let day: DayTimelineView
    /// The page's width, to put the two panels side by side.
    var width: CGFloat
    var onOpenWorkspace: (Int64) -> Void = { _ in }
    /// The page of the rows, kept by the overview; the section's own otherwise.
    var pages: Binding<ListPages>?

    @State private var ownPages = ListPages()

    static let rowsPerPage: UInt32 = 10

    private var listPages: Binding<ListPages> { pages ?? $ownPages }

    var body: some View {
        let page = listPages.wrappedValue.slice(day.rows, list: "day", size: Self.rowsPerPage)
        var shown = day
        shown.rows = page.items
        return VStack(alignment: .leading, spacing: Theme.Space.s3) {
            DaySectionHeader(rangeLabel: day.rangeLabel) {
                HStack(spacing: Theme.Space.s3) {
                    DayTokensLine(day: day)
                    PageControl(slice: page.slice) { listPages.wrappedValue.show($0, of: "day") }
                }
            }
            if width >= 820 {
                HStack(alignment: .top, spacing: Theme.Space.s4) {
                    timelinePanel(shown)
                        .frame(maxHeight: .infinity, alignment: .top)
                    tokensPanel
                        .frame(width: 300)
                }
                .fixedSize(horizontal: false, vertical: true)
            } else {
                VStack(alignment: .leading, spacing: Theme.Space.s4) {
                    timelinePanel(shown)
                    tokensPanel
                }
            }
        }
    }

    private func timelinePanel(_ day: DayTimelineView) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            DayTimelineChart(day: day, onSelect: { row in
                if let id = row.workspaceId { onOpenWorkspace(id) }
            })
            DayTimelineLegend()
        }
        .padding(.vertical, Theme.Space.s4)
        .padding(.horizontal, 20)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .controlPanel()
    }

    private var tokensPanel: some View {
        DayTokensPanel(ranked: day.ranked) { rank in
            if let id = rank.workspaceId { onOpenWorkspace(id) }
        }
    }
}

/// « Journée » of a workspace's page: one row per session (ten a page), the active time and
/// the decisions awaited in the header.
struct WorkspaceDaySection: View {
    let day: DayTimelineView
    /// A session's row: its conversation in the chat.
    var onSelect: ((String) -> Void)?

    @State private var pages = ListPages()

    var body: some View {
        let page = pages.slice(day.rows, list: "day", size: DaySection.rowsPerPage)
        var shown = day
        shown.rows = page.items
        return VStack(alignment: .leading, spacing: Theme.Space.s3) {
            DaySectionHeader(rangeLabel: day.rangeLabel) {
                HStack(spacing: Theme.Space.s3) {
                    Text(day.activityLabel)
                        .monospacedDigit()
                    PageControl(slice: page.slice) { pages.show($0, of: "day") }
                }
            }
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                DayTimelineChart(day: shown, labelWidth: 240, rowHeight: 36, monoLabels: false, onSelect: onSelect.map { select in
                    { row in if let id = row.sessionId { select(id) } }
                })
                DayTimelineLegend(active: trKey("Claude travaille"), finished: trKey("Réponse terminée"))
            }
            .padding(.vertical, Theme.Space.s4)
            .padding(.horizontal, 20)
            .frame(maxWidth: .infinity, alignment: .topLeading)
            .controlPanel()
        }
    }
}

/// A callsign in the day's columns: 11 pt mono, cut in the middle rather than shrunk, so every
/// row keeps the same size.
private struct DayCallsign: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 11, weight: .medium, design: .monospaced))
            .tracking(0.2)
            .lineLimit(1)
            .truncationMode(.middle)
            .help(text)
    }
}

// MARK: - Drawing

/// Where something falls on the axis, from 0 to 1.
struct TimelineFraction: LayoutValueKey {
    static let defaultValue: CGFloat = 0
}

/// Places each label at its fraction of the width, centered on it, kept inside the width (the
/// first hour then starts at the left edge, the last ends at the right one).
struct TimelineAxisLayout: Layout {
    /// The axis runs from `inset` to the width less `inset`: the labels at its ends center on
    /// them when that leaves them room (« Activité »'s 0 h and 24 h).
    var inset: CGFloat = 0

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let height = subviews.map { $0.sizeThatFits(.unspecified).height }.max() ?? 0
        return CGSize(width: proposal.width ?? 0, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            let center = bounds.minX + inset + max(bounds.width - 2 * inset, 0) * subview[TimelineFraction.self]
            let x = min(max(center - size.width / 2, bounds.minX), max(bounds.maxX - size.width, bounds.minX))
            subview.place(at: CGPoint(x: x, y: bounds.minY), proposal: ProposedViewSize(size))
        }
    }
}

/// One kind of mark for every row, as one path: rows `rowHeight` apart from the top.
private struct TimelineMarks: Shape {
    enum Kind {
        /// Vertical lines at the hours between the first and the last.
        case grid
        case segments(live: Bool)
        case finishes
        case waits
    }

    let day: DayTimelineView
    let kind: Kind
    let rowHeight: CGFloat

    /// A segment's height, a tick's, a wait mark's (`seg` 10, `done` 16, `wait` 22 in the
    /// mockup).
    private static let segmentHeight: CGFloat = 10
    private static let finishHeight: CGFloat = 16
    private static let waitHeight: CGFloat = 22
    /// Narrower than this, a segment is widened: a minute of work stays visible.
    private static let shortestSegment: CGFloat = 2
    private static let waitWidth: CGFloat = 4

    static func fraction(_ at: Int64, start: Int64, end: Int64) -> CGFloat {
        guard end > start else { return 0 }
        let clamped = min(max(at, start), end)
        return CGFloat(clamped - start) / CGFloat(end - start)
    }

    func path(in rect: CGRect) -> Path {
        var path = Path()
        let x = { (at: Int64) in rect.minX + rect.width * Self.fraction(at, start: day.start, end: day.end) }
        if case .grid = kind {
            for tick in day.ticks.dropFirst().dropLast() {
                path.addRect(CGRect(x: x(tick.at).rounded(.down), y: rect.minY, width: 1, height: CGFloat(day.rows.count) * rowHeight))
            }
            return path
        }
        for (index, row) in day.rows.enumerated() {
            let middle = rect.minY + (CGFloat(index) + 0.5) * rowHeight
            switch kind {
            case .grid:
                break
            case .segments(let live):
                for segment in row.segments where segment.live == live {
                    let left = x(segment.start)
                    let width = max(x(segment.end) - left, Self.shortestSegment)
                    path.addRoundedRect(
                        in: CGRect(x: left, y: middle - Self.segmentHeight / 2, width: width, height: Self.segmentHeight),
                        cornerSize: CGSize(width: 3, height: 3), style: .continuous)
                }
            case .finishes:
                for finish in row.finishes {
                    path.addRoundedRect(
                        in: CGRect(x: x(finish) - 1, y: middle - Self.finishHeight / 2, width: 2, height: Self.finishHeight),
                        cornerSize: CGSize(width: 1, height: 1))
                }
            case .waits:
                for wait in row.waits {
                    let left = x(wait.start)
                    let length = x(wait.end) - left
                    // A short wait is a mark centered on its arrival; a long one spans it.
                    let frame = length >= Self.waitWidth
                        ? CGRect(x: left, y: middle - Self.waitHeight / 2, width: length, height: Self.waitHeight)
                        : CGRect(x: left - Self.waitWidth / 2, y: middle - Self.waitHeight / 2, width: Self.waitWidth, height: Self.waitHeight)
                    path.addRoundedRect(in: frame, cornerSize: CGSize(width: 2, height: 2), style: .continuous)
                }
            }
        }
        return path
    }
}

/// The « now » line, across the rows.
private struct NowLine: Shape {
    let fraction: CGFloat
    let leading: CGFloat
    let top: CGFloat
    let bottom: CGFloat

    func path(in rect: CGRect) -> Path {
        let x = rect.minX + leading + (rect.width - leading) * fraction
        return Path(CGRect(x: x.rounded(.down), y: rect.minY + top, width: 1, height: max(rect.height - top - bottom, 0)))
    }
}

/// A bar `share` of the width long, rounded; a sliver at least so the smallest still shows.
private struct ShareBar: Shape {
    let share: Double

    func path(in rect: CGRect) -> Path {
        let width = max(rect.width * min(max(share, 0), 1), rect.width * 0.015, rect.height)
        return Path(roundedRect: CGRect(x: rect.minX, y: rect.minY, width: width, height: rect.height), cornerRadius: rect.height / 2)
    }
}

extension TimelineRankView: Identifiable {
    /// « 5 autres »: the smallest rows together.
    var isOthers: Bool { workspaceId == nil && sessionId == nil && id == "others" }
}
extension TimelineRowView: Identifiable {
    /// The rows named in words, not by a callsign: « Non classé », « Ponctuel ».
    static let wordIds: Set<String> = ["unsorted", "one-off"]

    var isInWords: Bool { Self.wordIds.contains(id) }
}
