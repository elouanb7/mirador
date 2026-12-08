import SwiftUI

/// A column that measures its content, but never more than `maxHeight`: past it, the subview
/// marked `cappedStackFlexible()` (a vertical `ScrollView`) gets what the others leave, and
/// scrolls; the others keep their height. The limit is a parameter, not the proposal: it holds
/// under `fixedSize()` (the notch's root), and in a scroll view that proposes no height.
/// A subview of no height takes no spacing, as in a `VStack` around an absent view.
struct CappedStack: Layout {
    /// nil: as tall as the content.
    var maxHeight: CGFloat?
    var spacing: CGFloat = 0

    /// Marks the subview that gives way.
    struct Flexible: LayoutValueKey {
        static let defaultValue = false
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = idealSizes(subviews, width: proposal.width)
        let width = proposal.width ?? sizes.map(\.width).max() ?? 0
        let total = height(of: sizes)
        if let maxHeight, total > maxHeight { return CGSize(width: width, height: max(maxHeight, 0)) }
        return CGSize(width: width, height: total)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var heights = idealSizes(subviews, width: bounds.width).map(\.height)
        let overflow = height(of: heights.map { CGSize(width: 0, height: $0) }) - bounds.height
        if overflow > 0, let flexible = subviews.firstIndex(where: { $0[Flexible.self] }) {
            heights[flexible] = max(heights[flexible] - overflow, 0)
        }
        var y = bounds.minY
        var placedOne = false
        for (subview, height) in zip(subviews, heights) {
            if height > 0 {
                if placedOne { y += spacing }
                placedOne = true
            }
            subview.place(at: CGPoint(x: bounds.minX, y: y), anchor: .topLeading,
                          proposal: ProposedViewSize(width: bounds.width, height: height))
            y += height
        }
    }

    private func idealSizes(_ subviews: Subviews, width: CGFloat?) -> [CGSize] {
        subviews.map { $0.sizeThatFits(ProposedViewSize(width: width, height: nil)) }
    }

    private func height(of sizes: [CGSize]) -> CGFloat {
        let shown = sizes.filter { $0.height > 0 }
        return shown.map(\.height).reduce(0, +) + spacing * CGFloat(max(shown.count - 1, 0))
    }
}

extension View {
    /// The subview of a `CappedStack` that gives way when the content is too tall.
    func cappedStackFlexible() -> some View {
        layoutValue(key: CappedStack.Flexible.self, value: true)
    }
}

/// The part of a `CappedStack` that gives way: a vertical scroll, which only moves once the
/// stack reaches its limit; until then as tall as its content, shown whole.
struct CappedScroll<Content: View>: View {
    var spacing: CGFloat = 0
    @ViewBuilder let content: Content

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    var body: some View {
        Group {
            if drawsScrollsAsClips {
                // What the scroll shows at its top.
                TopClip { column }
                    .clipped()
            } else {
                ScrollView(.vertical) { column }
                    .scrollBounceBehavior(.basedOnSize)
            }
        }
        .cappedStackFlexible()
    }

    private var column: some View {
        VStack(alignment: .leading, spacing: spacing) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Its content at its full height, top-aligned, in no more than the height proposed (the
/// previews' stand-in for a scroll).
private struct TopClip: Layout {
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let subview = subviews.first else { return .zero }
        let ideal = subview.sizeThatFits(ProposedViewSize(width: proposal.width, height: nil))
        return CGSize(width: proposal.width ?? ideal.width, height: min(proposal.height ?? ideal.height, ideal.height))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard let subview = subviews.first else { return }
        let ideal = subview.sizeThatFits(ProposedViewSize(width: bounds.width, height: nil))
        subview.place(at: bounds.origin, anchor: .topLeading,
                      proposal: ProposedViewSize(width: bounds.width, height: ideal.height))
    }
}

extension EnvironmentValues {
    /// Previews: ImageRenderer cannot draw AppKit scroll views; a `CappedScroll` draws its top,
    /// clipped, instead.
    @Entry var drawsScrollsAsClips = false
}
