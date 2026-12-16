import AppKit
import MiradorCore
import SwiftUI

/// A detached window's tabs and the one it shows. Alone with one tab, it has no tab bar; from the
/// second window on every one has its bar: a tab to take to the other windows.
@MainActor
@Observable
final class ChatWindowModel: Identifiable {
    nonisolated let id = UUID()
    fileprivate(set) var tabs: [WindowState]
    fileprivate(set) var selected: WindowState
    /// « Toujours au premier plan »: over the other apps' windows.
    fileprivate(set) var isPinnedOnTop: Bool
    fileprivate(set) var isVisible = false
    /// It has the keyboard.
    fileprivate(set) var isKey = false
    /// A tab dragged from another window is over this one: dropped, it joins its tabs.
    fileprivate(set) var isDropTarget = false
    /// The last detached window the user worked in: what Mirador has to say shows there.
    fileprivate(set) var isFront = false
    /// The other detached windows open (`id`): where its tabs can go.
    fileprivate(set) var siblings: [UUID] = []

    fileprivate init(tabs: [WindowState], selected: WindowState, isPinnedOnTop: Bool) {
        self.tabs = tabs
        self.selected = selected
        self.isPinnedOnTop = isPinnedOnTop
    }

    func setPinned(_ isPinned: Bool) { isPinnedOnTop = isPinned }

    func index(of id: UUID) -> Int? { tabs.firstIndex { $0.id == id } }
}

/// The conversations detached from the main window: their windows, the tabs in each, and what
/// goes from one to another. A conversation is open in one tab at most; opening it again shows
/// that tab.
@MainActor
final class ChatWindows {
    /// The chat over the main window.
    let main: WindowState
    private var store: ChatStore { main.chat.store }
    private let makeContent: (ChatWindowModel) -> NSViewController
    /// Nil in the checks: nothing is kept.
    private let defaults: UserDefaults?
    /// The room of each screen, the one in use first; the checks have their own.
    let screens: () -> [NSRect]
    let hasOwnScreens: Bool

    /// The main window in front (« Réintégrer », the pages of Réglages the chat points at).
    var showMainWindow: () -> Void = {}
    var showSettings: () -> Void = {}
    /// Before a window shows: its fields need the app's menus.
    var willShow: () -> Void = {}
    /// The last window left the screen.
    var onAllHidden: () -> Void = {}
    /// The conversation a window has in front, when it takes or loses the keyboard: what waits in
    /// it is answered there, not in the notch. The chat's view says the rest, but SwiftUI draws
    /// nothing in a window that has just left the screen.
    var onFocus: (String?, UUID) -> Void = { _, _ in }

    /// The last one the user worked in first.
    private(set) var controllers: [ChatWindowController] = []
    /// Closed last, when no other was open: ⌘K opens it again with its tabs.
    private var closed: ChatWindowController?
    /// A new conversation closed with its request written: the next one starts from it.
    private var spare: WindowState?

    init(
        main: WindowState, defaults: UserDefaults? = .standard,
        screens: (() -> [NSRect])? = nil,
        content: @escaping (ChatWindowModel) -> NSViewController
    ) {
        self.main = main
        self.defaults = defaults
        self.screens = screens ?? Self.realScreens
        hasOwnScreens = screens != nil
        makeContent = content
        prefersDetached = defaults?.bool(forKey: Self.detachedKey) ?? false
        pinsNewWindows = defaults?.object(forKey: Self.pinnedKey) as? Bool ?? true
        main.chat.windows = self
    }

    private static func realScreens() -> [NSRect] {
        let main = NSScreen.main
        return ([main] + NSScreen.screens.filter { $0 !== main }).compactMap { $0?.visibleFrame }
    }

    // MARK: The user's choices, kept across launches
    // (About this Mac's screens: UserDefaults, not the core's settings.)

    /// What is asked from outside the main window opens in a detached one: since « Détacher »,
    /// until « Réintégrer ».
    private(set) var prefersDetached: Bool {
        didSet { defaults?.set(prefersDetached, forKey: Self.detachedKey) }
    }
    static let detachedKey = "chat.detached"
    /// The last choice of the pin: a new window starts with it.
    private var pinsNewWindows: Bool {
        didSet { defaults?.set(pinsNewWindows, forKey: Self.pinnedKey) }
    }
    static let pinnedKey = "chat.pinnedOnTop"

    // MARK: Reading

    var isVisible: Bool { controllers.contains { $0.isVisible } }
    /// The window with the keyboard.
    var key: ChatWindowController? { controllers.first { $0.isKey } }
    private var front: ChatWindowController? { controllers.first }

    private func controller(of model: ChatWindowModel) -> ChatWindowController? {
        controllers.first { $0.model === model }
    }

    private func place(of chat: ChatState) -> (ChatWindowController, WindowState)? {
        for controller in controllers + [closed].compactMap({ $0 }) {
            if let tab = controller.model.tabs.first(where: { $0.chat === chat }) { return (controller, tab) }
        }
        return nil
    }

    private func place(ofSession id: String) -> (ChatWindowController, WindowState)? {
        for controller in controllers + [closed].compactMap({ $0 }) {
            if let tab = controller.model.tabs.first(where: { $0.chat.selection == .session(id) }) {
                return (controller, tab)
            }
        }
        return nil
    }

    /// The detached window of a tab bar's « Déplacer dans… ».
    func model(_ id: UUID) -> ChatWindowModel? { controllers.first { $0.model.id == id }?.model }

    /// A detached window on the screen has it in a tab.
    func hasTab(ofSession id: String) -> Bool {
        place(ofSession: id).map { $0.0 !== closed } ?? false
    }

    // MARK: Opening

    /// Its tab in front, if a detached window on the screen has it.
    func showTab(ofSession id: String) -> Bool {
        guard let (controller, tab) = place(ofSession: id), controller !== closed else { return false }
        show(controller, tab)
        return true
    }

    /// Asked from outside the main window (the notch, the shortcut, the menus): in the detached
    /// windows once the user took the chat out, the main one left alone; over the main one
    /// otherwise, or when it is the window in use.
    func openFromOutside(_ selection: ChatSelection? = nil, isMainInUse: Bool) {
        if let id = selection?.sessionId, showTab(ofSession: id) { return }
        if prefersDetached, !isMainInUse { return open(selection) }
        showMainWindow()
        main.chat.open(selection)
    }

    /// In the detached windows: the conversation's tab where it is open, else a new one in the
    /// front window. Nil: that window as it was left.
    func open(_ selection: ChatSelection?) {
        if let id = selection?.sessionId, let (controller, tab) = place(ofSession: id) {
            return show(controller, tab)
        }
        guard let controller = front ?? closed else {
            let tab = makeTab()
            if let selection { tab.chat.select(selection) }
            return show(makeWindow([tab]), tab)
        }
        switch selection {
        case nil: show(controller, controller.model.selected)
        case .new: newTab(in: controller)
        case .session, .launched: addTab(selection ?? .new, nil, to: controller)
        }
    }

    /// « + », ⌘T: a new conversation, in the window of `chat`.
    func newTab(beside chat: ChatState) {
        guard let (controller, _) = place(of: chat) else { return }
        newTab(in: controller)
    }

    private func newTab(in controller: ChatWindowController) {
        let model = controller.model
        let tab: WindowState
        if let blank = ([model.selected] + model.tabs).first(where: \.isBlank) {
            tab = blank
        } else {
            tab = spare ?? makeTab()
            spare = nil
            insert(tab, in: model)
        }
        show(controller, tab)
        tab.chat.focusComposer()
    }

    /// A row of the list: its tab where it is open, else in place of the tab shown.
    func select(_ selection: ChatSelection, conversation: ConversationView?, in chat: ChatState) {
        if let id = selection.sessionId, let (controller, tab) = place(ofSession: id), tab.chat !== chat {
            chat.isListShown = false
            return show(controller, tab)
        }
        // A request being written is not replaced: the conversation goes beside it.
        if selection != .new, let (controller, tab) = place(of: chat), tab.chat.selection == .new, !tab.isBlank {
            chat.isListShown = false
            return addTab(selection, conversation, to: controller)
        }
        chat.select(selection, conversation: conversation)
    }

    /// « Ouvrir dans un nouvel onglet » (a detached window's list).
    func openInNewTab(_ conversation: ConversationView, beside chat: ChatState) {
        chat.isListShown = false
        if let (controller, tab) = place(ofSession: conversation.sessionId) { return show(controller, tab) }
        guard let (controller, _) = place(of: chat) else { return }
        addTab(.session(conversation.sessionId), conversation, to: controller)
    }

    /// « Ouvrir dans une nouvelle fenêtre », from any list.
    func openInNewWindow(_ conversation: ConversationView) {
        if let (controller, tab) = place(ofSession: conversation.sessionId) {
            if controller !== closed, controller.model.tabs.count > 1 {
                tearOff(tab, from: controller, at: nil)
            } else {
                show(controller, tab)
            }
            return
        }
        let tab = makeTab()
        tab.chat.select(.session(conversation.sessionId), conversation: conversation)
        show(makeWindow([tab], near: front), tab)
    }

    private func addTab(_ selection: ChatSelection, _ conversation: ConversationView?, to controller: ChatWindowController) {
        let tab: WindowState
        if controller.model.selected.isBlank {
            tab = controller.model.selected
        } else {
            tab = makeTab()
            insert(tab, in: controller.model)
        }
        tab.chat.select(selection, conversation: conversation)
        show(controller, tab)
    }

    // MARK: Between the main window and the others

    /// « Détacher »: the chat over the main window goes to a window of its own, or joins the
    /// front one.
    func detach() {
        prefersDetached = true
        if let id = main.chat.selection.sessionId, let (controller, tab) = place(ofSession: id) {
            main.chat.close()
            return show(controller, tab)
        }
        let tab = makeTab()
        tab.take(from: main)
        main.chat.close()
        if let controller = front {
            if controller.model.selected.isBlank {
                replace(controller.model.selected, with: tab, in: controller.model)
            } else {
                insert(tab, in: controller.model)
            }
            show(controller, tab)
        } else {
            closed?.model.tabs.forEach(keep)
            closed?.closeForGood()
            closed = nil
            show(makeWindow([tab]), tab)
        }
    }

    /// « Réintégrer »: the tab shown goes back over the main window; the other tabs stay.
    func reattach(_ chat: ChatState) {
        guard let (controller, tab) = place(of: chat) else { return }
        prefersDetached = false
        main.take(from: tab)
        remove(tab, from: controller)
        showMainWindow()
        main.chat.open()
    }

    // MARK: Tabs

    private func makeTab() -> WindowState {
        let chat = ChatState(store: store, isDetached: true)
        chat.windows = self
        return WindowState(chat: chat)
    }

    /// Beside the tab shown, as a browser opens a link.
    private func insert(_ tab: WindowState, in model: ChatWindowModel) {
        let index = (model.index(of: model.selected.id) ?? model.tabs.count - 1) + 1
        model.tabs.insert(tab, at: min(max(0, index), model.tabs.count))
    }

    private func replace(_ old: WindowState, with tab: WindowState, in model: ChatWindowModel) {
        guard let index = model.index(of: old.id) else { return insert(tab, in: model) }
        model.tabs[index] = tab
        old.chat.hide()
        old.chat.isOpen = false
    }

    func selectTab(_ id: UUID, in model: ChatWindowModel) {
        guard model.selected.id != id, let index = model.index(of: id) else { return }
        model.selected.chat.hide()
        model.selected = model.tabs[index]
        sync()
        model.selected.chat.focusComposer()
        save()
    }

    /// ⌃Tab, ⌃⇧Tab: around the ends.
    func stepTab(_ delta: Int, in model: ChatWindowModel) {
        guard let index = model.index(of: model.selected.id) else { return }
        let count = model.tabs.count
        selectTab(model.tabs[((index + delta) % count + count) % count].id, in: model)
    }

    func moveTab(_ id: UUID, to index: Int, in model: ChatWindowModel) {
        guard let from = model.index(of: id), from != index, model.tabs.indices.contains(index) else { return }
        let tab = model.tabs.remove(at: from)
        model.tabs.insert(tab, at: index)
        save()
    }

    func closeTab(_ id: UUID, in model: ChatWindowModel) {
        guard let controller = controller(of: model), let index = model.index(of: id) else { return }
        remove(model.tabs[index], from: controller)
    }

    /// The tab's chat asked to close (nothing in the window does: kept for the state's `close`).
    func close(_ chat: ChatState) {
        guard let (controller, tab) = place(of: chat) else { return }
        remove(tab, from: controller)
    }

    /// Out of its window, which closes with its last tab. A request written in it is kept for
    /// the next new conversation.
    private func remove(_ tab: WindowState, from controller: ChatWindowController) {
        let model = controller.model
        guard let index = model.index(of: tab.id) else { return }
        keep(tab)
        guard model.tabs.count > 1 else {
            discard(controller)
            return
        }
        take(index, out: model)
        sync()
        model.selected.chat.focusComposer()
        save()
    }

    /// The tab leaves the window's bar; the next one shows if it did.
    private func take(_ index: Int, out model: ChatWindowModel) {
        let tab = model.tabs[index]
        if model.selected === tab {
            model.selected = index + 1 < model.tabs.count ? model.tabs[index + 1] : model.tabs[index - 1]
        }
        model.tabs.remove(at: index)
        tab.chat.hide()
        tab.chat.isOpen = false
        tab.chat.isWindowKey = false
    }

    private func keep(_ tab: WindowState) {
        if tab.chat.selection == .new, !tab.isBlank { spare = tab }
    }

    // MARK: Dragging a tab out

    private let ghost = ChatTabGhost()
    /// On the screen; the checks have their own.
    var pointer: () -> NSPoint = { NSEvent.mouseLocation }

    /// The window a tab dropped here would join, if not its own.
    private func target(from model: ChatWindowModel) -> ChatWindowController? {
        let point = pointer()
        let order = (NSWindow.windowNumbers(options: []) ?? []).map(\.intValue)
        func depth(_ controller: ChatWindowController) -> Int {
            controller.window.flatMap { order.firstIndex(of: $0.windowNumber) } ?? order.count
        }
        // The topmost there: one hidden behind another is not aimed at.
        let top = controllers.filter { $0.isVisible && $0.window?.frame.contains(point) == true }.min { depth($0) < depth($1) }
        return top?.model === model ? nil : top
    }

    func dragTabOut(_ tab: ChatTabItem, from model: ChatWindowModel) {
        ghost.show(tab, at: pointer())
        setDropTarget(target(from: model))
    }

    func dragTabBack() {
        ghost.hide()
        setDropTarget(nil)
    }

    private func setDropTarget(_ target: ChatWindowController?) {
        for controller in controllers where controller.model.isDropTarget != (controller === target) {
            controller.model.isDropTarget = controller === target
        }
    }

    /// Dropped out of its bar: in the window under it, else in one of its own (its window's only
    /// tab takes the window along).
    func dropTab(_ id: UUID, from model: ChatWindowModel) {
        dragTabBack()
        guard let source = controller(of: model), let index = model.index(of: id) else { return }
        let tab = model.tabs[index]
        if let target = target(from: model) {
            move(tab, from: source, to: target)
            show(target, tab)
        } else if model.tabs.count > 1 {
            tearOff(tab, from: source, at: pointer())
        } else if let window = source.window, !window.frame.contains(pointer()) {
            source.place(beside: window, at: pointer())
            show(source, tab)
        }
    }

    /// « Déplacer dans l’autre fenêtre », without dragging; nil: in a window of its own.
    func moveTab(_ id: UUID, from model: ChatWindowModel, to other: UUID?) {
        guard let source = controller(of: model), let index = model.index(of: id) else { return }
        let tab = model.tabs[index]
        if let other {
            guard let target = controllers.first(where: { $0.model.id == other }), target !== source else { return }
            move(tab, from: source, to: target)
            show(target, tab)
        } else if model.tabs.count > 1 {
            tearOff(tab, from: source, at: nil)
        }
    }

    private func move(_ tab: WindowState, from source: ChatWindowController, to target: ChatWindowController) {
        guard let index = source.model.index(of: tab.id) else { return }
        if source.model.tabs.count > 1 {
            take(index, out: source.model)
        } else {
            discard(source)
        }
        if target.model.selected.isBlank, !tab.isBlank {
            replace(target.model.selected, with: tab, in: target.model)
        } else {
            insert(tab, in: target.model)
        }
    }

    private func tearOff(_ tab: WindowState, from source: ChatWindowController, at point: NSPoint?) {
        guard let index = source.model.index(of: tab.id) else { return }
        take(index, out: source.model)
        let controller = makeWindow([tab], near: source, at: point)
        controller.setPinned(source.model.isPinnedOnTop)
        show(controller, tab)
    }

    /// « Regrouper les fenêtres »: every tab in the window of `chat`.
    func gather(into chat: ChatState) {
        guard let (target, shown) = place(of: chat) else { return }
        for source in controllers where source !== target {
            for tab in source.model.tabs where !tab.isBlank { target.model.tabs.append(tab) }
            for tab in source.model.tabs {
                tab.chat.hide()
                tab.chat.isOpen = false
            }
            source.model.tabs = []
            onFocus(nil, source.model.id)
            source.closeForGood()
        }
        controllers = [target]
        show(target, shown)
    }

    // MARK: Windows

    func togglePin(of chat: ChatState) {
        guard let (controller, _) = place(of: chat) else { return }
        controller.setPinned(!controller.model.isPinnedOnTop)
        pinsNewWindows = controller.model.isPinnedOnTop
        save()
    }

    private func makeWindow(
        _ tabs: [WindowState], near other: ChatWindowController? = nil, at point: NSPoint? = nil
    ) -> ChatWindowController {
        let model = ChatWindowModel(tabs: tabs, selected: tabs[0], isPinnedOnTop: pinsNewWindows)
        let controller = ChatWindowController(model: model, windows: self, content: makeContent(model))
        if let other = other?.window {
            controller.place(beside: other, at: point)
        } else {
            controller.place(frame: defaults?.string(forKey: Self.frameKey).map(NSRectFromString))
        }
        controllers.append(controller)
        return controller
    }

    private func show(_ controller: ChatWindowController, _ tab: WindowState, takesKeyboard: Bool = true) {
        if controller === closed {
            closed = nil
            controllers.append(controller)
        }
        let model = controller.model
        if model.selected !== tab, model.index(of: tab.id) != nil {
            model.selected.chat.hide()
            model.selected = tab
        }
        willShow()
        model.isVisible = true
        controller.show(takesKeyboard: takesKeyboard)
        if takesKeyboard { bringForward(controller) }
        sync()
        if takesKeyboard { tab.chat.focusComposer() }
        save()
    }

    private func bringForward(_ controller: ChatWindowController) {
        guard let index = controllers.firstIndex(where: { $0 === controller }), index > 0 else { return }
        controllers.remove(at: index)
        controllers.insert(controller, at: 0)
    }

    /// The window leaves the screen with nothing to open again.
    private func discard(_ controller: ChatWindowController) {
        for tab in controller.model.tabs {
            tab.chat.hide()
            tab.chat.isOpen = false
            tab.chat.isWindowKey = false
        }
        controllers.removeAll { $0 === controller }
        onFocus(nil, controller.model.id)
        controller.closeForGood()
        sync()
        save()
        if !isVisible { DispatchQueue.main.async { [onAllHidden] in onAllHidden() } }
    }

    /// Each tab knows whether it is on screen and has the keyboard.
    fileprivate func sync() {
        for controller in controllers + [closed].compactMap({ $0 }) {
            let model = controller.model
            let isFront = controller === front
            if model.isFront != isFront { model.isFront = isFront }
            let siblings = controller === closed ? [] : controllers.filter { $0 !== controller }.map(\.model.id)
            if Set(model.siblings) != Set(siblings) { model.siblings = siblings }
            for tab in model.tabs {
                let isOpen = model.isVisible && tab === model.selected
                let isKey = isOpen && model.isKey
                if tab.chat.isOpen != isOpen { tab.chat.isOpen = isOpen }
                if tab.chat.isWindowKey != isKey { tab.chat.isWindowKey = isKey }
            }
        }
    }

    // MARK: What the windows tell

    func windowBecameKey(_ controller: ChatWindowController, _ isKey: Bool) {
        controller.model.isKey = isKey
        if isKey { bringForward(controller) }
        sync()
        onFocus(isKey ? controller.model.selected.chat.selection.sessionId : nil, controller.model.id)
        if isKey { save() }
    }

    /// Its red button, or ⌘W on its last tab: the last window keeps its tabs for ⌘K; of several,
    /// it goes.
    func windowClosed(_ controller: ChatWindowController) {
        guard controllers.contains(where: { $0 === controller }) else { return }
        controllers.removeAll { $0 === controller }
        controller.model.isVisible = false
        controller.model.isKey = false
        onFocus(nil, controller.model.id)
        controller.model.tabs.forEach {
            $0.chat.hide()
            $0.forgetPickWithoutDraft()
        }
        if controllers.isEmpty {
            closed = controller
        } else {
            controller.model.tabs.forEach(keep)
        }
        sync()
        save()
        // Once it is off the screen.
        if controllers.isEmpty { DispatchQueue.main.async { [onAllHidden] in onAllHidden() } }
    }

    func windowMoved(_ controller: ChatWindowController) {
        if let frame = controller.window?.frame { defaults?.set(NSStringFromRect(frame), forKey: Self.frameKey) }
        save()
    }

    // MARK: Kept across launches

    private static let frameKey = "chat.windowFrame"
    private static let windowsKey = "chat.windows"

    /// A window as it was left: its place, its pin, the conversations in its tabs (« » for a new
    /// one).
    private struct Saved: Codable {
        var frame: String
        var isPinned: Bool
        var tabs: [String]
        var selected: Int
    }

    private var isRestoring = false
    private var isSaving = false

    /// A tab's conversation changed.
    func tabsChanged() { save() }

    /// The windows on screen, after the changes of this turn.
    private func save() {
        guard defaults != nil, !isRestoring, !isSaving else { return }
        isSaving = true
        DispatchQueue.main.async { [weak self] in self?.saveNow() }
    }

    private func saveNow() {
        isSaving = false
        let saved = controllers.compactMap { controller -> Saved? in
            guard let frame = controller.window?.frame else { return nil }
            let model = controller.model
            return Saved(
                frame: NSStringFromRect(frame), isPinned: model.isPinnedOnTop,
                tabs: model.tabs.map { $0.chat.selection.sessionId ?? "" },
                selected: model.index(of: model.selected.id) ?? 0)
        }
        defaults?.set(try? JSONEncoder().encode(saved), forKey: Self.windowsKey)
    }

    /// Some were open when Mirador quit.
    static var hasWindowsToRestore: Bool {
        guard let data = UserDefaults.standard.data(forKey: windowsKey) else { return false }
        return (try? JSONDecoder().decode([Saved].self, from: data))?.isEmpty == false
    }

    /// At launch: the windows open when Mirador quit (an update relaunches it), where they were,
    /// without taking the keyboard from the app in use.
    func restore() {
        guard let data = defaults?.data(forKey: Self.windowsKey),
              let saved = try? JSONDecoder().decode([Saved].self, from: data)
        else { return }
        isRestoring = true
        // The front one last, over the others.
        for window in saved.reversed() where !window.tabs.isEmpty {
            let tabs = window.tabs.map { id in
                let tab = makeTab()
                if !id.isEmpty { tab.chat.select(.session(id)) }
                return tab
            }
            let controller = makeWindow(tabs)
            controller.place(frame: NSRectFromString(window.frame))
            controller.setPinned(window.isPinned)
            show(controller, tabs[min(max(0, window.selected), tabs.count - 1)], takesKeyboard: false)
            bringForward(controller)
        }
        isRestoring = false
        sync()
    }
}
