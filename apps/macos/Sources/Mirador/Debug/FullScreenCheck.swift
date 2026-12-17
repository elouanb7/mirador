import AppKit
import SwiftUI

/// `MIRADOR_CHECK_FULLSCREEN=1 Mirador --bench-chat-switch <dir>`: the top of the sidebar in full
/// screen. A real full screen would take the screen from whoever works there: the window, made up
/// far from the real screens, loses its three buttons as it does there, and the controller's word
/// is given by hand. Says which buttons the toolbar has and where, folds the sidebar with its
/// button, and takes the pictures.
@MainActor
enum FullScreenCheck {
    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        CheckActivation.pretend()
        let state = WindowState()
        let hosting = NSHostingController(rootView: MainWindowView(model: BenchChatModel(conversations: []), state: state))
        hosting.sizingOptions = []
        hosting.sceneBridgingOptions = [.toolbars, .title]
        let frame = CGRect(x: -30_000, y: -30_000, width: 1280, height: 720)
        // As `MainWindowController.makeWindow`.
        let window = CheckWindow(
            contentRect: frame, styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentViewController = hosting
        window.toolbarStyle = .unified
        window.titlebarAppearsTransparent = true
        window.titlebarSeparatorStyle = .none
        window.setFrame(frame, display: true)
        window.orderFrontRegardless()
        wait(1.5)

        func picture(_ name: String) {
            wait(0.6)
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("fullscreen-\(name).png"))
        }
        func fullScreen(_ on: Bool) {
            for kind in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
                window.standardWindowButton(kind)?.isHidden = on
            }
            state.isFullScreen = on
            wait(0.8)
        }

        say("window", window: window, state: state); picture("1-window")
        fullScreen(true)
        say("full screen", window: window, state: state); picture("2-full")
        if let button = ownButton(in: window) ?? firstItem(in: window) {
            click(window, at: button.convert(CGPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil))
            print("Full screen, a click on the sidebar's button: \(state.isSidebarHidden ? "folds it" : "nothing")")
        } else {
            print("Full screen: no sidebar button of Mirador's own")
        }
        say("folded", window: window, state: state); picture("3-folded")
        // macOS's own button, beside the page's title, as ⌃⌘S does.
        withAnimation { state.isSidebarHidden = false }
        wait(0.6)
        say("shown again", window: window, state: state); picture("4-shown")
        fullScreen(false)
        say("window again", window: window, state: state); picture("5-window-again")
        window.orderOut(nil)
    }

    /// The toolbar's buttons, from the left: what they say and where they stand (window points,
    /// from the left and from the top).
    private static func say(_ step: String, window: NSWindow, state: WindowState) {
        let height = window.frame.height
        let buttons = views(in: window)
            .filter { $0 is NSButton || $0.className.contains("Button") }
            .filter { !$0.isHiddenOrHasHiddenAncestor && $0.window != nil }
            .map { view -> (CGRect, String) in
                let rect = view.convert(view.bounds, to: nil)
                let name = [view.toolTip, view.accessibilityLabel(), (view as? NSButton)?.title]
                    .compactMap { $0 }.first { !$0.isEmpty } ?? view.className
                return (rect, name)
            }
            .filter { height - $0.0.maxY < 70 }
            .sorted { $0.0.minX < $1.0.minX }
            .map { "« \($0.1) » x \(Int($0.0.minX))…\(Int($0.0.maxX)), y \(Int(height - $0.0.maxY))" }
        let items = (window.toolbar?.items ?? []).map { item -> String in
            let name = item.itemIdentifier.rawValue
            guard let view = item.view, view.window != nil else { return name }
            let rect = view.convert(view.bounds, to: nil)
            return "\(name.prefix(12)) x \(Int(rect.minX))…\(Int(rect.maxX))"
        }
        print("Full screen, \(step): sidebar \(state.isSidebarHidden ? "folded" : "shown"); top buttons: \(buttons)")
        print("    toolbar items: \(items)")
    }

    private static func ownButton(in window: NSWindow) -> NSView? {
        let name = tr("Masquer la barre latérale")
        return views(in: window).first {
            !$0.isHiddenOrHasHiddenAncestor && ($0.toolTip == name || $0.accessibilityLabel() == name)
                && ($0 is NSButton || $0.className.contains("Button"))
        }
    }

    /// The toolbar's first item, when it is no system one: the button SwiftUI hosts there.
    private static func firstItem(in window: NSWindow) -> NSView? {
        guard let item = window.toolbar?.items.first, !item.itemIdentifier.rawValue.hasPrefix("NS"),
              !item.itemIdentifier.rawValue.hasPrefix("com.apple")
        else { return nil }
        return item.view
    }

    /// Every view of the window, the toolbar's included (they hang above the content view).
    private static func views(in window: NSWindow) -> [NSView] {
        var found: [NSView] = []
        var queue = [window.contentView?.superview ?? window.contentView].compactMap { $0 }
        while !queue.isEmpty {
            let view = queue.removeFirst()
            found.append(view)
            queue += view.subviews
        }
        return found
    }

    private static func click(_ window: NSWindow, at point: CGPoint) {
        let events = [NSEvent.EventType.leftMouseDown, .leftMouseUp].compactMap { type in
            NSEvent.mouseEvent(
                with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
        }
        guard events.count == 2 else { return print("Full screen: no click") }
        // A button tracks the mouse until the click ends.
        NSApp.postEvent(events[1], atStart: false)
        window.sendEvent(events[0])
        wait(0.05)
        window.sendEvent(events[1])
        wait(0.6)
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}
