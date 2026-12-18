import AppKit
import MiradorCore

/// Starts the core, the notch, the main window on demand, the global shortcut, the Dock icon and
/// the menu bar item, and applies the settings (they live in the core).
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private let model = AppModel()
    private var notch: NotchController?
    /// « Encoche détachée »: the notch's content in a window of its own, while it is on.
    private var notchWindow: NotchWindowController?
    private var window: MainWindowController?
    private var menuBar: MenuBarItem?
    private var shortcut: GlobalShortcut?
    private var registeredShortcut: String?
    /// « Couleur d'accent du Mac »: the Mac's accent, handed to the core as it changes.
    private var systemAccent: SystemAccent?

    func applicationDidFinishLaunching(_ notification: Notification) {
        if let problem = model.start() {
            let alert = NSAlert()
            alert.messageText = tr("Mirador ne peut pas démarrer")
            alert.informativeText = problem
            alert.addButton(withTitle: tr("Quitter"))
            NSApp.activate()
            alert.runModal()
            NSApp.terminate(nil)
            return
        }
        systemAccent = SystemAccent { [weak self] hex in
            self?.model.core?.setSystemAccentColor(hex: hex)
        }
        // A discreet sound when a request arrives (charter: « un son discret à l'arrivée »), the
        // one chosen in Réglages › Encoche.
        model.onNewRequest = { [weak self] in
            guard let settings = self?.model.settings else {
                NSSound(named: "Tink")?.play()
                return
            }
            if settings.notchSound {
                NSSound(named: settings.notchSoundName)?.play()
            }
        }
        notch = NotchController(model: model)
        notch?.onOpenWindow = { [weak self] in self?.showWindow() }
        NotchWindowSetting.shared.onChange = { [weak self] isOpen in self?.showNotchWindow(isOpen, byUser: true) }
        NotchWindowSetting.shared.onPull = { [weak self] pointer in self?.notchWindow?.follow(pointer) }
        NotchWindowSetting.shared.onDrop = { [weak self] in self?.notchWindow?.drop() }
        model.onOpenConversation = { [weak self] sessionId in self?.showConversation(sessionId) }
        AppUpdater.shared.openUpdates = { [weak self] in self?.showUpdates() }
        AppUpdater.shared.confirmsRelaunch = { [weak self] in self?.confirmsHostedStop(relaunch: true) ?? true }
        model.onSnapshot = { [weak self] snapshot in
            self?.applySettings()
            self?.updateMenuBar(snapshot)
        }
        model.refresh()
        if NotchWindowSetting.shared.isOpen { showNotchWindow(true, byUser: false) }
        if ChatWindows.hasWindowsToRestore {
            window = window ?? MainWindowController(model: model)
            window?.restoreChatWindows()
        }
        if shortcut == nil {
            // ⌃⌥Espace when the settings could not be read (cahier des charges: raccourci global).
            shortcut = GlobalShortcut { [weak self] in self?.showChat() }
        }
    }

    private func showNotchWindow(_ isOpen: Bool, byUser: Bool) {
        guard isOpen else {
            notchWindow?.hide()
            return
        }
        if notchWindow == nil {
            notchWindow = NotchWindowController(model: model)
            notchWindow?.onOpenWindow = { [weak self] in self?.showWindow() }
            applySettings()
        }
        notchWindow?.show(byUser: byUser)
    }

    /// Réglages › « Icône dans le Dock » and « Icône dans la barre des menus ». A Mac without a
    /// notch keeps the menu bar item when both are off: Mirador would have no visible door. Nor
    /// would it around an island, where nothing shows at rest and macOS may keep the click.
    private func applyPresence(_ settings: SettingsView) {
        if settings.showInDock {
            MainWindowController.becomeRegularApp()
        } else if !(window?.isVisible ?? false), NSApp.activationPolicy() != .accessory {
            NSApp.setActivationPolicy(.accessory)
        }

        let geometry = NotchController.geometry(of: NotchController.notchScreen())
        let hasNotch = geometry.hasHardwareNotch && !geometry.isIsland
        let wantsMenuBar = settings.showInMenuBar || (!hasNotch && !settings.showInDock)
        if wantsMenuBar, menuBar == nil {
            menuBar = MenuBarItem(
                onOpenApp: { [weak self] in self?.showWindow() },
                onQuit: { NSApp.terminate(nil) })
            updateMenuBar(model.snapshot)
        } else if !wantsMenuBar, let item = menuBar {
            item.removeFromMenuBar()
            menuBar = nil
        }
    }

    private func updateMenuBar(_ snapshot: CoreSnapshot) {
        menuBar?.update(
            pendingLabel: snapshot.pendingLabel,
            pendingCount: snapshot.pending.count,
            requests: snapshot.pending.map { (id: $0.id, label: $0.label, sentence: $0.sentence) },
            onOpenRequest: { [weak self] _ in self?.showWindow() })
    }

    /// The sessions Mirador runs (Sessions sans éditeur) go on when it quits or relaunches for
    /// an update: a keeper holds each one's terminal, and the next start takes them up again.
    /// Only those no keeper holds stop (the hang-up a closed terminal sends, then the hard way
    /// after a few seconds). « Quitter et arrêter les sessions » stops them all. Mirador quits
    /// once those are gone (at once when there are none).
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard model.core != nil, model.snapshot.sessions.contains(where: \.hosted) else { return .terminateNow }
        // A logout or a shutdown is not held up by a question.
        let isSystemQuit = NSAppleEventManager.shared().currentAppleEvent?
            .attributeDescriptor(forKeyword: AEKeyword(kAEQuitReason)) != nil
        if !isSystemQuit, !confirmsHostedStop(relaunch: false) { return .terminateCancel }
        let stopsAll = isStoppingSessions
        Task {
            await model.endHostedSessions(stoppingAll: stopsAll)
            NSApp.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }

    /// Sessions that work or wait for the user and would stop: asked once, before the quit or
    /// the relaunch of an update. With keepers, only « Quitter et arrêter les sessions » stops
    /// any. True: go on.
    private func confirmsHostedStop(relaunch: Bool) -> Bool {
        guard !HostedQuitQuestion.isAgreed, let core = model.core else { return true }
        let count = Int(isStoppingSessions ? core.hostedSessionsAtWork() : core.hostedSessionsLostOnQuit())
        guard count > 0 else { return true }
        return HostedQuitQuestion.ask(count: count, relaunch: relaunch)
    }

    /// « Quitter et arrêter les sessions » (⌥⌘Q, the alternate of « Quitter Mirador »).
    private var isStoppingSessions = false

    @objc func quitStoppingSessions(_ sender: Any?) {
        isStoppingSessions = true
        NSApp.terminate(sender)
        // Still here: the question's « Annuler ». The next quit keeps them again.
        isStoppingSessions = false
    }

    /// A last pass when the quit did not go through `applicationShouldTerminate` (a session
    /// started in the meantime): the kept sessions go on, the others stop. Quick when none runs.
    func applicationWillTerminate(_ notification: Notification) {
        // A copy being prepared says so: « Préparer à nouveau » at the next start.
        model.core?.stopCopyPreparations()
        model.core?.quitKeepingHosted()
        if DevBuild.isRunning { DevBuild.willTerminate() }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        showWindow()
        return true
    }

    private func showWindow() {
        if window == nil {
            window = MainWindowController(model: model)
        }
        window?.show()
    }

    /// The menus' « Rechercher une mise à jour… »: Réglages › Mises à jour, where the check shows.
    private func showUpdates() {
        if window == nil {
            window = MainWindowController(model: model)
        }
        window?.showUpdates()
    }

    /// A session Mirador runs: its conversation in the chat.
    private func showConversation(_ sessionId: String) {
        if window == nil {
            window = MainWindowController(model: model)
        }
        window?.showConversation(sessionId)
    }

    /// The global shortcut: the window with the ⌘K chat open.
    private func showChat() {
        if window == nil {
            window = MainWindowController(model: model)
        }
        window?.showChat()
    }

    /// Réglages: appearance, notch behavior, global shortcut. Called on every change of state.
    private func applySettings() {
        guard let settings = model.settings else { return }
        ThemeState.shared.apply(
            settings: settings,
            light: model.signalPalette(dark: false),
            dark: model.signalPalette(dark: true),
            accentLight: model.accentPalette(dark: false),
            accentDark: model.accentPalette(dark: true))
        switch settings.appearance {
        case .auto: NSApp.appearance = nil
        case .light: NSApp.appearance = NSAppearance(named: .aqua)
        case .dark: NSApp.appearance = NSAppearance(named: .darkAqua)
        }
        applyPresence(settings)
        AppUpdater.shared.apply(automatic: settings.checkForUpdates)
        MainWindowController.updateMainMenuLanguage()
        notch?.openOnHover = settings.notchOpenOnHover
        notch?.hoverDelay = .milliseconds(Int(settings.notchHoverDelayMs))
        notch?.closeDelay = settings.notchCloseAfterAnswer ? .milliseconds(Int(settings.notchCloseDelayMs)) : nil
        notchWindow?.closeDelay = notch?.closeDelay

        if settings.globalShortcut != registeredShortcut,
           let keys = GlobalShortcut.parse(settings.globalShortcut) {
            shortcut?.unregister()
            shortcut = GlobalShortcut(keyCode: keys.keyCode, modifiers: keys.modifiers) { [weak self] in
                self?.showChat()
            }
            registeredShortcut = settings.globalShortcut
            if shortcut?.isRegistered == false {
                model.report(
                    tr("Le raccourci \(settings.globalShortcut) est déjà utilisé par une autre app. Un autre peut être choisi dans Réglages."))
            }
        }
    }
}
