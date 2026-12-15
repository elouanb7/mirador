import AppKit

/// The menu bar item (Réglages › « Icône dans la barre des menus »): the symbol as a template
/// image (macOS tints it for the menu bar), the number of pending requests next to it, and a
/// menu listing them.
@MainActor
final class MenuBarItem: NSObject {
    private let statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let menu = NSMenu()
    private let onOpenApp: () -> Void
    private let onQuit: () -> Void
    private var onOpenRequest: ((Int64) -> Void)?
    /// « Installer la version … » : shown once a version is downloaded (or found), read each
    /// time the menu opens (`AppUpdater`).
    private let updateItem = NSMenuItem()
    /// « Petite fenêtre flottante », ticked while it is open.
    private let floatingItem = NSMenuItem()

    init(onOpenApp: @escaping () -> Void, onQuit: @escaping () -> Void) {
        self.onOpenApp = onOpenApp
        self.onQuit = onQuit
        super.init()
        menu.autoenablesItems = false
        menu.delegate = self
        updateItem.action = #selector(AppUpdater.runFromMenu(_:))
        updateItem.target = AppUpdater.shared
        updateItem.image = NSImage(systemSymbolName: "arrow.down.circle", accessibilityDescription: nil)
        floatingItem.action = #selector(toggleFloatingWindow)
        floatingItem.target = self
        statusItem.menu = menu
        if let button = statusItem.button {
            button.image = Self.symbolImage
            button.imagePosition = .imageLeading
            // The menu bar font, with digits of equal width so the item does not jiggle.
            button.font = NSFont.monospacedDigitSystemFont(
                ofSize: NSFont.menuBarFont(ofSize: 0).pointSize, weight: .regular)
            button.setAccessibilityLabel("Mirador")
        }
        update(pendingLabel: tr("Aucune demande"), pendingCount: 0, requests: [], onOpenRequest: { _ in })
    }

    /// Shows the state of the requests: the count next to the symbol and one menu item per
    /// request, most urgent first (the order given).
    func update(
        pendingLabel: String,
        pendingCount: Int,
        requests: [(id: Int64, label: String, sentence: String)],
        onOpenRequest: @escaping (Int64) -> Void
    ) {
        self.onOpenRequest = onOpenRequest

        if let button = statusItem.button {
            button.title = pendingCount > 0 ? "\(pendingCount)" : ""
            button.toolTip = pendingLabel
            button.setAccessibilityValue(pendingLabel)
        }

        menu.removeAllItems()
        menu.addItem(.sectionHeader(title: pendingLabel))
        for request in requests {
            let item = NSMenuItem(
                title: request.label, action: #selector(openRequest(_:)), keyEquivalent: "")
            item.subtitle = request.sentence
            item.target = self
            item.tag = Int(request.id)
            item.image = Self.requestImage
            menu.addItem(item)
        }
        menu.addItem(.separator())
        menu.addItem(updateItem)
        menuNeedsUpdate(menu)

        let open = NSMenuItem(
            title: tr("Ouvrir Mirador"), action: #selector(openApp), keyEquivalent: "")
        open.target = self
        menu.addItem(open)
        floatingItem.title = tr("Petite fenêtre flottante")
        menu.addItem(floatingItem)
        let quit = NSMenuItem(
            title: tr("Quitter Mirador"), action: #selector(quit), keyEquivalent: "q")
        quit.target = self
        menu.addItem(quit)
    }

    /// Removes the item from the menu bar (when a notch screen comes back, for instance).
    func removeFromMenuBar() {
        NSStatusBar.system.removeStatusItem(statusItem)
    }

    @objc private func openRequest(_ sender: NSMenuItem) {
        onOpenRequest?(Int64(sender.tag))
    }

    @objc private func openApp() {
        onOpenApp()
    }

    @objc private func toggleFloatingWindow() {
        NotchWindowSetting.shared.isOpen.toggle()
    }

    @objc private func quit() {
        onQuit()
    }

    // MARK: Drawing

    /// The charter's « En attente » symbol, in front of each request.
    private static let requestImage: NSImage? = {
        let configuration = NSImage.SymbolConfiguration(hierarchicalColor: .secondaryLabelColor)
        return NSImage(systemSymbolName: "hand.raised.fill", accessibilityDescription: nil)?
            .withSymbolConfiguration(configuration)
    }()

    /// « L'objectif » at 18 points, one ink, glint cut out: the geometry of
    /// docs/charte/logos/mirador-objectif-menubar-template.svg (an 18-unit grid: ring of
    /// radius 7 and 1.6 thick, lens of radius 3.4, glint of radius 1 at 7.7, 7.7).
    static let symbolImage: NSImage = {
        let image = NSImage(size: NSSize(width: 18, height: 18), flipped: true) { _ in
            NSColor.black.setStroke()
            NSColor.black.setFill()
            let ring = NSBezierPath(ovalIn: NSRect(x: 2, y: 2, width: 14, height: 14))
            ring.lineWidth = 1.6
            ring.stroke()
            let lens = NSBezierPath(ovalIn: NSRect(x: 5.6, y: 5.6, width: 6.8, height: 6.8))
            lens.append(NSBezierPath(ovalIn: NSRect(x: 6.7, y: 6.7, width: 2, height: 2)))
            lens.windingRule = .evenOdd
            lens.fill()
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = "Mirador"
        return image
    }()
}

extension MenuBarItem: NSMenuDelegate {
    func menuNeedsUpdate(_ menu: NSMenu) {
        let updater = AppUpdater.shared
        updateItem.isHidden = updater.ready == nil && updater.available == nil
        updateItem.title = updater.actionTitle
        floatingItem.state = NotchWindowSetting.shared.isOpen ? .on : .off
    }
}
