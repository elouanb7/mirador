import SwiftUI

/// A Markdown table of a message: its header in semibold, a rule under each row, the text of a
/// cell wrapped in its column.
struct ChatTable: View {
    let header: [AttributedString]
    let rows: [[AttributedString]]

    var body: some View {
        let columns = max(header.count, rows.map(\.count).max() ?? 0)
        ChatTableLayout(columns: columns) {
            ForEach(Array(([header] + rows).enumerated()), id: \.offset) { row, cells in
                ForEach(0..<columns, id: \.self) { column in
                    Text(column < cells.count ? cells[column] : AttributedString())
                        .font(row == 0 ? .bodyStrong : .bodyText)
                        .lineSpacing(2)
                        .foregroundStyle(Palette.ink)
                        .multilineTextAlignment(.leading)
                }
                Rectangle()
                    .fill(Palette.line)
                    .layoutValue(key: ChatTableRule.self, value: true)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Tableau"))
    }
}

/// The rule under a row, among the cells.
private struct ChatTableRule: LayoutValueKey {
    static let defaultValue = false
}

/// Columns as wide as their text while they fit; otherwise the narrow ones keep their width and
/// the others share what is left.
private struct ChatTableLayout: Layout {
    let columns: Int

    private static let columnGap: CGFloat = 20
    private static let rowPadding: CGFloat = 6

    struct Cache {
        /// Each column's width on one line.
        var ideal: [CGFloat]
        /// The last measure, by width offered.
        var measured: (width: CGFloat, columns: [CGFloat], rows: [CGFloat])?
    }

    func makeCache(subviews: Subviews) -> Cache {
        var ideal = [CGFloat](repeating: 0, count: max(columns, 1))
        for (index, cell) in cells(subviews).enumerated() {
            ideal[index % columns] = max(ideal[index % columns], cell.sizeThatFits(.unspecified).width.rounded(.up))
        }
        return Cache(ideal: ideal)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) -> CGSize {
        guard columns > 0 else { return .zero }
        let (widths, rows) = measure(proposal.width ?? .infinity, subviews, &cache)
        return CGSize(
            width: widths.reduce(0, +) + CGFloat(columns - 1) * Self.columnGap,
            height: rows.reduce(0, +)
        )
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Cache) {
        guard columns > 0 else { return }
        let (widths, rows) = measure(proposal.width ?? bounds.width, subviews, &cache)
        let cells = cells(subviews)
        let rules = subviews.filter { $0[ChatTableRule.self] }
        var y = bounds.minY
        for (row, height) in rows.enumerated() {
            var x = bounds.minX
            for column in 0..<columns where row * columns + column < cells.count {
                cells[row * columns + column].place(
                    at: CGPoint(x: x, y: y + Self.rowPadding),
                    proposal: ProposedViewSize(width: widths[column], height: nil)
                )
                x += widths[column] + Self.columnGap
            }
            y += height
            // None under the last row.
            if row < rules.count {
                rules[row].place(
                    at: CGPoint(x: bounds.minX, y: y - 1),
                    proposal: ProposedViewSize(width: bounds.width, height: row == rows.count - 1 ? 0 : 1)
                )
            }
        }
    }

    private func cells(_ subviews: Subviews) -> [LayoutSubview] {
        subviews.filter { !$0[ChatTableRule.self] }
    }

    private func measure(_ width: CGFloat, _ subviews: Subviews, _ cache: inout Cache) -> ([CGFloat], [CGFloat]) {
        if let measured = cache.measured, measured.width == width { return (measured.columns, measured.rows) }
        let widths = Self.share(width - CGFloat(columns - 1) * Self.columnGap, among: cache.ideal)
        let cells = cells(subviews)
        let rows = stride(from: 0, to: cells.count, by: columns).map { start in
            let tallest = (0..<columns).map { column in
                start + column < cells.count
                    ? cells[start + column].sizeThatFits(ProposedViewSize(width: widths[column], height: nil)).height
                    : 0
            }.max() ?? 0
            return tallest.rounded(.up) + 2 * Self.rowPadding
        }
        cache.measured = (width, widths, rows)
        return (widths, rows)
    }

    /// The columns that need less than an equal share keep their width; the others split the
    /// rest in proportion to their text, capped so one long column does not crush the others.
    static func share(_ width: CGFloat, among ideal: [CGFloat]) -> [CGFloat] {
        guard width.isFinite, ideal.reduce(0, +) > width else { return ideal }
        var widths = ideal
        var open = Array(ideal.indices)
        var left = max(width, 0)
        while true {
            let fair = left / CGFloat(max(open.count, 1))
            let settled = open.filter { ideal[$0] <= fair }
            if settled.isEmpty { break }
            for column in settled { left -= ideal[column] }
            open.removeAll { settled.contains($0) }
        }
        let weights = open.map { min(ideal[$0], 3 * left / CGFloat(max(open.count, 1))) }
        let total = weights.reduce(0, +)
        for (column, weight) in zip(open, weights) {
            widths[column] = total > 0 ? (left * weight / total).rounded(.down) : 0
        }
        return widths
    }
}
