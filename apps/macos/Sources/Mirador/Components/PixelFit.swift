import SwiftUI

// What keeps the interface on whole pixels on a screen that is not Retina: there, half a point is
// half a pixel, and AppKit rounds the words one way and the shapes another. A button's words then
// sit a pixel too low, or not, depending on what is above it.

/// A rule between two things, one pixel high whatever the screen. Half a point would push all that
/// follows it off the pixels.
struct Hairline: View {
    @Environment(\.displayScale) private var displayScale

    var body: some View {
        Rectangle()
            .fill(Palette.line)
            .frame(height: displayScale >= 2 ? 0.5 : 1)
    }
}

extension View {
    /// Before the height of a control whose words are 12 pt: a line of them is 15 pt high, so in
    /// the middle of an even height it falls on half a point, rounded down the screen. With a
    /// point under it, it lands whole, and as centered as it can be. (13 and 11 pt make lines of
    /// 16 and 14: nothing to settle.)
    @ViewBuilder
    func settlesSmallText(_ isSmall: Bool = true) -> some View {
        padding(.bottom, isSmall ? 1 : 0)
    }
}
