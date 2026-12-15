import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_WINDOWS=1 Mirador --bench-chat-switch <dir>`: the two windows that leave the
/// notch and the main window, « Petite fenêtre flottante » and the detached conversation, as
/// the app makes them, on a screen made up far from the real ones (`MIRADOR_CHECK_DARK=1`: in
/// dark). Says what each step gives
/// and takes its picture. Neither the core nor the hooks' socket starts; nothing is kept in the
/// user's preferences.
@MainActor
enum WindowsCheck {
    /// A 14-inch screen's room, out of sight.
    private static let screen = CGRect(x: -30_000, y: -30_000, width: 1512, height: 900)

    static func run(to directory: URL) throws {
        NSApplication.shared.setActivationPolicy(.accessory)
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_DARK"] != nil {
            NSApplication.shared.appearance = NSAppearance(named: .darkAqua)
        }
        try notchWindow(to: directory)
        chatWindow(to: directory)
    }

    /// The app's windows, with the detached one offscreen and its frame forgotten.
    private final class Presenter: ChatWindowPresenter {
        let controller: ChatWindowController
        var shown = 0, hidden = 0, mainShown = 0
        init(_ controller: ChatWindowController) { self.controller = controller }
        func showChatWindow() { shown += 1; controller.show() }
        func hideChatWindow() { hidden += 1; controller.hide() }
        func applyChatWindowPin() { controller.applyPin() }
        func showMainWindow() { mainShown += 1 }
        var isChatWindowKey: Bool { controller.isKey }
    }

    private static func chatWindow(to directory: URL) {
        let model = BenchChatModel(conversations: [
            BenchConversation.make(index: 41, count: 320), BenchConversation.make(index: 42, count: 90),
        ])
        let state = WindowState()
        let chat = state.chat
        // The user's choices in this (unbundled) binary's preferences, as they were.
        let kept = (chat.isDetached, chat.isPinnedOnTop, chat.isFocusView, chat.isLinksPanelOpen)
        defer {
            if kept.0 { chat.detach() } else { chat.reattach() }
            chat.isPinnedOnTop = kept.1
            chat.isFocusView = kept.2
            chat.isLinksPanelOpen = kept.3
        }
        let controller = ChatWindowController(chat: chat, remembersFrame: false) {
            let hosting = NSHostingController(rootView: ChatWindowRoot(model: model, state: state))
            hosting.sizingOptions = []
            return hosting
        }
        let presenter = Presenter(controller)
        chat.presenter = presenter
        if chat.isDetached { chat.reattach() }
        chat.isPinnedOnTop = true
        chat.isFocusView = false
        func picture(_ name: String) {
            guard let window = controller.window else { return print("Chat window, \(name): none") }
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("chat-window-\(name).png"))
        }
        func place() {
            controller.window?.setFrameOrigin(NSPoint(x: screen.minX + 200, y: screen.minY + 120))
        }

        chat.open(.session(model.benchConversations[0].id))
        chat.drafts[model.benchConversations[0].id] = "Un brouillon gardé"
        chat.detach()
        place()
        wait(1.5)
        guard let window = controller.window else { return print("Chat window: not made") }
        print("Chat window: \(Int(window.frame.width)) × \(Int(window.frame.height)), visible \(window.isVisible), key \(window.isKeyWindow), over the others \(window.level == .floating), Mirador active \(NSApp.isActive), draft kept \(chat.drafts[model.benchConversations[0].id] == "Un brouillon gardé")")
        print("Chat window: focused conversation heard \(model.focused ?? "none")")
        picture("1-detached")

        // Its header's buttons, in the title bar: from the right, « Réintégrer », the pin.
        click(NSPoint(x: window.frame.width - 8 - 14 - 30, y: window.frame.height - 18), in: window)
        wait(0.4)
        print("Chat window, click on the pin: on top \(chat.isPinnedOnTop), level normal \(window.level == .normal)")
        chat.isPinnedOnTop = true
        click(NSPoint(x: 120, y: window.frame.height - 20), in: window)
        wait(0.8)
        print("Chat window, click on the title: list \(chat.isListShown ? "shown" : "not shown")")
        if let list = NSApp.windows.first(where: { $0 !== window && $0.isVisible && $0.parent === window }) {
            ChatReadingCheck.capture(list, to: directory.appendingPathComponent("chat-window-2-list.png"))
        }
        chat.isListShown = false
        wait(0.5)

        ChatReadingCheck.press(.letterF, .command, in: window)
        wait(0.5)
        print("Chat window, ⌘F: search \(chat.find == nil ? "not open" : "open")")
        chat.find?.query = "scope"
        wait(1.2)
        picture("3-search")
        ChatReadingCheck.press(.escape, [], in: window)
        wait(0.3)
        ChatReadingCheck.press(.escape, [], in: window)
        wait(0.3)
        print("Chat window, Échap twice: search \(chat.find == nil ? "closed" : "open"), chat \(chat.isOpen ? "open" : "closed"), visible \(window.isVisible)")

        chat.toggleLinksPanel()
        wait(0.6)
        picture("4-links-over")
        chat.closeSidePanels()
        chat.select(.new)
        wait(0.8)
        picture("5-new")
        chat.popup = ChatPopup(kind: .model)
        wait(0.4)
        picture("5-new-model-list")
        chat.popup = nil
        // A request waits in the other conversation; then the window as narrow as it goes.
        model.pending = model.data.snapshot.pending.filter { $0.kind != .terminal }.prefix(1).map {
            var request = $0
            request.sessionId = model.benchConversations[1].id
            return request
        }
        chat.select(.session(model.benchConversations[1].id))
        wait(1)
        picture("5-request")
        window.setContentSize(ChatWindowSize.minimum)
        place()
        wait(0.6)
        picture("5-smallest-request")
        model.pending = model.data.snapshot.pending.filter { $0.kind == .permission }.prefix(1).map {
            var request = $0
            request.sessionId = model.benchConversations[0].id
            return request
        }
        window.setContentSize(ChatWindowSize.initial)
        place()
        chat.select(.session(model.benchConversations[0].id))
        wait(0.8)
        picture("5-permission")
        window.setContentSize(ChatWindowSize.minimum)
        place()
        wait(0.6)
        picture("5-smallest-permission")
        model.pending = []
        chat.select(.new)
        wait(0.6)
        picture("5-smallest-new")
        chat.select(.session(model.benchConversations[0].id))
        wait(0.8)
        picture("5-smallest")
        chat.select(.session(model.benchConversations[1].id))
        window.setContentSize(NSSize(width: 1180, height: 720))
        place()
        chat.toggleLinksPanel()
        wait(1.2)
        picture("6-wide")
        chat.closeSidePanels()

        window.performClose(nil)
        wait(0.3)
        print("Chat window, closed: visible \(window.isVisible), chat \(chat.isOpen ? "open" : "closed"), still detached \(chat.isDetached)")
        chat.open()
        place()
        wait(0.5)
        print("Chat window, ⌘K: visible \(window.isVisible), detached \(chat.isDetached)")
        click(NSPoint(x: window.frame.width - 8 - 14, y: window.frame.height - 18), in: window)
        wait(0.4)
        print("Chat window, « Réintégrer »: visible \(window.isVisible), detached \(chat.isDetached), chat \(chat.isOpen ? "open" : "closed"), main window asked \(presenter.mainShown)")
    }

    /// A click as the mouse gives it, at a point of the window (from its bottom left).
    private static func click(_ point: NSPoint, in window: NSWindow) {
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            guard let event = NSEvent.mouseEvent(
                with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
            else { return }
            window.sendEvent(event)
            wait(0.05)
        }
    }

    private static func notchWindow(to directory: URL) throws {
        let suite = "app.mirador.check.\(ProcessInfo.processInfo.processIdentifier)"
        guard let defaults = UserDefaults(suiteName: suite) else { return }
        defer { defaults.removePersistentDomain(forName: suite) }
        let model = AppModel()
        let sample = WindowSample().snapshot
        func show(_ requests: [RequestView]) {
            model.showSample(CoreSnapshot(
                pending: requests, sessions: sample.sessions,
                pendingLabel: pendingCountLabel(count: UInt32(requests.count)), runningCount: 3))
        }
        show([])
        let controller = NotchWindowController(model: model, defaults: defaults, screens: { [screen] })
        func step(_ name: String) {
            wait(0.5)
            let frame = controller.window.frame
            let corner = "\(Int(frame.minX - screen.minX)),\(Int(screen.maxY - frame.maxY)) from the top left"
            print("Small window, \(name): \(controller.isExpanded ? "open" : "folded"), \(Int(frame.width)) × \(Int(frame.height)), \(corner), whole on its screen: \(screen.contains(frame))")
            ChatReadingCheck.capture(controller.window, to: directory.appendingPathComponent("notch-window-\(name).png"))
        }
        controller.show()
        step("1-at-rest")
        let requests = Array(sample.pending.prefix(2))
        show(requests)
        step("2-a-request-arrives")
        show(Array(requests.prefix(1)))
        step("3-one-answered")
        show([])
        wait(1.2)
        step("4-all-answered")
        // Dropped at the bottom left, as a drag does.
        controller.window.setFrameOrigin(NSPoint(x: screen.minX + 40, y: screen.minY + 30))
        step("5-moved")
        show(requests)
        step("6-opens-upwards")
        controller.hide()
        show([])
        let again = NotchWindowController(model: model, defaults: defaults, screens: { [screen] })
        again.show()
        wait(0.5)
        print("Small window, opened again: \(Int(again.window.frame.minX - screen.minX)),\(Int(again.window.frame.minY - screen.minY)) from the bottom left (40,30 wanted)")
        again.hide()
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}
