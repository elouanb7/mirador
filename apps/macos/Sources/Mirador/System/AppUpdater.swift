import AppKit
import MiradorCore
import Observation
import os
import Sparkle

/// Mirador's updates, with Sparkle. It reads the appcast of the latest GitHub release (Info.plist
/// `SUFeedURL`) and checks each archive with Mirador's EdDSA key (`SUPublicEDKey`). With
/// Réglages › « Mises à jour automatiques » (in the core), it looks at launch then every hour
/// (the core's `updateCheckIntervalSeconds`; Sparkle's timer counts the Mac's sleep), downloads
/// a new version in the background and offers « Installer et relancer » (the sidebar, the menus,
/// Réglages); without a click, the version installs when Mirador quits.
///
/// Mirador is Sparkle's user driver: no Sparkle window ever opens. A check, a download and an
/// install show in Réglages › Mises à jour (`phase`), and nothing waits for a confirmation but
/// « Installer et relancer ».
@MainActor
@Observable
final class AppUpdater: NSObject {
    static let shared = AppUpdater()

    /// Where an update stands, as Réglages, the sidebar and the menus show it.
    enum Phase: Equatable {
        /// Nothing to show yet.
        case idle
        case checking
        /// The last check found nothing newer.
        case upToDate
        /// A newer version exists, but not for this macOS.
        case needsNewerSystem(String)
        /// The last check or download failed (`failure` says why).
        case failed
        /// Found, not downloaded: « Installer et relancer » downloads it, installs it, relaunches.
        case available(String)
        /// Downloading; `progress` from 0 to 1 once the size is known.
        case downloading(String, progress: Double?)
        /// Downloaded: it installs when Mirador quits, or now on a click.
        case ready(String)
        case installing(String)
    }

    /// The version shown in Réglages, from the core (the same number Info.plist carries).
    let version = appVersion()
    private(set) var phase: Phase = .idle
    /// Why the last check failed, in Sparkle's words (the Mac's language): the row's tooltip.
    private(set) var failure: String?
    /// False while Sparkle cannot start a check (one is running, or an update waits).
    private(set) var canCheck = true

    /// A version downloaded, waiting for « Installer et relancer » or the quit.
    var ready: String? {
        if case .ready(let version) = phase { return version }
        return nil
    }

    /// A version found and not downloaded yet.
    var available: String? {
        if case .available(let version) = phase { return version }
        return nil
    }

    /// A check, a download or an install is under way: the buttons wait.
    var isBusy: Bool {
        switch phase {
        case .checking, .downloading, .installing: true
        default: false
        }
    }

    /// The version on its way (found, downloading, ready or installing): the sidebar's notice.
    var incoming: String? {
        switch phase {
        case .available(let version), .downloading(let version, _), .ready(let version), .installing(let version):
            version
        default:
            nil
        }
    }

    /// The version « Plus tard » hid from the sidebar, until a newer one comes or Mirador
    /// relaunches (it installs on the way). The dot on « Réglages » stays.
    private(set) var postponed: String?

    /// The sidebar's notice: a version on its way, not put off.
    var showsNotice: Bool {
        guard let incoming else { return false }
        return incoming != postponed
    }

    /// « Plus tard » on the sidebar's notice.
    func postpone() {
        postponed = incoming
    }

    /// Mirador Dev: when the build offered was made (« 17:52 »).
    var offeredBuildTime: String? {
        offeredBuild?.formatted(date: .omitted, time: .shortened)
    }

    /// Opens Réglages › Général on « Mises à jour » (set by `AppDelegate`): the menus' item shows
    /// the check where it runs.
    @ObservationIgnored var openUpdates: (() -> Void)?

    @ObservationIgnored private var updater: SPUUpdater?
    @ObservationIgnored private var observation: NSKeyValueObservation?
    /// The setting last handed to Sparkle: written again only when it changes.
    @ObservationIgnored private var applied: Bool?
    /// Asked before an install that relaunches Mirador: false keeps it running (the user kept
    /// the sessions Mirador runs). Set by the app; nil: nothing to ask.
    @ObservationIgnored var confirmsRelaunch: (() -> Bool)?
    /// Installs what is ready and relaunches: Sparkle's reply, or the background download's block.
    @ObservationIgnored private var installNow: (() -> Void)?
    /// Downloads, installs and relaunches what was found (Sparkle's reply to « update found »).
    @ObservationIgnored private var installFound: (() -> Void)?
    /// The click on a found version asked for an install: no second click once downloaded.
    @ObservationIgnored private var installWhenReady = false
    /// The download's expected size and what came so far.
    @ObservationIgnored private var expectedBytes: UInt64 = 0
    @ObservationIgnored private var receivedBytes: UInt64 = 0

    private static let log = Logger(subsystem: "app.mirador.Mirador", category: "updates")

    /// Mirador Dev: the date of the build offered, newer than the one running.
    @ObservationIgnored private var offeredBuild: Date?
    @ObservationIgnored private var buildTimer: Timer?

    /// Mirador Dev has no feed: a build that replaced this one on disk is its « new version »,
    /// offered where an update is.
    private func watchBuild() {
        guard buildTimer == nil else { return }
        buildTimer = Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.lookForBuild() }
        }
    }

    private func lookForBuild() {
        // No binary for a moment: `dev.sh` is replacing the app.
        guard let launched = DevBuild.launchedBuild, let build = DevBuild.buildDate(), build > launched,
              build != offeredBuild else { return }
        offeredBuild = build
        phase = .ready(DevBuild.name(of: build))
        installNow = { DevBuild.relaunch() }
    }

    /// Starts Sparkle once, then follows the setting. Only a bundle built by `bundle.sh` carries
    /// the feed: `swift run` and the previews leave Sparkle off.
    func apply(automatic: Bool) {
        if DevBuild.isRunning {
            watchBuild()
            return
        }
        if updater == nil {
            guard Bundle.main.object(forInfoDictionaryKey: "SUFeedURL") != nil else { return }
            let updater = SPUUpdater(hostBundle: .main, applicationBundle: .main, userDriver: self, delegate: self)
            do {
                try updater.start()
            } catch {
                Self.log.error("Sparkle did not start: \(error.localizedDescription, privacy: .public)")
                return
            }
            observation = updater.observe(\.canCheckForUpdates, options: [.initial, .new]) { [weak self] updater, _ in
                MainActor.assumeIsolated { self?.canCheck = updater.canCheckForUpdates }
            }
            // Written each launch: Sparkle keeps it in the defaults, an older version's day included.
            updater.updateCheckInterval = TimeInterval(updateCheckIntervalSeconds())
            self.updater = updater
        }
        guard let updater, applied != automatic else { return }
        let launching = applied == nil
        applied = automatic
        updater.automaticallyChecksForUpdates = automatic
        updater.automaticallyDownloadsUpdates = automatic
        // At launch, a check now rather than up to an hour later; then Sparkle's hourly one.
        if launching, automatic {
            updater.checkForUpdatesInBackground()
        }
    }

    /// What the menus' item says: install what is ready or found, or look.
    var actionTitle: String {
        if DevBuild.isRunning, ready != nil { return tr("Relancer sur la nouvelle version de dev") }
        if let version = ready ?? available { return tr("Installer la version \(version) et relancer") }
        return tr("Rechercher une mise à jour…")
    }

    /// The button of Réglages and of the sidebar: installs and relaunches what is ready, downloads
    /// then installs what was found, otherwise looks.
    func run() {
        if installNow != nil || installFound != nil, confirmsRelaunch?() == false { return }
        if let installNow {
            self.installNow = nil
            if let version = ready { phase = .installing(version) }
            installNow()
            return
        }
        if let installFound {
            self.installFound = nil
            installWhenReady = true
            installFound()
            return
        }
        check()
    }

    /// Looks for a new version now; the answer shows in Réglages, without a window. Without
    /// Sparkle (`swift run`), the releases page.
    func check() {
        if DevBuild.isRunning {
            lookForBuild()
            if ready == nil { phase = .upToDate }
            return
        }
        guard let updater else {
            NSWorkspace.shared.open(Self.releasesPage)
            return
        }
        guard updater.canCheckForUpdates, !isBusy else { return }
        updater.checkForUpdates()
    }

    /// The app menu's and the menu bar item's update item: installs what is ready or found;
    /// otherwise opens Réglages › Mises à jour and looks there.
    @objc func runFromMenu(_ sender: Any?) {
        if ready != nil || available != nil {
            run()
            return
        }
        openUpdates?()
        check()
    }

    /// The previews (Debug/WindowPreviews.swift): a state, without Sparkle.
    func showForPreview(_ phase: Phase, failure: String? = nil, install: (() -> Void)? = nil) {
        self.phase = phase
        postponed = nil
        self.failure = failure
        installNow = install
    }

    /// « À jour », or the newer version this macOS cannot run; a version on its way stays shown.
    private func noUpdate(_ error: Error) {
        guard incoming == nil else { return }
        let info = (error as NSError).userInfo
        if (info[SPUNoUpdateFoundReasonKey] as? NSNumber)?.int32Value == SPUNoUpdateFoundReason.systemIsTooOld.rawValue,
           let latest = info[SPULatestAppcastItemFoundKey] as? SUAppcastItem {
            phase = .needsNewerSystem(latest.displayVersionString)
        } else {
            phase = .upToDate
        }
        failure = nil
    }

    /// Nothing in flight anymore; a result (« à jour », a failure) stays shown.
    private func endSession() {
        installNow = nil
        installFound = nil
        installWhenReady = false
        switch phase {
        case .checking, .available, .downloading, .installing, .ready:
            phase = .idle
        default:
            break
        }
    }

    private static let releasesPage = URL(string: "https://github.com/elouanb7/mirador/releases/latest")!
}

extension AppUpdater: NSMenuItemValidation {
    /// The app menu's item says what a click does (`actionTitle`), and waits while a check runs.
    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        guard menuItem.action == #selector(runFromMenu(_:)) else { return true }
        menuItem.title = actionTitle
        return ready != nil || available != nil || (canCheck && !isBusy)
    }
}

extension AppUpdater: SPUUpdaterDelegate {
    /// Downloaded in the background: offered until Mirador quits, when Sparkle installs it.
    func updater(_ updater: SPUUpdater, willInstallUpdateOnQuit item: SUAppcastItem, immediateInstallationBlock immediateInstallHandler: @escaping () -> Void) -> Bool {
        phase = .ready(item.displayVersionString)
        failure = nil
        installFound = nil
        installNow = immediateInstallHandler
        return true
    }

    /// Any check that found nothing, the background ones too.
    func updaterDidNotFindUpdate(_ updater: SPUUpdater, error: Error) {
        noUpdate(error)
    }
}

// Sparkle calls its user driver on the main thread.
extension AppUpdater: SPUUserDriver {
    /// Not asked in practice (Info.plist sets `SUEnableAutomaticChecks`): the setting answers.
    func show(_ request: SPUUpdatePermissionRequest, reply: @escaping (SUUpdatePermissionResponse) -> Void) {
        reply(SUUpdatePermissionResponse(automaticUpdateChecks: applied ?? true, sendSystemProfile: false))
    }

    func showUserInitiatedUpdateCheck(cancellation: @escaping () -> Void) {
        phase = .checking
        failure = nil
    }

    /// A check asked for downloads what it finds right away, then waits for « Installer et
    /// relancer ». One found in the background that Sparkle could not download on its own waits
    /// for the click before downloading.
    func showUpdateFound(with appcastItem: SUAppcastItem, state: SPUUserUpdateState, reply: @escaping (SPUUserUpdateChoice) -> Void) {
        let version = appcastItem.displayVersionString
        failure = nil
        if appcastItem.isInformationOnlyUpdate {
            reply(.dismiss)
            return
        }
        if state.stage == .installing {
            // Prepared before (downloaded, not installed): one click installs and relaunches.
            phase = .ready(version)
            installNow = { reply(.install) }
            return
        }
        if state.userInitiated || state.stage == .downloaded {
            phase = .downloading(version, progress: nil)
            reply(.install)
            return
        }
        phase = .available(version)
        installFound = { [weak self] in
            self?.phase = .downloading(version, progress: nil)
            reply(.install)
        }
    }

    func showUpdateReleaseNotes(with downloadData: SPUDownloadData) {}

    func showUpdateReleaseNotesFailedToDownloadWithError(_ error: Error) {}

    func showUpdateNotFoundWithError(_ error: Error, acknowledgement: @escaping () -> Void) {
        noUpdate(error)
        acknowledgement()
    }

    func showUpdaterError(_ error: Error, acknowledgement: @escaping () -> Void) {
        Self.log.error("Update failed: \(error.localizedDescription, privacy: .public)")
        installNow = nil
        installFound = nil
        installWhenReady = false
        HostedQuitQuestion.isAgreed = false
        phase = .failed
        failure = error.localizedDescription
        acknowledgement()
    }

    func showDownloadInitiated(cancellation: @escaping () -> Void) {
        expectedBytes = 0
        receivedBytes = 0
    }

    func showDownloadDidReceiveExpectedContentLength(_ expectedContentLength: UInt64) {
        expectedBytes = expectedContentLength
        receivedBytes = 0
    }

    /// The progress moves by whole percents: the row does not redraw for each packet.
    func showDownloadDidReceiveData(ofLength length: UInt64) {
        receivedBytes += length
        guard case .downloading(let version, let progress) = phase, expectedBytes > 0 else { return }
        let next = (min(1, Double(receivedBytes) / Double(expectedBytes)) * 100).rounded(.down) / 100
        if next != progress { phase = .downloading(version, progress: next) }
    }

    func showDownloadDidStartExtractingUpdate() {}

    func showExtractionReceivedProgress(_ progress: Double) {}

    /// Downloaded after a check asked for it: offered until Mirador quits (Sparkle then installs
    /// it), or installed right away when the click that started it asked for an install.
    func showReady(toInstallAndRelaunch reply: @escaping (SPUUserUpdateChoice) -> Void) {
        let version = incoming ?? ""
        if installWhenReady {
            installWhenReady = false
            phase = .installing(version)
            reply(.install)
            return
        }
        phase = .ready(version)
        installNow = { reply(.install) }
    }

    func showInstallingUpdate(withApplicationTerminated applicationTerminated: Bool, retryTerminatingApplication: @escaping () -> Void) {
        if let version = incoming { phase = .installing(version) }
    }

    func showUpdateInstalledAndRelaunched(_ relaunched: Bool, acknowledgement: @escaping () -> Void) {
        acknowledgement()
    }

    /// A check asked for while an update is under way: Réglages already shows it.
    func showUpdateInFocus() {}

    func dismissUpdateInstallation() {
        endSession()
    }
}
