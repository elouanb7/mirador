import AppKit
import SwiftUI

extension View {
    /// Calls `action` on a click anywhere else than in this view, or than in the views marked
    /// `opensPopups()`: the click still does what it was for. `keepsTyping`: a click in a text
    /// field does not count (a list that follows what is typed lives with the caret).
    func onOutsideClick(keepsTyping: Bool = false, perform action: @escaping () -> Void) -> some View {
        modifier(OutsideClick(keepsTyping: keepsTyping, action: action))
    }

    /// On a button with a popover: once it closes, AppKit puts the caret in the window's first
    /// text field, where nobody was typing. This takes it out again.
    func keepsFocusOut(whenClosed isPresented: Bool) -> some View {
        modifier(FocusOut(isPresented: isPresented))
    }

    /// Buttons that open and close a list themselves.
    func opensPopups() -> some View {
        modifier(PopupOpener())
    }
}

/// Not in the previews: the renderer cannot draw an AppKit view.
private struct OutsideClick: ViewModifier {
    let keepsTyping: Bool
    let action: () -> Void
    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    func body(content: Content) -> some View {
        if isStatic || drawsFieldsAsText {
            content
        } else {
            content.background(OutsideClickReader(keepsTyping: keepsTyping, action: action))
        }
    }
}

private struct PopupOpener: ViewModifier {
    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    func body(content: Content) -> some View {
        if isStatic || drawsFieldsAsText { content } else { content.background(PopupOpenerZone()) }
    }
}

private struct OutsideClickReader: NSViewRepresentable {
    let keepsTyping: Bool
    let action: () -> Void

    func makeNSView(context: Context) -> OutsideClickView { OutsideClickView() }

    func updateNSView(_ view: OutsideClickView, context: Context) {
        view.keepsTyping = keepsTyping
        view.action = action
    }

    static func dismantleNSView(_ view: OutsideClickView, coordinator: ()) { view.stop() }
}

/// Watches the clicks while it is in a window.
private final class OutsideClickView: NSView {
    var keepsTyping = false
    var action: () -> Void = {}
    private var monitor: Any?

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        stop()
        guard window != nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] event in
            MainActor.assumeIsolated { self?.receive(event) }
            return event
        }
    }

    func stop() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
    }

    private func receive(_ event: NSEvent) {
        guard let window else { return }
        if event.window === window {
            let point = event.locationInWindow
            if contains(point) || PopupOpenerView.all.allObjects.contains(where: { $0.window === window && $0.contains(point) }) {
                return
            }
            if keepsTyping, let content = window.contentView,
               content.hitTest(content.superview?.convert(point, from: nil) ?? point) is NSTextView {
                return
            }
        }
        action()
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

private struct PopupOpenerZone: NSViewRepresentable {
    func makeNSView(context: Context) -> PopupOpenerView { PopupOpenerView() }
    func updateNSView(_ view: PopupOpenerView, context: Context) {}
}

private final class PopupOpenerView: NSView {
    static let all = NSHashTable<PopupOpenerView>.weakObjects()

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil { Self.all.remove(self) } else { Self.all.add(self) }
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

private extension NSView {
    /// A point of the window falls in it.
    func contains(_ windowPoint: NSPoint) -> Bool { bounds.contains(convert(windowPoint, from: nil)) }
}

private struct FocusOut: ViewModifier {
    let isPresented: Bool
    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    func body(content: Content) -> some View {
        if isStatic || drawsFieldsAsText {
            content
        } else {
            content.background(FocusOutReader(isPresented: isPresented))
        }
    }
}

private struct FocusOutReader: NSViewRepresentable {
    let isPresented: Bool

    func makeNSView(context: Context) -> FocusOutView { FocusOutView() }

    func updateNSView(_ view: FocusOutView, context: Context) { view.isPresented = isPresented }
}

private final class FocusOutView: NSView {
    private var wasTyping = false

    var isPresented = false {
        didSet {
            guard isPresented != oldValue else { return }
            if isPresented {
                wasTyping = window?.firstResponder is NSText
            } else if !wasTyping {
                Task { await takeOut() }
            }
        }
    }

    /// The caret comes a little after the popover goes. A click since then is the user's own.
    private func takeOut() async {
        let closed = ProcessInfo.processInfo.systemUptime
        for _ in 0..<12 {
            if let event = NSApp.currentEvent, event.type == .leftMouseDown, event.timestamp > closed - 0.3,
               event.window === window, isTextField(at: event.locationInWindow) { return }
            if window?.firstResponder is NSText {
                window?.makeFirstResponder(nil)
                return
            }
            try? await Task.sleep(for: .milliseconds(40))
        }
    }

    private func isTextField(at point: NSPoint) -> Bool {
        guard let frame = window?.contentView?.superview else { return false }
        let hit = frame.hitTest(point)
        return hit is NSTextField || hit is NSText
    }
}
