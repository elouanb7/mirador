import AppKit
import SwiftUI

extension View {
    /// A list opened from this view, in the look of Mirador: opaque, no arrow, set against the
    /// edge of what opened it as a select's is. A macOS popover (glass, an arrow, very round
    /// corners the rows cannot follow) stays for what explains, not for what is chosen from.
    ///
    /// It closes on Échap, a click elsewhere or on this view, a scroll beside it, and when the
    /// window loses the keys.
    func dropdown<Content: View>(
        isPresented: Binding<Bool>, edge: VerticalEdge = .bottom, @ViewBuilder content: @escaping () -> Content
    ) -> some View {
        modifier(Dropdown(isPresented: isPresented, edge: edge, list: content))
    }

    /// The surface of a list: rows of `Theme.Radius.md`, `DropdownStyle.inset` away from its
    /// edge, so that both corners share their center.
    func dropdownSurface() -> some View {
        let shape = RoundedRectangle(cornerRadius: DropdownStyle.radius, style: .continuous)
        return background(shape.fill(Palette.overlay))
            .clipShape(shape)
            .overlay(shape.strokeBorder(Palette.line, lineWidth: 1))
    }
}

enum DropdownStyle {
    /// Between the rows and the edge of the list.
    static let inset: CGFloat = 6
    static let radius: CGFloat = Theme.Radius.md + inset
    /// Between the list and what opened it.
    fileprivate static let gap: CGFloat = 5
}

private struct Dropdown<List: View>: ViewModifier {
    @Binding var isPresented: Bool
    let edge: VerticalEdge
    @ViewBuilder let list: () -> List

    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    func body(content: Content) -> some View {
        // The previews' renderer cannot draw an AppKit view.
        if isStatic || drawsFieldsAsText {
            content
        } else {
            content.background(
                DropdownAnchor(isPresented: $isPresented, edge: edge, list: isPresented ? AnyView(list()) : nil))
        }
    }
}

/// Stands behind the view that opens the list: gives its place, holds the list's window.
private struct DropdownAnchor: NSViewRepresentable {
    @Binding var isPresented: Bool
    let edge: VerticalEdge
    /// Nil while it is closed.
    let list: AnyView?

    func makeNSView(context: Context) -> DropdownAnchorView { DropdownAnchorView() }

    func updateNSView(_ view: DropdownAnchorView, context: Context) {
        view.onClose = { isPresented = false }
        view.update(list: list, edge: edge)
    }

    static func dismantleNSView(_ view: DropdownAnchorView, coordinator: ()) { view.takeAway() }
}

private final class DropdownAnchorView: NSView {
    var onClose: () -> Void = {}
    private var edge: VerticalEdge = .bottom
    private var list: AnyView?
    private var panel: DropdownPanel?

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil { takeAway() } else if list != nil { show() }
    }

    func update(list: AnyView?, edge: VerticalEdge) {
        self.edge = edge
        self.list = list
        guard list != nil else { return takeAway() }
        if let panel, let list {
            panel.show(list)
        } else {
            // Not while SwiftUI lays the window out.
            Task { [weak self] in self?.show() }
        }
    }

    func takeAway() {
        list = nil
        panel?.takeAway()
        panel = nil
    }

    private func show() {
        guard panel == nil, let list, let window else { return }
        let panel = DropdownPanel(parent: window, edge: edge) { [weak self] in
            guard let self, let window = self.window else { return nil }
            return window.convertToScreen(self.convert(self.bounds, to: nil))
        } onClose: { [weak self] in
            self?.onClose()
        }
        self.panel = panel
        panel.open(list)
    }
}

/// The window of an open list: a child of the one that opened it, which it follows. It takes the
/// keys while it is open (the arrows, the words of its field) and gives them back as it closes.
private final class DropdownPanel: NSPanel {
    private weak var owner: NSWindow?
    private let edge: VerticalEdge
    /// On screen, what opened the list.
    private let anchor: () -> NSRect?
    private let onClose: () -> Void
    private var hosting: NSHostingView<AnyView>?
    private var monitor: Any?
    /// Above or below, settled as the list opens: it does not jump while its field narrows it.
    private var isAbove = false

    init(parent: NSWindow, edge: VerticalEdge, anchor: @escaping () -> NSRect?, onClose: @escaping () -> Void) {
        owner = parent
        self.edge = edge
        self.anchor = anchor
        self.onClose = onClose
        super.init(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        isOpaque = false
        backgroundColor = .clear
        hasShadow = true
        isReleasedWhenClosed = false
        hidesOnDeactivate = false
        animationBehavior = .none
        collectionBehavior = [.fullScreenAuxiliary, .transient]
        appearance = parent.effectiveAppearance
        setAccessibilityRole(.popover)
    }

    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }

    func open(_ list: AnyView) {
        let hosting = NSHostingView(rootView: wrap(list))
        hosting.sizingOptions = []
        self.hosting = hosting
        contentView = hosting
        guard let owner else { return }
        let size = hosting.fittingSize
        isAbove = goesAbove(size)
        place(size)
        alphaValue = 0
        owner.addChildWindow(self, ordered: .above)
        // Without the keys, the owner is not where the user types: the list does not take them.
        if owner.isKeyWindow { makeKey() }
        watch()
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.1
            animator().alphaValue = 1
        }
    }

    func show(_ list: AnyView) { hosting?.rootView = wrap(list) }

    func takeAway() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        let hadKeys = isKeyWindow
        let owner = owner
        owner?.removeChildWindow(self)
        orderOut(nil)
        if hadKeys, let owner, owner.isVisible { owner.makeKey() }
    }

    private func wrap(_ list: AnyView) -> AnyView {
        AnyView(
            list
                .dropdownSurface()
                .fixedSize()
                .onGeometryChange(for: CGSize.self) { $0.size } action: { [weak self] size in
                    self?.place(size)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: isAbove ? .bottomLeading : .topLeading)
        )
    }

    // MARK: Place

    private var room: NSRect { (owner?.screen ?? NSScreen.main)?.visibleFrame ?? .infinite }

    /// On the side asked for, unless it only fits on the other.
    private func goesAbove(_ size: CGSize) -> Bool {
        guard let anchor = anchor(), room.intersects(anchor) else { return edge == .top }
        let below = anchor.minY - DropdownStyle.gap - room.minY
        let above = room.maxY - anchor.maxY - DropdownStyle.gap
        return edge == .top ? above >= size.height || above > below : below < size.height && above > below
    }

    /// Its leading edge on the anchor's, pushed back into the screen.
    private func place(_ size: CGSize) {
        guard size.width > 0, size.height > 0, let anchor = anchor() else { return }
        var origin = NSPoint(
            x: anchor.minX,
            y: isAbove ? anchor.maxY + DropdownStyle.gap : anchor.minY - DropdownStyle.gap - size.height)
        if room.intersects(anchor) {
            origin.x = max(room.minX + 8, min(origin.x, room.maxX - size.width - 8))
        }
        setFrame(NSRect(origin: origin, size: size), display: true)
        invalidateShadow()
    }

    // MARK: Closing

    private func watch() {
        monitor = NSEvent.addLocalMonitorForEvents(
            matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown, .scrollWheel]
        ) { [weak self] event in
            MainActor.assumeIsolated { self?.receive(event) == true } ? nil : event
        }
    }

    /// True when the event stops here.
    private func receive(_ event: NSEvent) -> Bool {
        guard event.window !== self else { return false }
        if event.type == .scrollWheel {
            // The end of the scroll that was going on as the list opened.
            if event.momentumPhase.isEmpty { onClose() }
            return false
        }
        onClose()
        // On what opened it: that click closes the list, it must not open it again.
        guard event.type == .leftMouseDown, let window = event.window, window === owner, let anchor = anchor() else { return false }
        return anchor.contains(window.convertPoint(toScreen: event.locationInWindow))
    }

    override func resignKey() {
        super.resignKey()
        if monitor != nil { onClose() }
    }

    override func sendEvent(_ event: NSEvent) {
        // Échap, unless it gives up an accent being typed.
        if event.type == .keyDown, event.keyCode == 53, (firstResponder as? NSTextView)?.hasMarkedText() != true {
            return onClose()
        }
        super.sendEvent(event)
    }
}
