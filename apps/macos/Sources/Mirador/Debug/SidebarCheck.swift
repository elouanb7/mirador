import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_SIDEBAR=1 Mirador --bench-chat-switch <dir>`: the sidebar in a real window made
/// up far from the real screens, too short for its rows, while a new version arrives, then goes.
/// Says where its list stands and whether its first and last rows can still be reached, and takes
/// its pictures.
@MainActor
enum SidebarCheck {
    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        let data = WindowSample()
        CheckActivation.pretend()
        let hosting = NSHostingController(rootView: SidebarCheckRoot(data: data))
        hosting.sizingOptions = []
        hosting.sceneBridgingOptions = [.toolbars, .title]
        // As `MainWindowController.makeWindow`.
        let window = CheckWindow(
            contentRect: CGRect(x: -30_000, y: -30_000, width: 1000, height: 560),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentViewController = hosting
        window.toolbarStyle = .unified
        window.titlebarAppearsTransparent = true
        window.titlebarSeparatorStyle = .none
        window.setFrame(CGRect(x: -30_000, y: -30_000, width: 1000, height: 560), display: true)
        window.orderFrontRegardless()
        wait(1.5)
        guard let list = list(in: window) else { return print("Sidebar: no list") }

        func picture(_ name: String) {
            wait(0.4)
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("sidebar-\(name).png"))
        }
        func say(_ step: String) {
            let clip = list.contentView
            let visible = clip.convert(clip.bounds, to: nil)
            print("Sidebar, \(step): list \(Int(list.frame.height)) pt high, insets \(Int(list.contentInsets.top)) / \(Int(list.contentInsets.bottom)), rows \(Int(list.documentView?.frame.height ?? 0)) pt, scrolled to \(Int(clip.bounds.minY)), seen \(Int(visible.minY))…\(Int(visible.maxY))")
        }
        // Through the application, `y` points from the bottom of the window: what listens to the
        // wheel is heard there.
        func scroll(_ delta: Int32, at y: CGFloat = 450) {
            for _ in 0 ..< 12 {
                if let cg = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0),
                   let event = NSEvent(cgEvent: cg) {
                    AimedEvent.window = window
                    AimedEvent.point = NSPoint(x: 100, y: y)
                    object_setClass(event, AimedEvent.self)
                    NSApp.sendEvent(event)
                }
                wait(0.03)
            }
            wait(0.3)
        }
        func click(at y: CGFloat) {
            let events = [NSEvent.EventType.leftMouseDown, .leftMouseUp].compactMap { type in
                NSEvent.mouseEvent(
                    with: type, location: NSPoint(x: 100, y: y), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                    windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
            }
            guard events.count == 2 else { return print("Sidebar: no click") }
            // A table waits for the end of the click itself.
            NSApp.postEvent(events[1], atStart: false)
            window.sendEvent(events[0])
            wait(0.05)
            window.sendEvent(events[1])
            wait(0.4)
        }

        say("at rest"); picture("1-rest")
        AppUpdater.shared.showForPreview(.ready("0.3.0"))
        wait(0.8)
        say("a version arrives"); picture("2-notice")
        scroll(200)
        say("scrolled up"); picture("3-up")
        scroll(-200)
        say("scrolled down"); picture("4-down")
        scroll(200)
        say("scrolled up again"); picture("5-up")
        AppUpdater.shared.showForPreview(.idle)
        wait(0.8)
        say("the notice gone"); picture("6-gone")
        // The notice comes while the list is at its end.
        scroll(-200)
        say("down, without it")
        AppUpdater.shared.showForPreview(.ready("0.3.0"))
        wait(0.8)
        say("it comes at the end"); picture("7-notice-at-end")
        scroll(200)
        say("then up"); picture("8-up")
        // The pointer on the notice's own text.
        scroll(-200, at: 295)
        say("scrolled down from the notice")
        scroll(200, at: 295)
        say("scrolled up from the notice")
        // The first click of a new window only wakes it.
        click(at: 530)
        let before = SidebarCheckRoot.probe.selection
        click(at: 270)
        print("Sidebar, a click on the notice beside its button: page \(SidebarCheckRoot.probe.selection == before ? "unchanged" : "changed")")
        click(at: 405)
        print("Sidebar, a click on « À relire »: \(SidebarCheckRoot.probe.selection == .review ? "opens it" : "nothing")")
        // The keyboard is in the list now: its mark keeps the same grey, and the arrows move it.
        let holdsKeys = window.firstResponder is NSTableView
        picture("10-clicked")
        if let down = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: window.windowNumber, context: nil, characters: "\u{F701}", charactersIgnoringModifiers: "\u{F701}",
            isARepeat: false, keyCode: 125) {
            window.sendEvent(down)
            wait(0.4)
        }
        print("Sidebar, ↓ after the click (keyboard in the list: \(holdsKeys)): \(SidebarCheckRoot.probe.selection == .wrapUp ? "« Suivi »" : "nothing")")
        picture("11-arrow")
        var installs = 0
        AppUpdater.shared.showForPreview(.ready("0.3.0")) { installs += 1 }
        click(at: 228)
        print("Sidebar, a click on the notice's button: heard \(installs) time")
        // The plan's usage read after the window opened.
        SidebarCheckRoot.probe.usage = nil
        wait(0.8)
        say("no usage")
        SidebarCheckRoot.probe.usage = WindowSample.usage
        wait(0.8)
        say("the usage arrives"); picture("9-usage")
        AppUpdater.shared.showForPreview(.idle)
        window.orderOut(nil)
    }

    private static func list(in window: NSWindow) -> NSScrollView? {
        var views = [window.contentView?.superview ?? window.contentView].compactMap { $0 }
        while !views.isEmpty {
            let view = views.removeFirst()
            if let scroll = view as? NSScrollView, scroll.documentView is NSTableView { return scroll }
            views += view.subviews
        }
        return nil
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}

/// A wheel event made here carries no window, and the application drops it: this one says where it
/// happens. It must keep no storage of its own, as it takes the place of an event already made.
private final class AimedEvent: NSEvent {
    nonisolated(unsafe) static weak var window: NSWindow?
    nonisolated(unsafe) static var point = NSPoint.zero

    override var window: NSWindow? { Self.window }
    override var windowNumber: Int { Self.window?.windowNumber ?? 0 }
    override var locationInWindow: NSPoint { Self.point }
}

private struct SidebarCheckRoot: View {
    @MainActor @Observable
    final class Probe {
        var selection: WindowDestination? = .overview
        var usage: UsageView? = WindowSample.usage
    }

    static let probe = Probe()

    let data: WindowSample

    var body: some View {
        NavigationSplitView {
            SidebarView(
                selection: Bindable(Self.probe).selection, workspaces: data.workspaces, pendingCount: data.snapshot.pending.count,
                reviewCount: 3, linearCount: 3, validationCount: 3, usage: Self.probe.usage,
                sessionCount: data.snapshot.sessions.count, unsortedCount: 1)
                .navigationSplitViewColumnWidth(min: 200, ideal: Theme.Size.sidebarWidth, max: 300)
        } detail: {
            Palette.paper
                .frame(minWidth: 560, maxWidth: .infinity, maxHeight: .infinity)
                .toolbar { ToolbarItem { Text("Mirador") } }
                .toolbar(removing: .title)
                .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
        }
    }
}
