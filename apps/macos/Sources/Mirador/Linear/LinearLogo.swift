import AppKit
import SwiftUI

/// Linear's logomark, wherever Mirador speaks of Linear: in one color, unaltered, as Linear asks
/// (linear.app/brand). It stands for their service, never for something of Mirador's.
struct LinearLogo: View {
    var size: CGFloat = 13

    var body: some View {
        LinearLogoShape()
            .frame(width: size, height: size)
            .accessibilityHidden(true)
    }

    /// For the menus, which only take images: a template, in the menu's own color.
    static let menuImage: NSImage = {
        let image = NSImage(size: NSSize(width: 14, height: 14), flipped: true) { rect in
            NSColor.black.setFill()
            NSBezierPath(cgPath: LinearLogoShape().path(in: rect.insetBy(dx: 0.5, dy: 0.5)).cgPath).fill()
            return true
        }
        image.isTemplate = true
        return image
    }()
}

private struct LinearLogoShape: Shape {
    private enum Step {
        case move(CGFloat, CGFloat)
        case line(CGFloat, CGFloat)
        case curve(CGFloat, CGFloat, CGFloat, CGFloat, CGFloat, CGFloat)
        case close
    }

    /// The logomark in a box of 24, its arcs as curves.
    private static let steps: [Step] = [
        .move(2.886, 4.18),
        .curve(5.165, 1.524, 8.491, -0.003, 11.99, 0),
        .curve(18.624, 0, 24, 5.376, 24, 12.009),
        .curve(24, 15.649, 22.38, 18.912, 19.82, 21.114),
        .line(2.887, 4.18),
        .close,
        .move(1.817, 5.626),
        .line(18.373, 22.182),
        .curve(17.849, 22.512, 17.298, 22.802, 16.723, 23.048),
        .line(0.951, 7.277),
        .curve(1.198, 6.702, 1.488, 6.151, 1.817, 5.627),
        .close,
        .move(0.322, 9.163),
        .line(14.837, 23.678),
        .curve(14.127, 23.85, 13.394, 23.96, 12.642, 24),
        .line(0, 11.358),
        .curve(0.039, 10.618, 0.147, 9.883, 0.322, 9.163),
        .close,
        .move(0.152, 14.025),
        .line(9.975, 23.849),
        .curve(4.948, 22.99, 1.01, 19.052, 0.151, 14.025),
        .close,
    ]

    func path(in rect: CGRect) -> Path {
        let unit = min(rect.width, rect.height) / 24
        let origin = CGPoint(x: rect.midX - 12 * unit, y: rect.midY - 12 * unit)
        let point = { (x: CGFloat, y: CGFloat) in CGPoint(x: origin.x + x * unit, y: origin.y + y * unit) }
        var path = Path()
        for step in Self.steps {
            switch step {
            case let .move(x, y): path.move(to: point(x, y))
            case let .line(x, y): path.addLine(to: point(x, y))
            case let .curve(ax, ay, bx, by, x, y):
                path.addCurve(to: point(x, y), control1: point(ax, ay), control2: point(bx, by))
            case .close: path.closeSubpath()
            }
        }
        return path
    }
}
