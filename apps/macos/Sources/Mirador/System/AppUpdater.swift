import AppKit
import MiradorCore
import Observation
import Sparkle

/// Mirador's updates, with Sparkle. It reads the appcast of the latest GitHub release (Info.plist
/// `SUFeedURL`) and checks each archive with Mirador's EdDSA key (`SUPublicEDKey`). With
/// Réglages › « Mises à jour automatiques » (in the core), it looks at launch then once a day,
/// downloads a new version in the background and offers « Installer et relancer » (the sidebar,
/// the menus, Réglages); without a click, the version installs when Mirador quits, as Sparkle
/// does in other Mac apps. « Rechercher une mise à jour… » shows Sparkle's own window, in the
/// Mac's language.
@MainActor
@Observable
final class AppUpdater: NSObject {
    static let shared = AppUpdater()

    /// The version shown in Réglages, from the core (the same number Info.plist carries).
    let version = appVersion()
    /// A version downloaded in the background: it installs when Mirador quits, or now on a click.
    private(set) var ready: String?
    /// A version found by a check while Mirador was in the background, not downloaded: Sparkle
    /// waits for a click instead of showing its window over other apps.
    private(set) var available: String?
    /// False while a check runs.
    private(set) var canCheck = true

    @ObservationIgnored private var controller: SPUStandardUpdaterController?
    @ObservationIgnored private var observation: NSKeyValueObservation?
    /// Sparkle's « install now and relaunch », once `ready`.
    @ObservationIgnored private var installNow: (() -> Void)?
    /// The setting last handed to Sparkle: written again only when it changes.
    @ObservationIgnored private var applied: Bool?

    /// Starts Sparkle once, then follows the setting. Only a bundle built by `bundle.sh` carries
    /// the feed: `swift run` and the previews leave Sparkle off.
    func apply(automatic: Bool) {
        if controller == nil {
            guard Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") != nil else { return }
            let controller = SPUStandardUpdaterController(
                startingUpdater: false, updaterDelegate: self, userDriverDelegate: self)
            observation = controller.updater.observe(\.canCheckForUpdates, options: [.initial, .new]) { [weak self] updater, _ in
                MainActor.assumeIsolated { self?.canCheck = updater.canCheckForUpdates }
            }
            self.controller = controller
            controller.startUpdater()
        }
        guard let updater = controller?.updater, applied != automatic else { return }
        let launching = applied == nil
        applied = automatic
        updater.automaticallyChecksForUpdates = automatic
        updater.automaticallyDownloadsUpdates = automatic
        // At launch, a check now rather than up to a day later; then Sparkle's daily one.
        if launching, automatic {
            updater.checkForUpdatesInBackground()
        }
    }

    /// What the button or the menu item says: install what is ready, see what was found, or look.
    var actionTitle: String {
        if let ready { return tr("Installer la version \(ready) et relancer") }
        if let available { return tr("Installer la version \(available)…") }
        return tr("Rechercher une mise à jour…")
    }

    /// Installs and relaunches what is ready; otherwise Sparkle's window, with the version found
    /// or « à jour ». Without Sparkle (a build from source run by `swift run`), the releases page.
    func run() {
        if let installNow {
            installNow()
            return
        }
        guard let controller else {
            NSWorkspace.shared.open(Self.releasesPage)
            return
        }
        NSApp.activate()
        controller.checkForUpdates(nil)
    }

    /// The app menu's and the menu bar item's update item.
    @objc func runFromMenu(_ sender: Any?) {
        run()
    }

    /// The previews (Debug/WindowPreviews.swift): a version downloaded, without Sparkle.
    func showForPreview(ready: String?) {
        self.ready = ready
    }

    private static let releasesPage = URL(string: "https://github.com/elouanb7/mirador/releases/latest")!
}

extension AppUpdater: NSMenuItemValidation {
    /// The app menu's item says what a click does (`actionTitle`).
    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        guard menuItem.action == #selector(runFromMenu(_:)) else { return true }
        menuItem.title = actionTitle
        return installNow != nil || canCheck
    }
}

extension AppUpdater: SPUUpdaterDelegate {
    /// Downloaded in the background: offered until Mirador quits, when Sparkle installs it.
    func updater(_ updater: SPUUpdater, willInstallUpdateOnQuit item: SUAppcastItem, immediateInstallationBlock immediateInstallHandler: @escaping () -> Void) -> Bool {
        ready = item.displayVersionString
        available = nil
        installNow = immediateInstallHandler
        return true
    }
}

// Sparkle calls its user driver's delegate on the main thread.
extension AppUpdater: @preconcurrency SPUStandardUserDriverDelegate {
    /// Mirador mostly lives in the background (no Dock icon, the notch): an update found that
    /// Sparkle did not download waits to be asked for, unless Mirador is in front.
    var supportsGentleScheduledUpdateReminders: Bool { true }

    func standardUserDriverShouldHandleShowingScheduledUpdate(_ update: SUAppcastItem, andInImmediateFocus immediateFocus: Bool) -> Bool {
        immediateFocus
    }

    func standardUserDriverWillHandleShowingUpdate(_ handleShowingUpdate: Bool, forUpdate update: SUAppcastItem, state: SPUUserUpdateState) {
        available = handleShowingUpdate ? nil : update.displayVersionString
    }

    func standardUserDriverDidReceiveUserAttention(forUpdate update: SUAppcastItem) {
        available = nil
    }

    func standardUserDriverWillFinishUpdateSession() {
        available = nil
    }
}
