import AppKit
import MiradorCore

/// What the main menu's own items do (the window's pages, the chat, « À propos », the Help
/// menu). The menu is built once, without the window: the window gives its actions here as it
/// is made.
@MainActor
final class MenuActions: NSObject {
    static let shared = MenuActions()

    /// Set by the window: a page in front.
    var go: ((WindowDestination) -> Void)?
    /// Set by the window: the chat on a new conversation.
    var newConversation: (() -> Void)?
    /// Set by the window: the chat opened, or closed when open (⌘K).
    var toggleChat: (() -> Void)?

    @objc func about(_ sender: Any?) {
        var options: [NSApplication.AboutPanelOptionKey: Any] = [:]
        // « Version 0.2.2 (abc1234 · 2026-12-14) »: the build a bug report names.
        if let build = AppBuild.label { options[.version] = build }
        NSApp.orderFrontStandardAboutPanel(options: options)
    }

    @objc func settings(_ sender: Any?) { go?(.settings) }
    @objc func overview(_ sender: Any?) { go?(.overview) }
    @objc func activity(_ sender: Any?) { go?(.activity) }
    @objc func review(_ sender: Any?) { go?(.review) }
    @objc func linear(_ sender: Any?) { go?(.linear) }
    @objc func wrapUp(_ sender: Any?) { go?(.wrapUp) }
    @objc func newConversation(_ sender: Any?) { newConversation?() }
    @objc func chat(_ sender: Any?) { toggleChat?() }
    @objc func detachNotch(_ sender: Any?) { NotchWindowSetting.shared.isOpen.toggle() }

    /// The repository's new-issue page, filled with the version, the build and the system.
    @objc func reportProblem(_ sender: Any?) {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "?"
        let os = ProcessInfo.processInfo.operatingSystemVersion
        let system = "macOS \(os.majorVersion).\(os.minorVersion).\(os.patchVersion)"
        open(bugReportUrl(version: version, build: AppBuild.label ?? "—", system: system))
    }

    @objc func releaseNotes(_ sender: Any?) { open(releasesUrl()) }
    @objc func repository(_ sender: Any?) { open(repositoryUrl()) }

    private func open(_ address: String) {
        guard let url = URL(string: address) else { return }
        NSWorkspace.shared.open(url)
    }
}

/// The app's build, for bug reports: the commit, « + » when it was built with changes not yet
/// committed, and the day (`bundle.sh` writes it into Info.plist). Nil from `swift build`.
enum AppBuild {
    static var label: String? {
        Bundle.main.object(forInfoDictionaryKey: "MiradorBuild") as? String
    }
}

extension MenuActions: NSMenuItemValidation {
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        if item.action == #selector(detachNotch(_:)) { item.state = NotchWindowSetting.shared.isOpen ? .on : .off }
        return true
    }
}
