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
    /// One per key saved: the Linear workspaces read.
    var connections: [LinearConnectionView] = []
    /// The page's filters and order, kept between launches.
    var shown: LinearShown = LinearShownPreference.read() {
        didSet { LinearShownPreference.write(shown) }
    }
    /// Counts the core's answers: what a workspace is linked to is read again with each.
    private(set) var revision = 0
    var layout: LinearLayout = .board
    /// Issue id → workspace chosen by the user, for the issues no workspace took.
    var picks: [String: Int64] = [:]
    /// Counts the launches: the embedded Linear reads its issue again after each.
    private(set) var launches = 0
    /// The issues assigned to the user that no session took, the most pressing first: offered in
    /// their workspace's queue (LinearToLaunch.swift).
    var assigned: [LinearIssueView] = []
    /// The menus of the issues opened.
    var choices: [String: LinearIssueChoices] = [:]

    /// The issue whose detail is open, the one before it last.
    private(set) var openedIds: [String] = []
    /// The details read, shown at once when opened again (then read again).
    private(set) var details: [String: LinearIssueDetail] = [:]
    private(set) var detailErrors: [String: String] = [:]
    private(set) var loadingDetails: Set<String> = []

    /// The open issue, as the board has it now, with its detail once read.
    var opened: LinearOpenedIssue? {
        guard let id = openedIds.last else { return nil }
        return LinearOpenedIssue(
            id: id, issue: board?.issue(id: id), detail: details[id], isLoading: loadingDetails.contains(id),
            error: detailErrors[id], choices: choices[id], canGoBack: openedIds.count > 1)
    }

    /// `isWithin`: from the detail of another one (its parent, a sub-issue).
    func open(_ id: String, isWithin: Bool) {
        guard openedIds.last != id else { return }
        openedIds = isWithin ? openedIds + [id] : [id]
    }

    func openPrevious() { if openedIds.count > 1 { openedIds.removeLast() } }
    func closeDetail() {
        openedIds = []
        choices = [:]
    }

    func isReadingDetail(of id: String) { loadingDetails.insert(id) }

    func receive(detail: Result<LinearIssueDetail, any Error>, of id: String) {
        loadingDetails.remove(id)
        switch detail {
        case .success(let detail):
            details[id] = detail
            detailErrors[id] = nil
        case .failure(let error):
            // What was read before stays.
            if details[id] == nil { detailErrors[id] = coreErrorMessage(error) }
        }
    }

    @ObservationIgnored private var page: WebPage?

    func coreAnswered() { revision += 1 }

    func wasLaunched(_ issueId: String) {
        launches += 1
        picks[issueId] = nil
    }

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
    /// The page's filters and order: the board is worked out again at once (no network).
    func showLinear(_ shown: LinearShown)
    /// The end of a column was reached: its next page is read in the background.
    func loadMoreLinear(_ column: String)
    /// An issue dropped in another column (« Passer en »): it moves at once, then Linear is told.
    /// Returns the error to show when Linear refused (the issue went back), nil otherwise.
    func moveLinearIssue(_ issueId: String, to column: String) async -> String?
    /// An issue in full, read from Linear into `linear`.
    func readLinearDetail(_ issueId: String) async
    /// The Linear key's words and page, for « Ajouter un workspace Linear ».
    func linearKeyInfo() async -> ApiKeyView?
    /// Checks a pasted key with Linear, then saves it next to the others.
    func addLinearKey(_ key: String) async -> LinearKeyOutcome
    /// What the new task's field starts with for an issue; nil when it is no longer known (the
    /// error goes to the window's toast).
    func linearIssueTask(_ issueId: String) -> LinearIssueTask?
    /// Before an editor opens with the issue's request: the next session of the workspace is its.
    func expectLinearSession(_ issueId: String, in workspaceId: Int64)
    /// That editor did not open.
    func forgetLinearLaunch(_ issueId: String)
    /// The issue was launched, in `session` when Mirador runs it: it goes to « In Progress ».
    /// Returns the sentence to show, if any.
    func linearLaunched(_ issueId: String, in workspaceId: Int64?, session: String?) async -> String?
    /// Whether the agent has Linear's own tools.
    func readLinearAgentTools() async -> LinearAgentTools
    /// Another priority, another person: at once, then Linear is told. The error to show when it
    /// refused, nil otherwise.
    func setLinearPriority(_ issueId: String, to priority: String) async -> String?
    func assignLinearIssue(_ issueId: String, to assignee: String) async -> String?
    /// What « Nouvelle issue » offers, for `team` once picked.
    func linearNewIssueChoices(workspaceId: Int64?, team: String?) -> LinearNewIssueChoices?
    func linearNewIssueProjects(team: String, workspaceId: Int64?) async -> [LinearFacetOption]
    func createLinearIssue(_ issue: LinearNewIssue) async -> LinearCreation
    /// The issue of a page of the embedded Linear, read from Linear when it is not on the board.
    func linearIssue(address: String) async -> LinearIssueView?
    func linearWorkspaceSettings(_ workspaceId: Int64) -> LinearWorkspaceSettings?
    func setLinearWorkspaceSettings(_ settings: LinearWorkspaceSettings)
}

extension AppModel: LinearModel {
    /// Called with every new state: the board and the key status, from the core's last reading
    /// (no network here).
    func reloadLinear() {
        guard let core else { return }
        if let board = try? core.linearBoard(shown: linear.shown) {
            linear.board = board
        }
        if let assigned = try? core.linearAssignedIssues(), assigned != linear.assigned { linear.assigned = assigned }
        readLinearChoices()
        linear.keyStatus = core.linearKeyStatus()
        linear.connections = core.linearConnections()
        linear.coreAnswered()
    }

    func showLinear(_ shown: LinearShown) {
        linear.shown = shown
        if let board = try? core?.linearBoard(shown: shown) {
            linear.board = board
        }
    }

    func refreshLinear() {
        core?.refreshLinear()
    }

    func loadMoreLinear(_ column: String) {
        core?.loadMoreLinear(column: column)
    }

    func moveLinearIssue(_ issueId: String, to column: String) async -> String? {
        await changeLinear { try $0.moveLinearIssue(issueId: issueId, column: column) }
    }

    func readLinearDetail(_ issueId: String) async {
        guard let core, !linear.loadingDetails.contains(issueId) else { return }
        linear.isReadingDetail(of: issueId)
        readLinearChoices()
        let detail = await Task.detached { Result { try core.linearIssueDetail(issueId: issueId) } }.value
        linear.receive(detail: detail, of: issueId)
        readLinearChoices()
    }

    /// The menus of the issues opened (from the core's last reading: quick).
    private func readLinearChoices() {
        guard let core else { return }
        for id in linear.openedIds {
            guard let choices = try? core.linearIssueChoices(issueId: id), linear.choices[id] != choices else { continue }
            linear.choices[id] = choices
        }
    }

    func linearKeyInfo() async -> ApiKeyView? {
        await apiKeys().first { $0.kind == .linear }
    }

    func addLinearKey(_ key: String) async -> LinearKeyOutcome {
        guard let core else { return .refused(tr("Le cœur de Mirador n’a pas démarré.")) }
        let result = await Task.detached { Result { try core.saveLinearKey(key: key) } }.value
        refresh()
        switch result {
        case .success(let message): return .connected(message)
        case .failure(let error): return .refused(coreErrorMessage(error))
        }
    }

    /// The main window opened or closed: Linear is read every 60 s, or every 5 min.
    func setLinearWindowOpen(_ open: Bool) {
        core?.setLinearWindowOpen(open: open)
    }

    func linearIssueTask(_ issueId: String) -> LinearIssueTask? {
        var task: LinearIssueTask?
        send { task = try $0.linearIssueTask(issueId: issueId) }
        return task
    }

    func expectLinearSession(_ issueId: String, in workspaceId: Int64) {
        send { try $0.expectLinearSession(issueId: issueId, workspaceId: workspaceId) }
    }

    func forgetLinearLaunch(_ issueId: String) {
        core?.forgetLinearLaunch(issueId: issueId)
    }

    func linearLaunched(_ issueId: String, in workspaceId: Int64?, session: String?) async -> String? {
        guard let core else { return nil }
        let result = await Task.detached {
            Result { try core.linearLaunched(issueId: issueId, workspaceId: workspaceId, sessionId: session) }
        }.value
        linear.wasLaunched(issueId)
        switch result {
        case .success(let sentence): return sentence
        case .failure(let error): return coreErrorMessage(error)
        }
    }

    func readLinearAgentTools() async -> LinearAgentTools {
        await Task.detached { linearAgentTools() }.value
    }

    func setLinearPriority(_ issueId: String, to priority: String) async -> String? {
        await changeLinear { try $0.setLinearPriority(issueId: issueId, priority: priority) }
    }

    func assignLinearIssue(_ issueId: String, to assignee: String) async -> String? {
        await changeLinear { try $0.assignLinearIssue(issueId: issueId, assignee: assignee) }
    }

    /// Off the main thread: Linear is told.
    private func changeLinear(_ change: @escaping @Sendable (MiradorCore) throws -> Void) async -> String? {
        guard let core else { return nil }
        let result = await Task.detached { Result { try change(core) } }.value
        if case .failure(let error) = result { return coreErrorMessage(error) }
        return nil
    }

    func linearNewIssueChoices(workspaceId: Int64?, team: String?) -> LinearNewIssueChoices? {
        try? core?.linearNewIssueChoices(workspaceId: workspaceId, team: team)
    }

    func linearNewIssueProjects(team: String, workspaceId: Int64?) async -> [LinearFacetOption] {
        guard let core else { return [] }
        return await Task.detached {
            (try? core.linearNewIssueProjects(team: team, workspaceId: workspaceId)) ?? []
        }.value
    }

    func createLinearIssue(_ issue: LinearNewIssue) async -> LinearCreation {
        guard let core else { return .refused(tr("Le cœur de Mirador n’a pas démarré.")) }
        switch await Task.detached(operation: { Result { try core.createLinearIssue(issue: issue) } }).value {
        case .success(let created): return .created(created)
        case .failure(let error): return .refused(coreErrorMessage(error))
        }
    }

    func linearIssue(address: String) async -> LinearIssueView? {
        guard let core else { return nil }
        return await Task.detached { (try? core.linearIssue(address: address)) ?? nil }.value
    }

    func linearWorkspaceSettings(_ workspaceId: Int64) -> LinearWorkspaceSettings? {
        try? core?.linearWorkspaceSettings(workspaceId: workspaceId)
    }

    func setLinearWorkspaceSettings(_ settings: LinearWorkspaceSettings) {
        send {
            try $0.setLinearWorkspaceSettings(
                workspaceId: settings.workspaceId, organization: settings.organization,
                team: settings.team, project: settings.project, label: settings.label)
        }
    }
}

/// What a key pasted in « Ajouter un workspace Linear » gave: the core's sentence either way.
enum LinearKeyOutcome: Equatable {
    /// « Connecté à Atelier Nord. »
    case connected(String)
    case refused(String)
}

/// What « Créer l’issue » gave.
enum LinearCreation {
    case created(LinearIssueView)
    /// Linear's reason.
    case refused(String)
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
