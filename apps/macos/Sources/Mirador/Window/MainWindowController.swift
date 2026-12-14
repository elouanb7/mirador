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

    /// Smallest size of the window, in points.
    static let minimumSize = NSSize(width: 960, height: 640)
    /// Size of the window the first time it opens.
    static let initialSize = NSSize(width: 1180, height: 780)

    init(model: AppModel) {
        self.model = model
        super.init()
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

    /// The global shortcut: the window in front, with the ⌘K chat open and its composer focused.
    func showChat() {
        show()
        state.chat.open()
    }

    /// The window in front on Réglages › Général, « Mises à jour » lit up.
    func showUpdates() {
        SettingsNavigation.prepare(.general, highlight: .updateCheck)
        state.destination = .settings
        show()
    }

    /// The window in front with the chat open on a session's conversation (one Mirador runs).
    func showConversation(_ sessionId: String) {
        show()
        state.chat.open(.session(sessionId))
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
        // V2: live thumbnails follow this window's visibility; follow-up messages use the model.
        ThumbnailService.shared.attach(window: window, model: model) { [state] in state.destination }
        FollowUpSender.shared.model = model
        return window
    }

    /// The window and its SwiftUI content, without showing it (the previews use it too).
    static func makeWindow<Content: View>(rootView: Content) -> NSWindow {
        let hosting = NSHostingController(rootView: rootView)
        // The window decides its size; SwiftUI fills the toolbar and the title.
        hosting.sizingOptions = []
        hosting.sceneBridgingOptions = [.toolbars, .title]

        let window = NSWindow(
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
        // Back to the notch alone, unless the Dock icon is asked for.
        if !(model.settings?.showInDock ?? true) {
            NSApp.setActivationPolicy(.accessory)
        }
    }

    /// Dock icon, ⌘-Tab and the app's menus.
    static func becomeRegularApp() {
        if NSApp.activationPolicy() != .regular {
            NSApp.setActivationPolicy(.regular)
        }
        installMainMenuIfNeeded()
    }

    /// Whether the window is on screen (the Dock icon stays while it is).
    var isVisible: Bool { window?.isVisible ?? false }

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

        let app = NSMenu(title: "Mirador")
        app.addItem(withTitle: tr("À propos de Mirador"), action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        // Its title follows the state (`AppUpdater.validateMenuItem`): « Installer la version … ».
        let update = app.addItem(withTitle: tr("Rechercher une mise à jour…"), action: #selector(AppUpdater.runFromMenu(_:)), keyEquivalent: "")
        update.target = AppUpdater.shared
        app.addItem(.separator())
        app.addItem(withTitle: tr("Masquer Mirador"), action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        let others = app.addItem(withTitle: tr("Masquer les autres"), action: #selector(NSApplication.hideOtherApplications(_:)), keyEquivalent: "h")
        others.keyEquivalentModifierMask = [.command, .option]
        app.addItem(withTitle: tr("Tout afficher"), action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: tr("Quitter Mirador"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        main.addItem(submenu: app, title: "Mirador")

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
        let sidebar = view.addItem(withTitle: tr("Afficher ou masquer la barre latérale"), action: #selector(NSSplitViewController.toggleSidebar(_:)), keyEquivalent: "s")
        sidebar.keyEquivalentModifierMask = [.command, .control]
        main.addItem(submenu: view, title: view.title)

        let windows = NSMenu(title: tr("Fenêtre"))
        windows.addItem(withTitle: tr("Réduire", context: "menu Fenêtre"), action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windows.addItem(withTitle: tr("Fermer"), action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        main.addItem(submenu: windows, title: windows.title)

        NSApp.mainMenu = main
        NSApp.windowsMenu = windows
    }
}

private extension NSMenu {
    func addItem(submenu: NSMenu, title: String) {
        let item = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        item.submenu = submenu
        addItem(item)
    }
}
