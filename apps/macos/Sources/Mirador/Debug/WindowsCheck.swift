import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_WINDOWS=1 Mirador --bench-chat-switch <dir>`: the two windows that leave the
/// notch and the main window, « Encoche détachée » and the detached conversation, as
/// the app makes them, on a screen made up far from the real ones (`MIRADOR_CHECK_DARK=1`: in
/// dark, `0`: in light; else as the Mac). Says what each step gives and takes its picture.
/// Neither the core nor the hooks' socket starts; nothing is kept in the user's preferences.
@MainActor
enum WindowsCheck {
    /// A 14-inch screen's room, out of sight.
    private static let screen = CGRect(x: -30_000, y: -30_000, width: 1512, height: 900)

    static func run(to directory: URL) throws {
        NSApplication.shared.setActivationPolicy(.accessory)
        if let dark = ProcessInfo.processInfo.environment["MIRADOR_CHECK_DARK"] {
            NSApplication.shared.appearance = NSAppearance(named: dark == "0" ? .aqua : .darkAqua)
        }
        try notchWindow(to: directory)
        chatWindow(to: directory)
    }

    private static func chatWindow(to directory: URL) {
        let model = BenchChatModel(conversations: [
            BenchConversation.make(index: 41, count: 320), BenchConversation.make(index: 42, count: 90),
            BenchConversation.make(index: 43, count: 40),
        ])
        let ids = model.benchConversations.map(\.id)
        let main = WindowState()
        let store = main.chat.store
        // The user's choices in this (unbundled) binary's preferences, as they were.
        let kept = (store.isFocusView, store.isLinksPanelOpen)
        defer { (store.isFocusView, store.isLinksPanelOpen) = kept }
        store.isFocusView = false
        let windows = ChatWindows(main: main, defaults: nil, screens: { [screen] }) { window in
            let hosting = NSHostingController(rootView: ChatWindowRoot(model: model, window: window))
            hosting.sizingOptions = []
            return hosting
        }
        var mainShown = 0, settingsShown = 0, allHidden = 0
        windows.showMainWindow = { mainShown += 1 }
        windows.showSettings = { settingsShown += 1 }
        windows.onAllHidden = { allHidden += 1 }
        windows.onFocus = { model.setFocusedConversation($0, in: $1) }
        var pointer = NSPoint.zero
        windows.pointer = { pointer }
        func picture(_ name: String, _ controller: ChatWindowController? = nil) {
            guard let window = (controller ?? windows.controllers.first)?.window else { return print("Chat window, \(name): none") }
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("chat-window-\(name).png"))
        }
        func tabs() -> String {
            windows.controllers.map { controller in
                controller.model.tabs.map { tab in
                    let name = tab.chat.selection.sessionId.flatMap { ids.firstIndex(of: $0) }.map { "c\($0)" } ?? "new"
                    return tab === controller.model.selected ? "[\(name)]" : name
                }.joined(separator: " ")
            }.joined(separator: " | ")
        }

        main.chat.open(.session(ids[0]))
        store.drafts[ids[0]] = "Un brouillon gardé"
        windows.detach()
        wait(1.5)
        guard let controller = windows.controllers.first, let window = controller.window else { return print("Chat window: not made") }
        var chat: ChatState { controller.model.selected.chat }
        print("Chat window: \(Int(window.frame.width)) × \(Int(window.frame.height)), on its screen \(screen.contains(window.frame)), visible \(window.isVisible), key \(window.isKeyWindow), over the others \(window.level == .floating), Mirador active \(NSApp.isActive), draft kept \(store.drafts[ids[0]] == "Un brouillon gardé"), over the main one \(main.chat.isOpen)")
        print("Chat window: focused conversation heard \(model.focused ?? "none")")
        picture("1-detached")

        typeAt(in: window, chat: chat, name: "detached")
        picture("1-at")
        chat.popup = nil
        store.drafts[ids[0]] = "Un brouillon gardé"
        wait(0.3)

        // Its header's buttons, in the title bar: from the right, « Réintégrer », the pin.
        click(NSPoint(x: window.frame.width - 8 - 14 - 30, y: window.frame.height - 18), in: window)
        wait(0.4)
        print("Chat window, click on the pin: on top \(controller.model.isPinnedOnTop), level normal \(window.level == .normal)")
        windows.togglePin(of: chat)
        click(NSPoint(x: 120, y: window.frame.height - 20), in: window)
        wait(0.8)
        print("Chat window, click on the title: list \(chat.isListShown ? "shown" : "not shown")")
        func listMenu() -> NSWindow? { NSApp.windows.first { $0 !== window && $0.isVisible && $0.parent === window } }
        if let list = listMenu() { ChatReadingCheck.capture(list, to: directory.appendingPathComponent("chat-window-2-list.png")) }
        chat.listQuery = "scope"
        wait(0.8)
        print("Chat window, « scope » in the list: \(chat.listMatches.count) conversations, \(chat.listMatches.first?.messages ?? 0) messages in the first")
        if let list = listMenu() { ChatReadingCheck.capture(list, to: directory.appendingPathComponent("chat-window-2-list-search.png")) }
        chat.isListShown = false
        chat.listQuery = ""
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

        // The model, then the effort: each its list, a click beside closes it.
        let models = ["opus", "fable", "sonnet", "haiku"]
        chat.popup = ChatPopup(kind: .model, models: models, selected: 0)
        wait(0.4)
        for key: UInt16 in [125, 125] { press("", code: key, in: window) }
        wait(0.3)
        picture("4-model")
        press("\r", code: 36, in: window)
        wait(0.3)
        print("Chat window, ↓ ↓ ↩ in the models: \(store.choices[ids[0]]?.model ?? "none"), list \(chat.popup == nil ? "closed" : "open")")
        chat.popup = ChatPopup(kind: .effort)
        wait(0.4)
        press("", code: 123, in: window)
        wait(0.3)
        picture("4-effort")
        print("Chat window, ← in the effort: \(store.choices[ids[0]]?.effort ?? "none")")
        // Through the application: the clicks beside a list are watched there.
        if let event = NSEvent.mouseEvent(
            with: .leftMouseDown, location: NSPoint(x: window.frame.width / 2, y: window.frame.height - 120),
            modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
            context: nil, eventNumber: 0, clickCount: 1, pressure: 1) {
            NSApplication.shared.sendEvent(event)
        }
        wait(0.3)
        print("Chat window, a click beside the effort: list \(chat.popup == nil ? "closed" : "open")")
        picture("4-model-picked")
        press("\r", code: 36, in: window)
        wait(0.6)
        print("Chat window, ↩: sent \(model.sent), left to send \(store.choices[ids[0]] == nil ? "nothing" : "a choice")")

        // A bookmark on the last answer, then the list of them.
        if let answer = model.benchConversations[0].messages.last(where: { $0.role == .assistant }) {
            Task { _ = await model.setBookmark(ids[0], messageId: answer.id, true) }
            wait(0.2)
            chat.showsBookmarks = true
            wait(0.5)
            print("Chat window, a bookmark: \(store.bookmarks.count) read, \(store.bookmarks(of: ids[0]).count) in this conversation")
            picture("4-bookmarked")
            chat.isListShown = true
            wait(0.6)
            if let list = listMenu() { ChatReadingCheck.capture(list, to: directory.appendingPathComponent("chat-window-2-bookmarks.png")) }
            chat.isListShown = false
            chat.showsBookmarks = false
            wait(0.4)
        }

        chat.toggleLinksPanel()
        wait(0.6)
        picture("4-links-over")
        chat.closeSidePanels()

        // « + » (left of « … », the pin and « Réintégrer »), then ⌘T on a conversation.
        click(NSPoint(x: window.frame.width - 8 - 14 - 90, y: window.frame.height - 18), in: window)
        wait(0.6)
        print("Tabs, click on « + »: \(tabs())")
        picture("5-new")
        click(NSPoint(x: window.frame.width - 8 - 14 - 60, y: window.frame.height - 18), in: window)
        wait(0.4)
        print("Tabs, « + » on a blank one: \(tabs())")
        chat.popup = nil
        for character in ["@", "r"] { press(character, in: window) }
        wait(0.4)
        print("Tabs, « @r » without a project: \(chat.popup.map { "\($0.kind), \($0.projects.count) projects" } ?? "nothing")")
        picture("5-new-at")
        press("\r", code: 36, in: window)
        wait(0.5)
        print("Tabs, ↩ on the first project: \(chat.popup.map { "\($0.kind), « \($0.query) », \($0.files.count) files" } ?? "nothing"), project \(controller.model.selected.selectedWorkspace.map(String.init) ?? "none")")
        picture("5-new-at-files")
        press("\r", code: 36, in: window)
        wait(0.4)
        print("Tabs, ↩ on the file: \(store.attachments[chat.newDraftKey]?.map(\.path) ?? []), text « \(controller.model.selected.commandText) »")
        controller.model.selected.commandText = "Ajoute le scope studio"
        windows.open(.session(ids[1]))
        wait(0.6)
        windows.open(.session(ids[2]))
        wait(0.8)
        print("Tabs, two conversations opened from outside: \(tabs())")
        picture("6-tabs")
        windows.open(.session(ids[0]))
        wait(0.4)
        print("Tabs, one already open: \(tabs()), focused \(model.focused.flatMap { ids.firstIndex(of: $0) }.map { "c\($0)" } ?? "none")")
        press("\t", code: 48, .control, in: window)
        wait(0.3)
        print("Tabs, ⌃Tab: \(tabs()), draft there « \(controller.model.selected.commandText) »")
        press("&", code: 18, .command, in: window)
        wait(0.3)
        print("Tabs, ⌘1: \(tabs())")
        window.setContentSize(ChatWindowSize.minimum)
        wait(0.5)
        picture("6-tabs-smallest")
        window.setContentSize(ChatWindowSize.initial)
        wait(0.4)

        // Drags, as the mouse gives them: along the bar, then out of it.
        let bar = window.frame.height - ChatWindowHeader.height - 1 - ChatTabBar.height / 2
        click(NSPoint(x: 150, y: bar), in: window)
        wait(0.3)
        print("Tabs, click on the second: \(tabs())")
        click(NSPoint(x: 40, y: bar), in: window)
        wait(0.3)
        print("Tabs, click on the first: \(tabs())")
        drag(from: NSPoint(x: 40, y: bar), through: [NSPoint(x: 90, y: bar), NSPoint(x: 200, y: bar)], in: window) { pointer = $0 }
        wait(0.4)
        print("Tabs, the first dragged along the bar: \(tabs())")
        drag(from: NSPoint(x: 40, y: bar), through: [NSPoint(x: 60, y: bar - 60), NSPoint(x: -420, y: bar - 160)], in: window) { pointer = $0 }
        wait(1)
        print("Tabs, the first dropped outside: \(tabs())")
        guard windows.controllers.count == 2, let other = windows.controllers.first, let otherWindow = other.window else {
            return print("Tabs: no second window")
        }
        print("Second window: \(Int(otherWindow.frame.width)) × \(Int(otherWindow.frame.height)), on its screen \(screen.contains(otherWindow.frame)), key \(otherWindow.isKeyWindow), the first key \(window.isKeyWindow), focused \(model.focusedByPlace.count)")
        picture("7-second", other)
        picture("7-first", controller)
        // Back onto the second one.
        let target = NSPoint(x: otherWindow.frame.midX - window.frame.minX, y: otherWindow.frame.midY - window.frame.minY)
        drag(from: NSPoint(x: 40, y: bar), through: [NSPoint(x: 30, y: bar - 80), target], in: window, hold: {
            print("Tabs, over the other window: ring \(other.model.isDropTarget)")
            picture("7-drop-target", other)
        }) { pointer = $0 }
        wait(0.8)
        print("Tabs, one dropped on the other window: \(tabs())")
        picture("7-joined", other)
        windows.gather(into: other.model.selected.chat)
        wait(0.6)
        print("Tabs, « Regrouper les fenêtres »: \(tabs()), first window visible \(window.isVisible)")
        loneTabs(of: windows, tabs: tabs, picture: picture) { pointer = $0 }
        let only = windows.controllers[0]
        guard let onlyWindow = only.window else { return print("Tabs: no window left") }
        mainWindow(main, windows, ids: ids, tabs: tabs, shown: { mainShown })
        press("w", code: 13, .command, in: onlyWindow)
        wait(0.4)
        print("Tabs, ⌘W: \(tabs()), visible \(onlyWindow.isVisible)")

        // A request waits in a conversation; then the window as narrow as it goes.
        func request(_ kind: (RequestView) -> Bool, in session: String) {
            model.pending = model.data.snapshot.pending.filter(kind).prefix(1).map {
                var request = $0
                request.sessionId = session
                return request
            }
        }
        request({ $0.kind != .terminal }, in: ids[1])
        windows.open(.session(ids[1]))
        wait(1)
        picture("8-request", only)
        onlyWindow.setContentSize(ChatWindowSize.minimum)
        wait(0.6)
        picture("8-smallest-request", only)
        request({ $0.kind == .permission }, in: ids[0])
        windows.open(.session(ids[0]))
        wait(0.8)
        picture("8-smallest-permission", only)
        model.pending = []
        onlyWindow.setContentSize(NSSize(width: 1180, height: 720))
        wait(0.4)
        only.model.selected.chat.toggleLinksPanel()
        only.model.selected.chat.listQuery = "scope"
        wait(1.2)
        picture("9-wide", only)
        only.model.selected.chat.closeSidePanels()
        only.model.selected.chat.listQuery = ""

        onlyWindow.performClose(nil)
        wait(0.3)
        print("Chat window, closed: visible \(windows.isVisible), tabs kept, told \(allHidden) time(s), focused \(model.focused ?? "none")")
        windows.openFromOutside(isMainInUse: false)
        wait(0.5)
        print("Chat window, the shortcut: \(tabs()), visible \(onlyWindow.isVisible), over the main one \(main.chat.isOpen)")
        click(NSPoint(x: onlyWindow.frame.width - 8 - 14, y: onlyWindow.frame.height - 18), in: onlyWindow)
        wait(0.4)
        print("Chat window, « Réintégrer »: \(tabs()), over the main one \(main.chat.isOpen) on \(main.chat.selection.sessionId.flatMap { ids.firstIndex(of: $0) }.map { "c\($0)" } ?? "new"), main window asked \(mainShown), prefers detached \(windows.prefersDetached)")
        for controller in windows.controllers { controller.window?.orderOut(nil) }
    }

    /// Two windows, one with a single tab: its bar shows, and the tab goes to the other window by a
    /// drag or by « Déplacer dans… »; dropped nowhere, it takes its window along.
    private static func loneTabs(
        of windows: ChatWindows, tabs: () -> String, picture: (String, ChatWindowController?) -> Void,
        pointer: @escaping (NSPoint) -> Void
    ) {
        guard let first = windows.controllers.first, first.model.tabs.count > 1 else { return print("Lone tab: no tabs to part") }
        func partOne() -> (ChatWindowController, NSWindow)? {
            windows.moveTab(first.model.selected.id, from: first.model, to: nil)
            wait(0.8)
            guard let lone = windows.controllers.first(where: { $0 !== first }), let window = lone.window else { return nil }
            return (lone, window)
        }
        func barPoint(_ window: NSWindow) -> NSPoint {
            NSPoint(x: 60, y: window.frame.height - ChatWindowHeader.height - 1 - ChatTabBar.height / 2)
        }
        guard let (lone, window) = partOne(), let firstWindow = first.window else { return print("Lone tab: no second window") }
        print("Lone tab, « Déplacer dans une nouvelle fenêtre »: \(tabs()), siblings \(first.model.siblings.count) and \(lone.model.siblings.count)")
        picture("10-lone", lone)
        let bar = barPoint(window)
        let before = window.frame
        drag(from: bar, through: [NSPoint(x: 80, y: bar.y - 60), NSPoint(x: -300, y: bar.y - 120)], in: window, pointer: pointer)
        wait(0.5)
        let moved = window.frame
        print("Lone tab, dropped nowhere: \(tabs()), window moved by \(Int(moved.minX - before.minX)),\(Int(moved.minY - before.minY)), on its screen \(screen.contains(moved))")
        let target = NSPoint(x: firstWindow.frame.midX - window.frame.minX, y: firstWindow.frame.midY - window.frame.minY)
        // The two windows apart, as on a wide screen: what is under the pointer is not its own.
        drag(from: bar, through: [NSPoint(x: 80, y: bar.y - 60), target], in: window, hold: {
            print("Lone tab, over the other window: ring \(first.model.isDropTarget)")
        }, pointer: pointer)
        wait(0.8)
        print("Lone tab, dropped on the other window: \(tabs()), its own gone \(!windows.controllers.contains { $0 === lone }), siblings \(first.model.siblings.count)")
        picture("10-lone-joined", first)
        guard let (again, _) = partOne() else { return print("Lone tab: no second window again") }
        let tab = again.model.selected.id
        print("Lone tab, parted again: \(tabs())")
        windows.moveTab(tab, from: again.model, to: first.model.id)
        wait(0.6)
        print("Lone tab, « Déplacer dans l’autre fenêtre »: \(tabs())")
    }

    /// With a conversation detached: what is asked in the main window opens over it, what comes
    /// from elsewhere in the detached window, and a conversation stays in the tab that has it.
    private static func mainWindow(
        _ main: WindowState, _ windows: ChatWindows, ids: [String], tabs: () -> String, shown: () -> Int
    ) {
        func say(_ step: String) {
            let selection = main.chat.selection.sessionId.flatMap { ids.firstIndex(of: $0) }.map { "c\($0)" } ?? "new"
            print("Main window, \(step): over it \(main.chat.isOverWindow) on \(selection), detached \(tabs()), asked in front \(shown()) time(s)")
        }
        print("Main window, a conversation detached: prefers detached \(windows.prefersDetached)")
        main.chat.open()
        wait(0.3)
        say("« Nouvelle tâche »")
        main.chat.close()
        main.startSession(in: 3)
        wait(0.3)
        say("« Nouvelle session » on a workspace, project \(main.pickedWorkspace.map(String.init) ?? "none")")
        main.chat.close()
        main.resetCommand()
        let detached = windows.controllers.flatMap(\.model.tabs).compactMap(\.chat.selection.sessionId)
        if let id = detached.last {
            main.chat.open(.session(id))
            wait(0.3)
            say("a session open in a tab")
        }
        // One more closed, to open it from each side.
        if let controller = windows.controllers.first, let tab = controller.model.tabs.first(where: { $0.chat.selection == .session(ids[2]) }) {
            windows.closeTab(tab.id, in: controller.model)
        }
        wait(0.3)
        main.chat.open(.session(ids[2]))
        wait(0.3)
        say("another session")
        main.chat.close()
        windows.openFromOutside(.session(ids[2]), isMainInUse: false)
        wait(0.5)
        say("the same from the notch")
        windows.openFromOutside(isMainInUse: true)
        wait(0.3)
        say("the shortcut, the main window in use")
        main.chat.close()
    }

    private static func press(_ characters: String, code: UInt16 = 10, _ modifiers: NSEvent.ModifierFlags = [], in window: NSWindow) {
        // The arrows come as the system gives them, for the field's own commands.
        let arrows: [UInt16: Int] = [123: NSLeftArrowFunctionKey, 124: NSRightArrowFunctionKey, 125: NSDownArrowFunctionKey, 126: NSUpArrowFunctionKey]
        let arrow = arrows[code].flatMap(UnicodeScalar.init).map { String(Character($0)) }
        let text = arrow ?? characters
        guard let event = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: arrow == nil ? modifiers : modifiers.union([.function, .numericPad]),
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code)
        else { return }
        NSApplication.shared.sendEvent(event)
        wait(0.1)
    }

    /// The mouse pressed at `start`, moved through `points` (of the window), then released.
    private static func drag(
        from start: NSPoint, through points: [NSPoint], in window: NSWindow, hold: () -> Void = {},
        pointer: (NSPoint) -> Void
    ) {
        func send(_ type: NSEvent.EventType, _ point: NSPoint) {
            pointer(window.convertPoint(toScreen: point))
            guard let event = NSEvent.mouseEvent(
                with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
            else { return }
            window.sendEvent(event)
            wait(0.02)
        }
        send(.leftMouseDown, start)
        var last = start
        for point in points {
            for step in 1...8 {
                let share = CGFloat(step) / 8
                send(.leftMouseDragged, NSPoint(x: last.x + (point.x - last.x) * share, y: last.y + (point.y - last.y) * share))
            }
            last = point
        }
        wait(0.2)
        hold()
        send(.leftMouseUp, last)
    }

    /// « @r » typed in the composer: the project's files.
    static func typeAt(in window: NSWindow, chat: ChatState, name: String) {
        for character in [" ", "@", "r"] {
            guard let event = NSEvent.keyEvent(
                with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, characters: character,
                charactersIgnoringModifiers: character, isARepeat: false, keyCode: 10)
            else { return }
            // The application gives the keys to the key window only, which this one may not be.
            window.sendEvent(event)
            wait(0.15)
        }
        wait(0.5)
        let field = window.firstResponder.map { String(describing: type(of: $0)) } ?? "none"
        print("\(name), « @r » typed in \(field): list \(chat.popup.map { "\($0.kind), \($0.files.count) files, loaded \($0.hasLoaded)" } ?? "none")")
        if chat.popup == nil, let field = window.firstResponder as? NSTextView {
            print("\(name), in the field « \(field.string) », caret \(field.selectedRange().location), marked \(field.hasMarkedText()), delegate \(field.delegate != nil), key \(window.isKeyWindow), draft « \(chat.store.drafts[chat.draftKey] ?? "") »")
        }
        // The chat reads the conversations every two seconds: the list stays.
        wait(2.6)
        print("\(name), the same a little later: list \(chat.popup.map { "\($0.kind), \($0.files.count) files" } ?? "none")")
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
        // One name for every run: macOS may write the emptied file again after it is removed.
        let suite = "app.mirador.check"
        guard let defaults = UserDefaults(suiteName: suite) else { return }
        defaults.removePersistentDomain(forName: suite)
        defer {
            defaults.removePersistentDomain(forName: suite)
            // The domain emptied leaves its file.
            CFPreferencesAppSynchronize(suite as CFString)
            let file = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Preferences/\(suite).plist")
            try? FileManager.default.removeItem(at: file)
        }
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
        controller.show(byUser: false)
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
        again.show(byUser: false)
        wait(0.5)
        print("Small window, opened again: \(Int(again.window.frame.minX - screen.minX)),\(Int(again.window.frame.minY - screen.minY)) from the bottom left (40,30 wanted)")
        again.hide()
        pulledOut(of: model, again, on: screen, into: directory)
    }

    /// The open notch pulled by its head: the window under the pointer, kept where it is dropped,
    /// then folded since nothing waits.
    private static func pulledOut(of model: AppModel, _ floating: NotchWindowController, on screen: CGRect, into directory: URL) {
        let setting = NotchWindowSetting.shared
        let (wasOpen, onChange, onPull, onDrop) = (setting.isOpen, setting.onChange, setting.onPull, setting.onDrop)
        defer {
            (setting.onChange, setting.onPull, setting.onDrop) = (nil, nil, nil)
            setting.isOpen = wasOpen
            (setting.onChange, setting.onPull, setting.onDrop) = (onChange, onPull, onDrop)
        }
        setting.onChange = nil
        setting.isOpen = false
        setting.onChange = { isOpen in if isOpen { floating.show(byUser: true) } else { floating.hide() } }
        setting.onPull = { floating.follow($0) }
        setting.onDrop = { floating.drop() }
        let start = NSPoint(x: screen.midX - 200, y: screen.maxY - 52)
        let notch = NotchController(model: model, sample: .init(frame: screen, pointer: start))
        notch.handle(.expand)
        wait(0.8)
        ChatReadingCheck.capture(notch.window, to: directory.appendingPathComponent("notch-window-7-pulled-from.png"))
        func send(_ type: NSEvent.EventType, _ point: NSPoint) {
            notch.movePointer(to: point)
            guard let event = NSEvent.mouseEvent(
                with: type, location: notch.window.convertPoint(fromScreen: point), modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: notch.window.windowNumber, context: nil,
                eventNumber: 0, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1) else { return }
            notch.window.sendEvent(event)
            wait(0.05)
        }
        send(.leftMouseDown, start)
        for step in 1...10 { send(.leftMouseDragged, NSPoint(x: start.x + CGFloat(step) * 20, y: start.y - CGFloat(step) * 30)) }
        let end = NSPoint(x: start.x + 200, y: start.y - 300)
        wait(0.4)
        let pulled = floating.window.frame
        print("Detached notch, pulled: open \(setting.isOpen), visible \(floating.window.isVisible), under the pointer \(pulled.contains(end)), notch still open \(notch.isExpanded)")
        ChatReadingCheck.capture(floating.window, to: directory.appendingPathComponent("notch-window-8-pulled.png"))
        send(.leftMouseUp, end)
        wait(0.6)
        print("Detached notch, dropped: notch open \(notch.isExpanded), whole \(floating.isExpanded), under the pointer \(floating.window.frame.contains(end))")
        wait(4.2)
        print("Detached notch, later: whole \(floating.isExpanded), on its screen \(screen.contains(floating.window.frame))")
        setting.isOpen = false
        print("Detached notch, « Rattacher »: visible \(floating.window.isVisible)")
        notch.window.orderOut(nil)
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}
