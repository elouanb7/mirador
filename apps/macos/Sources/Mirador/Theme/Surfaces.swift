import AppKit
import SwiftUI

/// The surfaces of the « tour de contrôle » direction (docs/decisions.md): the page, the panels
/// that hold the strips and tables, and the sunken blocks inside them. Opaque graphite, or glass
/// when « Verre » says « Aussi le contenu » and the Mac's « Réduire la transparence » is off.
enum Surfaces {
    /// Corners of a panel, a strip or a table.
    static let panelRadius: CGFloat = 12

    @MainActor
    static func isGlass(reduceTransparency: Bool) -> Bool {
        ThemeState.shared.glassContent && !reduceTransparency
    }
}

extension View {
    /// A panel: `panel` with its edge, or glass with its edge, a point of light along the top
    /// and a soft shadow below.
    /// `isFlat`: no shadow, for cards stacked close together (each one's shadow showed
    /// through the glass of the next).
    func controlPanel(radius: CGFloat = Surfaces.panelRadius, isFlat: Bool = false) -> some View {
        modifier(ControlPanel(radius: radius, isFlat: isFlat))
    }
}

private struct ControlPanel: ViewModifier {
    let radius: CGFloat
    var isFlat = false

    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.colorScheme) private var colorScheme

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        let glass = Surfaces.isGlass(reduceTransparency: reduceTransparency)
        content
            .clipShape(shape)
            .background(shape.fill(glass ? Palette.glassPanel : Palette.panel))
            .overlay(shape.strokeBorder(glass ? Palette.glassPanelEdge : Palette.panelEdge, lineWidth: 1))
            .overlay {
                if glass {
                    // `inset 0 1px 0 glass-highlight`: light along the top edge only.
                    shape
                        .strokeBorder(Palette.glassHighlight, lineWidth: 1)
                        .mask(alignment: .top) {
                            LinearGradient(colors: [.white, .white.opacity(0)], startPoint: .top, endPoint: .bottom)
                                .frame(height: radius)
                        }
                        .allowsHitTesting(false)
                }
            }
            .background {
                if isFlat {
                    EmptyView()
                } else if glass {
                    OuterShadow(shape: shape, opacity: colorScheme == .dark ? 0.28 : 0.08)
                } else if colorScheme == .light {
                    shape.fill(Color.black.opacity(0.04)).offset(y: 1).blur(radius: 1)
                }
            }
    }
}

/// `0 10 30` of black, drawn only outside the shape: a glass panel must not darken what it
/// lets through.
private struct OuterShadow<S: Shape>: View {
    let shape: S
    let opacity: Double

    var body: some View {
        shape
            .fill(Color.black.opacity(opacity))
            .blur(radius: 15)
            .offset(y: 10)
            .mask {
                ZStack {
                    Rectangle().padding(-48)
                    shape.blendMode(.destinationOut)
                }
                .compositingGroup()
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }
}

/// A block set into a panel (command, callsign column): `sunken`, or its glass version.
struct SunkenFill: View {
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    var body: some View {
        Surfaces.isGlass(reduceTransparency: reduceTransparency) ? Palette.glassSunken : Palette.sunken
    }
}

/// Behind the pages: `paper`, or the desktop blurred through the window under `glass-page`.
struct PageBackground: View {
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency

    var body: some View {
        if Surfaces.isGlass(reduceTransparency: reduceTransparency) {
            ZStack {
                BehindWindowBlur()
                Palette.glassPage
            }
        } else {
            Palette.paper
        }
    }
}

/// The desktop behind the window, blurred by the system.
private struct BehindWindowBlur: NSViewRepresentable {
    func makeNSView(context: Context) -> NSVisualEffectView {
        let view = NSVisualEffectView()
        view.blendingMode = .behindWindow
        view.material = .underWindowBackground
        view.state = .followsWindowActiveState
        return view
    }

    func updateNSView(_ view: NSVisualEffectView, context: Context) {}
}
