import SwiftUI

// MARK: - Elevation

/// `shadow-card` (0 1 2) and `shadow-overlay` (0 12 32) of the charter, per appearance.
private struct WindowShadow: ViewModifier {
    enum Level {
        case card
        case overlay
    }

    let level: Level
    @Environment(\.colorScheme) private var colorScheme

    func body(content: Content) -> some View {
        let isDark = colorScheme == .dark
        let ink = Color(red: 26 / 255, green: 27 / 255, blue: 30 / 255)
        switch level {
        case .card:
            content.compositingGroup().shadow(color: isDark ? .black.opacity(0.4) : ink.opacity(0.06), radius: 1, x: 0, y: 1)
        case .overlay:
            content.compositingGroup().shadow(color: isDark ? .black.opacity(0.5) : ink.opacity(0.14), radius: 16, x: 0, y: 12)
        }
    }
}

extension View {
    /// A card on `paper`: `card` fill, half-point `line` ring, `shadow-card`.
    func windowCard(radius: CGFloat = Theme.Radius.lg, fill: Color = Palette.card) -> some View {
        background(RoundedRectangle(cornerRadius: radius, style: .continuous).fill(fill))
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(Palette.line, lineWidth: 0.5)
            )
            .modifier(WindowShadow(level: .card))
    }

    /// What floats (popover, toast): `overlay` fill, `line` ring, `shadow-overlay`.
    func windowOverlay(radius: CGFloat = Theme.Radius.xl) -> some View {
        background(RoundedRectangle(cornerRadius: radius, style: .continuous).fill(Palette.overlay))
            .overlay(
                RoundedRectangle(cornerRadius: radius, style: .continuous)
                    .strokeBorder(Palette.line, lineWidth: 0.5)
            )
            .modifier(WindowShadow(level: .overlay))
    }

    func cardShadow() -> some View {
        modifier(WindowShadow(level: .card))
    }

    func overlayShadow() -> some View {
        modifier(WindowShadow(level: .overlay))
    }
}

// MARK: - Page

/// A scrolling page of the window (`.mi-page`): title, sections 22 pt apart.
struct WindowPage<Header: View, Content: View>: View {
    /// 1600 pt for the overview, the workspaces and Linear: on a large screen the tables take
    /// the room, without lines too long to follow.
    var maxWidth: CGFloat = 1600
    @ViewBuilder var header: Header
    @ViewBuilder var content: Content

    var body: some View {
        ScrollView {
            pageBody
        }
        // The window's page background shows through (`PageBackground`: paper or glass).
        .scrollContentBackground(.hidden)
    }

    /// The page without its scroll view (the previews draw it whole).
    var pageBody: some View {
        VStack(alignment: .leading, spacing: 22) {
            header
            content
        }
        .frame(maxWidth: maxWidth, alignment: .leading)
        .padding(.top, Theme.Space.s2)
        .padding(.horizontal, Theme.Space.s6)
        .padding(.bottom, 28)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Title of a page (`page-title`, 26 / 32 bold) and its line below (`ink-2`).
struct PageTitle: View {
    let title: String
    var subtitle: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
                .font(.pageTitle)
                .tracking(-0.39)
                .foregroundStyle(Palette.ink)
                .lineLimit(2)
            if let subtitle, !subtitle.isEmpty {
                Text(subtitle)
                    .font(.bodyText)
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(2)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// A section of a page: its title (13 semibold `ink-2`) above its content, 8 pt apart.
struct WindowSection<Accessory: View, Content: View>: View {
    let title: String
    var isSignal = false
    @ViewBuilder var accessory: Accessory
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            HStack(alignment: .center, spacing: Theme.Space.s2) {
                if isSignal {
                    // Still in the window: a pulse there redraws the whole window at 30 fps. The
                    // notch keeps its pulse (its own small window).
                    Circle()
                        .fill(Palette.signal)
                        .frame(width: 7, height: 7)
                        .accessibilityHidden(true)
                }
                Text(title)
                    .font(.bodyStrong)
                    .foregroundStyle(isSignal ? Palette.signalText : Palette.ink2)
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: Theme.Space.s2)
                accessory
            }
            .padding(.leading, 4)
            .frame(minHeight: 22)
            content
        }
    }
}

extension WindowSection where Accessory == EmptyView {
    init(title: String, isSignal: Bool = false, @ViewBuilder content: () -> Content) {
        self.init(title: title, isSignal: isSignal, accessory: { EmptyView() }, content: content)
    }
}

// MARK: - Grouped list

/// A grouped list (`.mi-group`): rows on a `card`, separated by half-point `line` rules.
struct GroupedList<Content: View>: View {
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Group(subviews: content) { rows in
                ForEach(rows.indices, id: \.self) { index in
                    if index > 0 {
                        Rectangle()
                            .fill(Palette.line)
                            .frame(height: 0.5)
                            .padding(.leading, 14)
                    }
                    rows[index]
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous).fill(Palette.card))
        .overlay(
            RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                .strokeBorder(Palette.line, lineWidth: 0.5)
        )
        .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
    }
}

/// A row of a grouped list: 44 pt high at least, 8 / 14 padding.
struct GroupedRow<Content: View>: View {
    var alignment: VerticalAlignment = .center
    @ViewBuilder var content: Content

    var body: some View {
        HStack(alignment: alignment, spacing: Theme.Space.s3) {
            content
        }
        .padding(.vertical, Theme.Space.s2)
        .padding(.horizontal, 14)
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
    }
}

/// Title (`body`, medium) and line below (`callout`, `ink-2`) of a grouped row.
struct RowText: View {
    let title: String
    var subtitle: String?
    var subtitleLines = 2

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(title)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.tail)
            if let subtitle, !subtitle.isEmpty {
                Text(subtitle)
                    .font(.calloutText)
                    .lineSpacing(Theme.LineSpacing.small)
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(subtitleLines)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Help line under a list (`.mi-help`, 12 / 16 `ink-3`).
struct HelpText: View {
    let text: String

    init(_ text: String) {
        self.text = text
    }

    var body: some View {
        Text(text)
            .font(.calloutText)
            .lineSpacing(Theme.LineSpacing.small)
            .foregroundStyle(Palette.ink3)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 4)
    }
}

/// « Bientôt » : marks a setting that does not work yet.
struct SoonBadge: View {
    var body: some View {
        Text(tr("Bientôt"))
            .font(.captionText)
            .foregroundStyle(Palette.ink2)
            .padding(.horizontal, 9)
            .frame(height: Theme.Size.controlSm)
            .background(Capsule().fill(Palette.controlFill))
            .fixedSize()
    }
}

/// A keyboard shortcut (`.mi-kbd`): « ⌘K », « ↩ ».
struct KeyCap: View {
    let keys: String

    init(_ keys: String) {
        self.keys = keys
    }

    var body: some View {
        Text(keys)
            .font(.system(size: 11))
            .foregroundStyle(Palette.ink2)
            .padding(.vertical, 2)
            .padding(.horizontal, 6)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.sm, style: .continuous).fill(Palette.controlFill))
            .fixedSize()
            .accessibilityHidden(true)
    }
}

/// Work in progress: `progress.indicator`, its bars lighting up in turn.
struct BusyIndicator: View {
    var size: CGFloat = 11
    /// `on-run` inside an accent button.
    var color: Color = Palette.ink2

    var body: some View {
        Image(systemName: "progress.indicator")
            .font(.system(size: size, weight: .medium))
            .foregroundStyle(color)
            .symbolEffect(.variableColor.iterative.dimInactiveLayers.nonReversing, options: .repeat(.continuous))
            .accessibilityLabel(tr("En cours"))
    }
}

// MARK: - Grid

/// Cards in as many columns as fit (`grid-template-columns: repeat(auto-fill, minmax(min, 1fr))`).
/// The cards of a row share its height.
struct CardGrid: Layout {
    var minimumWidth: CGFloat
    var spacing: CGFloat = Theme.Space.s3

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = availableWidth(proposal)
        let rows = arrange(subviews, width: width)
        let height = rows.map(\.height).reduce(0, +) + spacing * CGFloat(max(rows.count - 1, 0))
        return CGSize(width: width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let rows = arrange(subviews, width: bounds.width)
        let itemWidth = columnsAndWidth(for: bounds.width).width
        var y = bounds.minY
        for row in rows {
            for (column, index) in row.indices.enumerated() {
                let x = bounds.minX + CGFloat(column) * (itemWidth + spacing)
                subviews[index].place(
                    at: CGPoint(x: x, y: y),
                    proposal: ProposedViewSize(width: itemWidth, height: row.height)
                )
            }
            y += row.height + spacing
        }
    }

    private struct Row {
        var indices: [Int]
        var height: CGFloat
    }

    private func availableWidth(_ proposal: ProposedViewSize) -> CGFloat {
        guard let width = proposal.width, width.isFinite else { return minimumWidth * 2 + spacing }
        return width
    }

    private func columnsAndWidth(for width: CGFloat) -> (columns: Int, width: CGFloat) {
        let columns = max(1, Int((width + spacing) / (minimumWidth + spacing)))
        let itemWidth = (width - spacing * CGFloat(columns - 1)) / CGFloat(columns)
        return (columns, max(itemWidth, 0))
    }

    private func arrange(_ subviews: Subviews, width: CGFloat) -> [Row] {
        let (columns, itemWidth) = columnsAndWidth(for: width)
        return stride(from: 0, to: subviews.count, by: columns).map { start in
            let indices = Array(start..<min(start + columns, subviews.count))
            let height = indices
                .map { subviews[$0].sizeThatFits(ProposedViewSize(width: itemWidth, height: nil)).height }
                .max() ?? 0
            return Row(indices: indices, height: height)
        }
    }
}

// MARK: - Toast

/// A short message at the bottom of the window (component `Toast`): a capsule that floats.
struct ToastView: View {
    let toast: WindowToast

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            switch toast.tone {
            case .info:
                Circle()
                    .fill(Palette.signal)
                    .frame(width: 7, height: 7)
            case .error:
                Image(systemName: "exclamationmark.triangle")
                    .symbolRenderingMode(.hierarchical)
                    .foregroundStyle(Palette.danger)
                    .font(.system(size: 12, weight: .semibold))
            }
            Text(toast.message)
                .font(.bodyText)
                .foregroundStyle(Palette.ink)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(.vertical, 9)
        .padding(.horizontal, Theme.Space.s4)
        .windowOverlay(radius: 999)
        .frame(maxWidth: 560)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.updatesFrequently)
    }
}

// MARK: - Words

/// Small helpers on the words the core sends.
enum WindowWords {
    /// Splits « Projet · session » into the workspace and the session, knowing the workspace
    /// names (they may contain a « · » themselves).
    static func split(label: String, knownNames: [String]) -> (workspace: String, session: String?) {
        let separator = " · "
        if let name = knownNames
            .filter({ label == $0 || label.hasPrefix($0 + separator) })
            .max(by: { $0.count < $1.count })
        {
            let rest = label.dropFirst(name.count + (label == name ? 0 : separator.count))
            return (name, rest.isEmpty ? nil : String(rest))
        }
        guard let range = label.range(of: separator) else { return (label, nil) }
        return (String(label[..<range.lowerBound]), String(label[range.upperBound...]))
    }

    /// A folder path from the core (`~/…`) as a file URL.
    static func folderURL(_ path: String) -> URL {
        URL(fileURLWithPath: (path as NSString).expandingTildeInPath, isDirectory: true)
    }
}
