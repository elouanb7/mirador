import SwiftUI

/// Spacing, radius, sizes and shadows of the charter (`docs/charte/tokens.json`), in points.
enum Theme {
    /// 4-point base grid: `space-1` … `space-8`.
    enum Space {
        /// Between a dot and its word.
        static let s1: CGFloat = 4
        /// Between two buttons, between the lines of a card.
        static let s2: CGFloat = 8
        /// Inside a compact card, between cards.
        static let s3: CGFloat = 12
        /// Inside a request card, between sections of a panel.
        static let s4: CGFloat = 16
        /// Around the content of the window.
        static let s6: CGFloat = 24
        /// Above a section title.
        static let s8: CGFloat = 32
    }

    enum Radius {
        /// Square badges, keyboard shortcut.
        static let sm: CGFloat = 5
        /// Fields, sidebar entries, segments, command block.
        static let md: CGFloat = 8
        /// Cards and grouped lists.
        static let lg: CGFloat = 14
        /// Sidebar panel, popover, card in the notch.
        static let xl: CGFloat = 18
        /// Bottom corners of the expanded notch.
        static let notch: CGFloat = 24
        /// Bottom corners of the collapsed notch, close to the hardware ones.
        static let notchCollapsed: CGFloat = 10
        /// Window corners (macOS 26).
        static let window: CGFloat = 16
    }

    enum Size {
        /// Small button (in the notch, in a compact card).
        static let controlSm: CGFloat = 22
        /// Standard button and field.
        static let controlMd: CGFloat = 28
        /// Command bar in the toolbar.
        static let commandBar: CGFloat = 36
        /// Maximum width of the expanded notch.
        static let notchWidthMax: CGFloat = 560
        /// Width of the expanded notch (`.mi-notch-open`).
        static let notchWidth: CGFloat = 520
        /// Widest wing on each side of the hardware notch, collapsed.
        static let notchWingMax: CGFloat = 64
        /// Sidebar width.
        static let sidebarWidth: CGFloat = 220
        /// The symbol in the notch and the menu bar.
        static let markSmall: CGFloat = 18
        /// The signal dot and the rest ring of the notch.
        static let notchDot: CGFloat = 8
    }

    /// Extra spacing between lines to reach the charter's line heights (SwiftUI has none).
    enum LineSpacing {
        /// 13 / 18.
        static let body: CGFloat = 2
        /// 12 / 16 and 11 / 14.
        static let small: CGFloat = 1
    }

    /// A CSS box shadow (`0 y blur color`), converted for `.shadow(color:radius:x:y:)`.
    struct Shadow {
        var color: Color
        /// SwiftUI's radius is about half the CSS blur.
        var radius: CGFloat
        var y: CGFloat

        /// `shadow-notch`: `0 18 48`, 35 % black in light, 60 % in dark.
        static func notch(_ scheme: ColorScheme) -> Shadow {
            Shadow(color: .black.opacity(scheme == .dark ? 0.6 : 0.35), radius: 24, y: 18)
        }
    }
}

extension View {
    func shadow(_ shadow: Theme.Shadow) -> some View {
        self.shadow(color: shadow.color, radius: shadow.radius, x: 0, y: shadow.y)
    }
}

/// Type styles of the charter. SF Pro for the interface, SF Pro Rounded for the name and the
/// notch, SF Mono for code. SwiftUI already names `body`, `callout`, `caption` and `headline`
/// (system text styles with other sizes), so the charter's versions carry a `Text` suffix.
extension Font {
    /// `page-title`: 26 / 32, bold.
    static let pageTitle = Font.system(size: 26, weight: .bold)
    /// `headline`: 15 / 20, semibold.
    static let headlineText = Font.system(size: 15, weight: .semibold)
    /// `body`: 13 / 18, regular.
    static let bodyText = Font.system(size: 13)
    /// `body-strong`: 13 / 18, semibold.
    static let bodyStrong = Font.system(size: 13, weight: .semibold)
    /// `callout`: 12 / 16, regular.
    static let calloutText = Font.system(size: 12)
    /// `caption`: 11 / 14, medium.
    static let captionText = Font.system(size: 11, weight: .medium)
    /// `overline`: 11 / 14, semibold, tracked +0.04 em, in capitals.
    static let overline = Font.system(size: 11, weight: .semibold)
    /// `wordmark`: 28 / 32, semibold, rounded.
    static let wordmark = Font.system(size: 28, weight: .semibold, design: .rounded)
    /// `notch-label`: 13 / 16, semibold, rounded.
    static let notchLabel = Font.system(size: 13, weight: .semibold, design: .rounded)
    /// `code`: 12 / 16, SF Mono.
    static let code = Font.system(size: 12, design: .monospaced)
}
