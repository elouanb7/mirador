import AppKit
import SwiftUI

/// The main window of Mirador. Closing it only hides it: the app keeps running in the notch.
/// While the window is open Mirador is a regular app (Dock icon, menu bar, ⌘-Tab). When it
/// closes, the Dock icon stays if Réglages › « Icône dans le Dock » is on; otherwise Mirador
/// goes back to the notch alone.
@MainActor
final class MainWindowController: NSObject, NSWindowDelegate {
    private let model: AppModel
    private let state = WindowState()
    private var window: NSWindow?
    /// « Détacher »: the conversations in windows of their own.
    private let chatWindows: ChatWindows

    /// Smallest size of the window, in points.
    static let minimumSize = NSSize(width: 960, height: 640)
    /// Size of the window the first time it opens.
    static let initialSize = NSSize(width: 1180, height: 780)

    init(model: AppModel) {
        self.model = model
        chatWindows = ChatWindows(main: state) { window in
            let hosting = NSHostingController(
                rootView: ChatWindowRoot(model: model, window: window)
                    .environment(\.requestContext, model.requestContextLoader))
            hosting.sizingOptions = []
            return hosting
        }
        super.init()
        // Their fields need Édition (⌘C, ⌘V), as the main window's.
        chatWindows.willShow = { Self.becomeRegularApp() }
        chatWindows.onAllHidden = { [weak self] in self?.leaveDockIfAlone() }
        chatWindows.onFocus = { model.setFocusedConversation($0, in: $1) }
        chatWindows.showMainWindow = { [weak self] in self?.show() }
        chatWindows.showSettings = { [weak self] in self?.go(to: .settings) }
        // Follow-up messages are sent from either window.
        FollowUpSender.shared.model = model
        let actions = MenuActions.shared
        actions.go = { [weak self] destination in self?.go(to: destination) }
        actions.newConversation = { [weak self] in self?.showNewConversation() }
        actions.toggleChat = { [weak self] in self?.toggleChat() }
    }

    /// Brings the window to the front (creating it the first time) and activates Mirador.
    func show() {
        let window = self.window ?? makeWindow()
        self.window = window
        Self.becomeRegularApp()
        if window.isMiniaturized { window.deminiaturize(nil) }
        NSApp.activate()
        window.makeKeyAndOrderFront(nil)
        // Linear is read every 60 s while the window is open.
        model.setLinearWindowOpen(true)
    }

    /// The global shortcut, the menu bar icon: the ⌘K chat open and its composer focused.
    func showChat() {
        openChat()
    }

    /// At launch: the detached conversations open when Mirador quit.
    func restoreChatWindows() { chatWindows.restore() }

    private func openChat(_ selection: ChatSelection? = nil) {
        // In use: it has the keyboard, or it shows this very conversation.
        let showsIt = selection != nil && state.chat.isOverWindow && state.chat.selection == selection
        chatWindows.openFromOutside(
            selection, isMainInUse: isMainWindowVisible && (showsIt || window?.isKeyWindow == true))
    }

    /// The menus' pages (« Vue d’ensemble » ⌘1…, « Réglages… » ⌘,): the window in front on it.
    func go(to destination: WindowDestination) {
        state.destination = destination
        show()
    }

    /// « Nouvelle conversation » (⌘N): the chat on a new conversation, its field focused; in the
    /// detached window the user works in, a tab.
    func showNewConversation() {
        if chatWindows.key != nil { chatWindows.open(.new) } else { openChat(.new) }
    }

    /// ⌘K from the menu: as the window's own shortcut, the chat opened or closed. In the detached
    /// chat, the conversations.
    func toggleChat() {
        if let window = chatWindows.key {
            window.model.selected.chat.isListShown.toggle()
        } else if state.chat.isOverWindow, isMainWindowVisible {
            show()
            state.chat.close()
        } else {
            openChat()
        }
    }

    /// The window in front on Réglages › Général, « Mises à jour » lit up.
    func showUpdates() {
        SettingsNavigation.prepare(.general, highlight: .updateCheck)
        state.destination = .settings
        show()
    }

    /// The chat open on a session's conversation (one Mirador runs).
    func showConversation(_ sessionId: String) {
        openChat(.session(sessionId))
    }

    private func makeWindow() -> NSWindow {
        let window = Self.makeWindow(
            rootView: MainWindowView(model: model, state: state)
                .environment(\.requestContext, model.requestContextLoader)
        )
        window.delegate = self
        if !window.setFrameUsingName(Self.autosaveName) {
            window.center()
        }
        window.setFrameAutosaveName(Self.autosaveName)
        // V2: live thumbnails follow this window's visibility.
        ThumbnailService.shared.attach(window: window, model: model) { [state] in state.destination }
        return window
    }

    /// The window and its SwiftUI content, without showing it (the previews use it too).
    /// The checks give a class of their own, which stays off the screens.
    static func makeWindow<Content: View>(rootView: Content, as windowClass: NSWindow.Type = NSWindow.self) -> NSWindow {
        let hosting = NSHostingController(rootView: rootView)
        // The window decides its size; SwiftUI fills the toolbar and the title.
        hosting.sizingOptions = []
        hosting.sceneBridgingOptions = [.toolbars, .title]

        let window = windowClass.init(
            contentRect: NSRect(origin: .zero, size: initialSize),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.contentViewController = hosting
        window.setContentSize(initialSize)
        window.contentMinSize = minimumSize
        window.title = "Mirador"
        window.toolbarStyle = .unified
        // macOS 27 draws the toolbar on a band of its own, lighter than the page: transparent, the
        // page runs under it again, as on macOS 26.
        window.titlebarAppearsTransparent = true
        window.titlebarSeparatorStyle = .none
        window.isReleasedWhenClosed = false
        window.tabbingMode = .disallowed
        window.collectionBehavior.insert(.fullScreenPrimary)
        return window
    }

    private static let autosaveName = "MiradorMainWindow"

    // MARK: NSWindowDelegate

    func windowWillClose(_ notification: Notification) {
        // Linear is read every 5 min again.
        model.setLinearWindowOpen(false)
        // Nothing is drawn in a closed window: its chat would stay the one in front, and the
        // notch would keep quiet about its requests.
        model.setFocusedConversation(nil, in: state.id)
        if !chatWindows.isVisible { leaveDock() }
    }

    /// Back to the notch alone, unless the Dock icon is asked for.
    private func leaveDock() {
        if !(model.settings?.showInDock ?? true) {
            NSApp.setActivationPolicy(.accessory)
        }
    }

    /// The detached chat was the last window.
    private func leaveDockIfAlone() {
        if !isVisible { leaveDock() }
    }

    /// Dock icon, ⌘-Tab and the app's menus.
    static func becomeRegularApp() {
        if NSApp.activationPolicy() != .regular {
            NSApp.setActivationPolicy(.regular)
        }
        installMainMenuIfNeeded()
    }

    private var isMainWindowVisible: Bool { window?.isVisible ?? false }

    /// Whether a window is on screen, the main one or a detached conversation (the Dock icon stays
    /// while one is).
    var isVisible: Bool { isMainWindowVisible || chatWindows.isVisible }

    // MARK: Menu bar

    /// The language the main menu is written in.
    private static var mainMenuLanguage: String?

    /// Mirador starts as an accessory app, without a main menu. Once the window is a regular
    /// app, text fields need Édition (⌘C, ⌘V, ⌘A) and the window needs ⌘W and ⌘M.
    private static func installMainMenuIfNeeded() {
        guard NSApp.mainMenu == nil else { return }
        installMainMenu()
    }

    /// French says « Annuler » for Undo and for Cancel: the Edit menu's item has its context.
    private static var undoTitle: String {
        tr("Annuler", context: "menu Édition")
    }

    /// « Langue » changed: the main menu, once installed, is written again in the new one.
    static func updateMainMenuLanguage() {
        guard NSApp.mainMenu != nil, mainMenuLanguage != Localizer.shared.language else { return }
        installMainMenu()
    }

    private static func installMainMenu() {
        mainMenuLanguage = Localizer.shared.language
        let main = NSMenu()

        let actions = MenuActions.shared
        func item(_ menu: NSMenu, _ title: String, _ action: Selector, _ key: String = "") {
            menu.addItem(withTitle: title, action: action, keyEquivalent: key).target = actions
        }

        let app = NSMenu(title: "Mirador")
        item(app, tr("À propos de Mirador"), #selector(MenuActions.about(_:)))
        // Its title follows the state (`AppUpdater.validateMenuItem`): « Installer la version … ».
        let update = app.addItem(withTitle: tr("Rechercher une mise à jour…"), action: #selector(AppUpdater.runFromMenu(_:)), keyEquivalent: "")
        update.target = AppUpdater.shared
        app.addItem(.separator())
        item(app, tr("Réglages…"), #selector(MenuActions.settings(_:)), ",")
        app.addItem(.separator())
        app.addItem(withTitle: tr("Masquer Mirador"), action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        let others = app.addItem(withTitle: tr("Masquer les autres"), action: #selector(NSApplication.hideOtherApplications(_:)), keyEquivalent: "h")
        others.keyEquivalentModifierMask = [.command, .option]
        app.addItem(withTitle: tr("Tout afficher"), action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: tr("Quitter Mirador"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        // ⌥ held: the sessions Mirador runs stop too, instead of going on (`AppDelegate`).
        let quitStopping = app.addItem(
            withTitle: tr("Quitter et arrêter les sessions"),
            action: #selector(AppDelegate.quitStoppingSessions(_:)), keyEquivalent: "q")
        quitStopping.keyEquivalentModifierMask = [.command, .option]
        quitStopping.isAlternate = true
        main.addItem(submenu: app, title: "Mirador")

        let file = NSMenu(title: tr("Fichier"))
        item(file, tr("Nouvelle conversation"), #selector(MenuActions.newConversation(_:)), "n")
        item(file, tr("Conversations avec Claude"), #selector(MenuActions.chat(_:)), "k")
        main.addItem(submenu: file, title: file.title)

        let edit = NSMenu(title: tr("Édition"))
        edit.addItem(withTitle: undoTitle, action: Selector(("undo:")), keyEquivalent: "z")
        let redo = edit.addItem(withTitle: tr("Rétablir"), action: Selector(("redo:")), keyEquivalent: "z")
        redo.keyEquivalentModifierMask = [.command, .shift]
        edit.addItem(.separator())
        edit.addItem(withTitle: tr("Couper"), action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: tr("Copier"), action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: tr("Coller"), action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: tr("Tout sélectionner"), action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        main.addItem(submenu: edit, title: edit.title)

        let view = NSMenu(title: tr("Présentation"))
        item(view, tr("Vue d’ensemble"), #selector(MenuActions.overview(_:)), "1")
        item(view, tr("Activité"), #selector(MenuActions.activity(_:)), "2")
        item(view, "Linear", #selector(MenuActions.linear(_:)), "3")
        item(view, tr("Suivi"), #selector(MenuActions.wrapUp(_:)), "4")
        item(view, tr("À relire"), #selector(MenuActions.review(_:)), "5")
        view.addItem(.separator())
        let sidebar = view.addItem(withTitle: tr("Afficher ou masquer la barre latérale"), action: #selector(NSSplitViewController.toggleSidebar(_:)), keyEquivalent: "s")
        sidebar.keyEquivalentModifierMask = [.command, .control]
        main.addItem(submenu: view, title: view.title)

        let windows = NSMenu(title: tr("Fenêtre"))
        windows.addItem(withTitle: tr("Réduire", context: "menu Fenêtre"), action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windows.addItem(withTitle: tr("Fermer"), action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        windows.addItem(.separator())
        item(windows, tr("Encoche détachée"), #selector(MenuActions.detachNotch(_:)))
        main.addItem(submenu: windows, title: windows.title)

        // « Aide »: macOS adds its search field at the top.
        let help = NSMenu(title: tr("Aide"))
        item(help, tr("Signaler un problème…"), #selector(MenuActions.reportProblem(_:)))
        item(help, tr("Notes de version"), #selector(MenuActions.releaseNotes(_:)))
        item(help, tr("Mirador sur GitHub"), #selector(MenuActions.repository(_:)))
        main.addItem(submenu: help, title: help.title)

        NSApp.mainMenu = main
        NSApp.windowsMenu = windows
        NSApp.helpMenu = help
    }
}

private extension NSMenu {
    func addItem(submenu: NSMenu, title: String) {
        let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        item.submenu = submenu
        addItem(item)
    }
}
