import SwiftUI

/// A vertical scroll view whose scroll bar has its own lane at the trailing edge, taken from the
/// padding of the column around it, so that it never sits over the rows (titles, « il y a 3 j »).
///
/// The scroll view reaches `lane` points past its place, to the column's edge. When the system
/// draws the bar over the content (overlay scrollers, a trackpad), the content keeps `lane` points
/// of margin: the rows stay exactly where they were, the bar runs in the margin. When the system
/// gives the bar its own room (« Afficher les barres de défilement : Toujours », a mouse plugged
/// in), that room already holds the lane: the margin shrinks by as much, and the rows lose only
/// what the bar takes beyond the column's padding.
struct LaneScrollView<Content: View>: View {
    /// The padding of the column at the scroll view's trailing edge.
    let lane: CGFloat
    @ViewBuilder var content: Content

    /// The scroll view's width, and the width it offers its content (narrower by a legacy bar).
    @State private var outerWidth: CGFloat = 0
    @State private var innerWidth: CGFloat = 0

    var body: some View {
        ScrollView {
            content
                .padding(.trailing, margin)
                .frame(maxWidth: .infinity)
                .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { innerWidth = $0 }
        }
        .scrollIndicators(.automatic)
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { outerWidth = $0 }
        .padding(.trailing, -lane)
    }

    /// The lane, less the room the system already gives the bar.
    private var margin: CGFloat {
        max(0, lane - max(0, outerWidth - innerWidth))
    }
}
