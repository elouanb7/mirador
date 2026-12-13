import SwiftUI

/// Where the notch sits: what the screen's camera takes of the menu bar, in points.
///
/// Two kinds of MacBook Pro screens have one. A notch hangs from the top edge, and nothing else
/// draws there. An island (the 2026 OLED models) is a small hole below the edge: macOS draws its
/// own black capsule around it, above every window, and widens it while the microphone is on.
struct NotchGeometry: Equatable, Sendable {
    /// Width of the hardware notch, or of the island's hole; `0` on a Mac without either.
    var hardwareNotchWidth: CGFloat
    /// Height of the band the camera takes at the top of the screen (the menu bar height on a
    /// Mac without notch).
    var notchHeight: CGFloat

    /// The camera takes a part of the menu bar: a notch or an island.
    var hasHardwareNotch: Bool { hardwareNotchWidth > 0 }

    /// An island is about as wide as it is tall (59 × 40 pt), a notch far wider (185 × 32 pt).
    /// Their proportions, not their points, which change with the display's scale.
    var isIsland: Bool { hasHardwareNotch && hardwareNotchWidth < notchHeight * 3 }

    /// How far below the screen's edge the island floats (5 of its 40 pt); 0 for a notch.
    var islandTop: CGFloat { isIsland ? (notchHeight / 8).rounded() : 0 }

    /// What the wings stay clear of: the notch itself; around an island, the room macOS's own
    /// takes when it widens (about 140 pt), hence the place of a notch on the same screen.
    var clearWidth: CGFloat { isIsland ? (hardwareNotchWidth * 185 / 59).rounded() : hardwareNotchWidth }

    /// At rest around an island: this much smaller than macOS's on every side, to stay unseen
    /// under it.
    static let islandRestInset: CGFloat = 3
}
