import AppKit
import SwiftUI

/// `MIRADOR_CHECK_FULLSCREEN=1 Mirador --bench-chat-switch <dir>`: the top of the sidebar in full
/// screen. A real full screen would take the screen from whoever works there: the window, made up
/// far from the real screens, loses its three buttons as it does there, and the controller's word
/// is given by hand. Says how wide the sidebar is, where its first row stands and whether a click
/// there under the toolbar reaches it, folds the sidebar with its button, and takes the pictures.
@MainActor
enum FullScreenCheck {
    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        CheckActivation.pretend()
        let state = WindowState()
        state.destination = .activity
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

        // The first click of a new window only wakes it.
        click(window, at: CGPoint(x: 700, y: 300))
        say("window", window: window, state: state); picture("1-window")
        fullScreen(true)
        say("full screen", window: window, state: state); picture("2-full")
        if let row = firstRow(in: window) {
            state.destination = .activity
            wait(0.4)
            click(window, at: CGPoint(x: row.midX, y: row.midY))
            print("Full screen, a click on the first row, \(Int(window.frame.height - row.maxY)) pt from the top: \(state.destination == .overview ? "opens « Vue d’ensemble »" : "nothing")")
        }
        if let button = sidebarButton(in: window) {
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

    /// The sidebar's width, where its list and first row stand (points from the top), and the
    /// toolbar's items from the left.
    private static func say(_ step: String, window: NSWindow, state: WindowState) {
        let height = window.frame.height
        let split = views(in: window).compactMap { $0 as? NSSplitView }.first
        let widths = split?.arrangedSubviews.map { Int($0.frame.width) } ?? []
        var where_ = "no list"
        if let list = list(in: window) {
            let top = Int(height - list.convert(list.bounds, to: nil).maxY)
            let row = firstRow(in: window).map { "first row \(Int(height - $0.maxY))…\(Int(height - $0.minY))" } ?? "no row"
            where_ = "list from \(top), inset \(Int(list.contentInsets.top)), \(row)"
        }
        let items = (window.toolbar?.items ?? []).map { item -> String in
            let name = item.itemIdentifier.rawValue
            guard let view = item.view, view.window != nil else { return String(name.prefix(24)) }
            let rect = view.convert(view.bounds, to: nil)
            return "\(name.prefix(12)) x \(Int(rect.minX))…\(Int(rect.maxX))"
        }
        print("Full screen, \(step): sidebar \(state.isSidebarHidden ? "folded" : "shown"), columns \(widths), \(where_)")
        print("    toolbar: \(items)")
    }

    private static func list(in window: NSWindow) -> NSScrollView? {
        views(in: window).first { ($0 as? NSScrollView)?.documentView is NSTableView } as? NSScrollView
    }

    /// The first row of the sidebar (« Vue d’ensemble »), in window points.
    private static func firstRow(in window: NSWindow) -> CGRect? {
        guard let table = list(in: window)?.documentView as? NSTableView, table.numberOfRows > 0,
              !table.isHiddenOrHasHiddenAncestor
        else { return nil }
        // The first section has no title: its header is a row 0 pt high.
        guard let row = (0 ..< table.numberOfRows).first(where: { table.rect(ofRow: $0).height > 1 }) else { return nil }
        return table.convert(table.rect(ofRow: row), to: nil)
    }

    /// Mirador's own button: the toolbar's leftmost item SwiftUI hosts, in full screen.
    private static func sidebarButton(in window: NSWindow) -> NSView? {
        (window.toolbar?.items ?? [])
            .filter { !$0.itemIdentifier.rawValue.hasPrefix("NS") && !$0.itemIdentifier.rawValue.hasPrefix("com.apple") }
            .compactMap(\.view)
            .filter { $0.window != nil }
            .min { $0.convert($0.bounds, to: nil).minX < $1.convert($1.bounds, to: nil).minX }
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
        // A button or a table tracks the mouse until the click ends.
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
