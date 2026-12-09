import AppKit
import MiradorCore
import Observation
import SwiftUI
import WebKit

/// How the Linear page shows the issues: the board, the list, or Linear itself.
enum LinearLayout: Hashable, CaseIterable {
    case board
    case list
    case web

    var title: String {
        switch self {
        case .board: tr("Tableau")
        case .list: tr("Liste")
        case .web: "Linear"
        }
    }
}

/// The Linear page's state, owned by `AppModel` so it outlives the window: the last board and
/// key status from the core, the chosen layout, the workspaces picked for issues that matched
/// none, and the embedded Linear (its web session stays signed in).
@MainActor
@Observable
final class LinearState {
    /// nil until the core has started.
    var board: LinearBoardView?
    var keyStatus: LinearKeyStatus?
    var layout: LinearLayout = .board
    /// Issue id → workspace chosen by the user, for the issues no workspace took.
    var picks: [String: Int64] = [:]
    /// Issues whose « Lancer avec Claude » is under way.
    var launching: Set<String> = []

    @ObservationIgnored private var page: WebPage?

    /// The embedded Linear, created on first use on linear.app, signed in with the user's own
    /// Linear session (the default website data store keeps it between launches).
    func webPage() -> WebPage {
        if let page { return page }
        let page = WebPage(navigationDecider: LinearNavigationDecider())
        // Linear shows « Incompatible Browser » to a web view's default user agent, which has
        // no « Version/… Safari/… »: the page presents itself as the Safari of this Mac.
        page.customUserAgent = Self.safariUserAgent
        _ = page.load(Self.home)
        self.page = page
        return page
    }

    static let home = URL(string: "https://linear.app/login")!

    // MARK: Navigation of the embedded Linear

    func goBack() {
        guard let page, let item = page.backForwardList.backList.last else { return }
        _ = page.load(item)
    }

    func goForward() {
        guard let page, let item = page.backForwardList.forwardList.first else { return }
        _ = page.load(item)
    }

    func reload() {
        guard let page else { return }
        if page.isLoading {
            page.stopLoading()
        } else {
            _ = page.reload()
        }
    }

    /// Linear's home: its sign-in page when signed out.
    func goHome() {
        _ = webPage().load(URL(string: "https://linear.app/")!)
    }

    /// « Effacer la connexion » : forgets the embedded Linear's session (and Google's, after a
    /// wrong account), then shows the sign-in page again. Only Mirador's own web data: the
    /// browsers keep theirs.
    func signOut() async {
        let store = WKWebsiteDataStore.default()
        let types = WKWebsiteDataStore.allWebsiteDataTypes()
        let records = await store.dataRecords(ofTypes: types)
        await store.removeData(ofTypes: types, for: records)
        _ = webPage().load(Self.home)
    }

    /// Safari's user agent, with the version of the Safari installed (WebKit is the same).
    static var safariUserAgent: String {
        let version = Bundle(url: URL(fileURLWithPath: "/Applications/Safari.app"))?
            .infoDictionary?["CFBundleShortVersionString"] as? String ?? "26.0"
        return "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 "
            + "(KHTML, like Gecko) Version/\(version) Safari/605.1.15"
    }
}

/// What the Linear views read and call. `AppModel` provides it; the previews draw the views
/// with plain values. Every launch follows a click; Mirador never sends the prompt itself.
@MainActor
protocol LinearModel: AnyObject {
    var linear: LinearState { get }
    /// Not set aside, most urgent first.
    var workspaces: [WorkspaceView] { get }

    /// Reads Linear again in the background.
    func refreshLinear()
    /// Checks the key with Linear, then saves it in the keychain. Returns the error to show,
    /// nil when saved.
    func saveLinearKey(_ key: String) async -> String?
    func removeLinearKey()
    /// Puts the workspace's editor window in front, opens it with the prompt filled in, moves
    /// the issue to « In Progress ». Returns the sentence to show, nil on failure (the error goes
    /// to the window's toast).
    func launchLinearIssue(_ issueId: String, in workspaceId: Int64) async -> String?
    /// The issue open in the embedded Linear, read from Linear when it is not on the board.
    func linearIssue(identifier: String) async -> LinearIssueView?
    func linearWorkspaceSettings(_ workspaceId: Int64) -> LinearWorkspaceSettings?
    func setLinearWorkspaceSettings(_ settings: LinearWorkspaceSettings)
    func openSession(_ sessionId: String) async
}

extension AppModel: LinearModel {
    /// Called with every new state: the board and the key status, from the core's last reading
    /// (no network here).
    func reloadLinear() {
        guard let core else { return }
        if let board = try? core.linearBoard() {
            linear.board = board
        }
        linear.keyStatus = core.linearKeyStatus()
    }

    func refreshLinear() {
        core?.refreshLinear()
    }

    /// The main window opened or closed: Linear is read every 60 s, or every 5 min.
    func setLinearWindowOpen(_ open: Bool) {
        core?.setLinearWindowOpen(open: open)
    }

    func saveLinearKey(_ key: String) async -> String? {
        guard let core else { return tr("Le cœur de Mirador n’a pas démarré.") }
        let result = await Task.detached { Result { try core.saveLinearKey(key: key) } }.value
        reloadLinear()
        switch result {
        case .success: return nil
        case .failure(let error): return coreErrorMessage(error)
        }
    }

    /// The keychain may ask the user first: off the main thread.
    func removeLinearKey() {
        Task { await background { try $0.removeLinearKey() } }
    }

    func launchLinearIssue(_ issueId: String, in workspaceId: Int64) async -> String? {
        raiseEditorWindow(ofWorkspace: workspaceId)
        let message = LaunchMessage()
        await background { core in
            message.value = try core.launchLinearIssue(issueId: issueId, workspaceId: workspaceId)
        }
        return message.value
    }

    func linearIssue(identifier: String) async -> LinearIssueView? {
        guard let core else { return nil }
        return await Task.detached { (try? core.linearIssue(identifier: identifier)) ?? nil }.value
    }

    func linearWorkspaceSettings(_ workspaceId: Int64) -> LinearWorkspaceSettings? {
        try? core?.linearWorkspaceSettings(workspaceId: workspaceId)
    }

    func setLinearWorkspaceSettings(_ settings: LinearWorkspaceSettings) {
        send {
            try $0.setLinearWorkspaceSettings(
                workspaceId: settings.workspaceId, team: settings.team, project: settings.project,
                label: settings.label)
        }
    }
}

/// Carries the core's sentence out of `background` (written there, read after the await).
private final class LaunchMessage: @unchecked Sendable {
    var value: String?
}

/// The Linear model, for the views deep in a page (a workspace's Linear settings).
extension EnvironmentValues {
    @Entry var linearModel: (any LinearModel)? = nil
}

/// Inside the embedded Linear, a link clicked towards another site (a pull request, a
/// document) opens in the default browser; everything else, sign-in redirects included,
/// stays in the view.
struct LinearNavigationDecider: WebPage.NavigationDeciding {
    static func isLinear(_ url: URL) -> Bool {
        guard let host = url.host() else { return true }
        // Google's sign-in page stays in the web view: the session lands in Linear's cookies.
        return host == "linear.app" || host.hasSuffix(".linear.app") || host == "accounts.google.com"
    }

    mutating func decidePolicy(
        for action: WebPage.NavigationAction,
        preferences: inout WebPage.NavigationPreferences
    ) async -> WKNavigationActionPolicy {
        guard action.navigationType == .linkActivated,
              let url = action.request.url,
              let scheme = url.scheme, scheme == "http" || scheme == "https",
              !Self.isLinear(url)
        else { return .allow }
        NSWorkspace.shared.open(url)
        return .cancel
    }
}
