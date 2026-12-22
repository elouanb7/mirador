import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_LINEAR=1 Mirador --bench-chat-switch <dir>`: the Linear page in a real window
/// far from the screens, with made-up issues: a card carried to another state, one let go
/// nowhere, the board scrolled by its edge, the detail, the search and a click beside it, a
/// column hidden, then the list. Says what each step gives and takes its picture. Neither the
/// core nor Linear is called. `MIRADOR_CHECK_LINEAR=issue`: « Nouvelle issue » alone, typed,
/// closed, found again and created with the keys.
@MainActor
enum LinearCheck {
    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        if let dark = ProcessInfo.processInfo.environment["MIRADOR_CHECK_DARK"] {
            NSApplication.shared.appearance = NSAppearance(named: dark == "0" ? .aqua : .darkAqua)
        }
        CheckActivation.pretend()
        // The choices of this (unbundled) binary's preferences, as they were.
        let kept = LinearShownPreference.read()
        defer { LinearShownPreference.write(kept) }
        let model = CheckLinearModel()
        let page = WindowState()
        page.destination = .linear
        let window = CheckWindow(
            contentRect: CGRect(x: -30_000, y: -30_000, width: 1240, height: 820),
            styleMask: [.titled, .resizable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentViewController = NSHostingController(
            rootView: LinearScreen(model: model, onOpenSettings: {}, onToast: { print("Toast: \($0.message)") })
                .background(Palette.paper)
                .overlay {
                    LinearNewIssueLayer(linear: model, state: page) { id, _ in print("Launched: \(id)") }
                }
                .environment(\.writeLinearIssue) { page.write($0) })
        window.setFrame(CGRect(x: -30_000, y: -30_000, width: 1240, height: 820), display: true)
        window.orderFrontRegardless()
        wait(1)
        func picture(_ name: String) {
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("linear-\(name).png"))
        }
        let state = model.linear
        func columns() -> String {
            state.board?.columns.map { "\($0.title) \($0.issues.map(\.identifier).joined(separator: ","))" }
                .joined(separator: " | ") ?? "none"
        }
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_LINEAR"] == "issue" {
            newIssue(page, model, in: window, to: directory, picture: picture)
            window.orderOut(nil)
            return
        }
        // What moves between the two layouts, on a screen that is not Retina.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_LINEAR"] == "scale" {
            picture("9-board")
            state.layout = .list
            wait(0.8)
            picture("9-list")
            window.orderOut(nil)
            return
        }
        picture("1-board")
        print("Board: \(columns())")

        // « POR-142 », first of Todo, carried over In Progress. The points are of the window,
        // from its top left.
        let todo = CGPoint(x: 24 + 292 + 12 + 150, y: Self.firstCard(window) + 46)
        let progress = CGPoint(x: todo.x + 304, y: todo.y + 120)
        // The first click of a new window only wakes it.
        click(CGPoint(x: 600, y: 50), in: window)
        wait(0.2)
        drag(from: todo, through: [progress], in: window) { picture("2-carried") }
        wait(0.05)
        picture("2-dropped")
        wait(0.8)
        picture("2-landed")
        print("Card let go over In Progress: \(model.moves), \(columns())")

        // Let go over a state its team does not have: refused.
        drag(from: todo, through: [CGPoint(x: todo.x - 304, y: todo.y + 200)], in: window) { picture("2-refused") }
        wait(0.6)
        print("COM-31 over Backlog: \(model.moves), \(columns())")

        // Let go over the header of the page: back to its place.
        drag(from: todo, through: [CGPoint(x: todo.x + 40, y: 40)], in: window)
        wait(0.6)
        print("Card let go nowhere: \(model.moves.count) move, \(columns())")

        // Held by the right edge: the board goes on.
        drag(from: todo, through: [CGPoint(x: 1225, y: todo.y)], in: window) {
            wait(1.2)
            picture("3-edge")
        }
        wait(0.8)
        picture("3-edge-after")
        print("Card held by the right edge: \(model.moves), \(columns())")

        // A click: its detail; then Échap.
        state.closeDetail()
        click(todo, in: window)
        wait(0.8)
        print("Click on a card: \(state.opened?.issue?.identifier ?? state.opened?.id ?? "none") open, detail \(state.opened?.detail == nil ? "not read" : "read")")
        picture("4-detail")
        click(CGPoint(x: 200, y: 780), in: window)
        wait(0.5)
        print("Click beside the cards: detail \(state.opened == nil ? "closed" : "open")")

        // The workspace of an issue: its list opens from the card, without the detail; words, ↩.
        // (In Progress is the first column in sight since the board went on; POR-142 heads it.)
        let action = CGPoint(x: 90, y: todo.y + 76)
        click(action, in: window)
        wait(0.6)
        let lists = { NSApplication.shared.windows.filter { $0 !== window && $0.isVisible && $0.parent === window } }
        print("Click on the workspace: \(lists().count) list open, detail \(state.opened == nil ? "closed" : "open")")
        if let list = lists().first {
            for character in "mir" { type(String(character), in: list) }
            wait(0.3)
            type("\r", in: list, keyCode: 36)
            wait(0.5)
            print("« mir », ↩: \(lists().count) list open, the search \(window.firstResponder is NSTextView ? "focused" : "left alone")")
            picture("4-workspace")
        }

        // The search: typed, then a click beside its field.
        click(CGPoint(x: 120, y: Self.bar(window)), in: window)
        wait(0.2)
        for character in "portail" { type(String(character), in: window) }
        wait(0.6)
        print("Search: asked \(model.searches), field \(window.firstResponder is NSTextView ? "focused" : "not focused")")
        picture("5-search")
        click(CGPoint(x: 200, y: 780), in: window)
        wait(0.3)
        print("Click beside the search: field \(window.firstResponder is NSTextView ? "focused" : "not focused")")
        model.showLinear(LinearShownPreference.everything)
        wait(0.4)

        model.showLinear(state.shown.togglingColumn("backlog:backlog"))
        wait(0.4)
        print("Backlog hidden: \(columns())")
        picture("6-hidden")

        state.layout = .list
        wait(0.6)
        picture("7-list")
        let row = CGPoint(x: 300, y: Self.firstRow(window))
        click(row, in: window)
        wait(0.6)
        print("Click on a row: \(state.opened?.issue?.identifier ?? "none") open")
        picture("7-list-detail")
        state.closeDetail()
        wait(0.4)
        drag(from: row, through: [CGPoint(x: 320, y: row.y + 190)], in: window) { picture("7-list-carried") }
        wait(0.8)
        print("Row carried down: \(model.moves), \(columns())")
        picture("7-list-after")
        window.orderOut(nil)
    }

    private static func newIssue(
        _ page: WindowState, _ model: CheckLinearModel, in window: NSWindow, to directory: URL, picture: (String) -> Void
    ) {
        let typing = { () -> String in
            (window.firstResponder as? NSTextView).map { "typing in « \($0.string.prefix(24)) »" } ?? "not typing"
        }
        let lists = { NSApplication.shared.windows.filter { $0 !== window && $0.isVisible && $0.parent === window } }
        click(CGPoint(x: 600, y: 50), in: window)
        page.write(LinearNewIssueSeed())
        wait(0.7)
        print("Opened: \(typing())")
        picture("8-issue-empty")
        for character in "Export coupé" { type(String(character), in: window) }
        type("\r", in: window, keyCode: 36)
        wait(0.2)
        for character in "Sur A4." { type(String(character), in: window) }
        for line in 1...3 {
            type("\r", in: window, keyCode: 36)
            for character in "ligne \(line)" { type(String(character), in: window) }
        }
        wait(0.3)
        print("Title, ↩, four lines: \(typing())")
        picture("8-issue-typed")

        // The priority, the first of the row under the text.
        let left = window.frame.width - 10 - LinearDetailPanel.width
        let top = titleBar(window) + LinearHeader.height + 10
        click(CGPoint(x: left + 60, y: top + 49 + 20 + 22 + 10 + 150 + 20 + 14), in: window)
        wait(0.6)
        print("Click on the priority: \(lists().count) list open")
        if let list = lists().first {
            ChatReadingCheck.capture(list, to: directory.appendingPathComponent("linear-8-issue-list.png"))
            type("\u{F701}", in: list, keyCode: 125)
            type("\u{F701}", in: list, keyCode: 125)
            wait(0.1)
            type("\r", in: list, keyCode: 36)
            wait(0.5)
            print("↓ ↓ ↩: \(lists().count) list open")
        }
        picture("8-issue-priority")

        // Échap, wherever the caret is: closed; the words come back.
        type("\u{1B}", in: window, keyCode: 53)
        wait(0.6)
        print("Échap: panel \(page.newIssue == nil ? "closed" : "open")")
        page.newIssue = nil
        wait(0.5)
        page.write(LinearNewIssueSeed())
        wait(0.6)
        print("Opened again: \(typing()), « \(page.newIssue?.title ?? "") » and \(page.newIssue?.description.count ?? 0) characters")
        press("\r", modifiers: .command, keyCode: 36, in: window)
        wait(0.8)
        print("⌘↩: \(model.created), panel \(page.newIssue == nil ? "closed" : "open"), \(page.toast?.message ?? "no toast")")
        page.write(LinearNewIssueSeed())
        wait(0.5)
        print("The next one: « \(page.newIssue?.title ?? "?") »")

        // More words than the window has room for: the panel stays in it.
        page.newIssue = nil
        wait(0.4)
        page.write(LinearNewIssueSeed(
            title: String(repeating: "Un titre qui prend plusieurs lignes ", count: 4),
            description: (1...80).map { "Ligne \($0)" }.joined(separator: "\n"), workspaceId: 1))
        wait(0.7)
        picture("8-issue-long")
    }

    /// A key with ⌘, as the application hands it to the window.
    private static func press(
        _ character: String, modifiers: NSEvent.ModifierFlags, keyCode: UInt16, in window: NSWindow
    ) {
        guard let event = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers,
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            characters: character, charactersIgnoringModifiers: character, isARepeat: false, keyCode: keyCode)
        else { return }
        print("⌘↩ \(window.performKeyEquivalent(with: event) ? "taken" : "not taken")")
    }

    /// Where things stand in a window of that size, from the top: the bar, the first card, the
    /// first row.
    private static func titleBar(_ window: NSWindow) -> CGFloat { window.frame.height - window.contentLayoutRect.height }
    private static func bar(_ window: NSWindow) -> CGFloat { titleBar(window) + 8 + 30 + 12 + 10 + 14 }
    private static func firstCard(_ window: NSWindow) -> CGFloat { bar(window) + 14 + 16 + 6 + 28 + 6 }
    private static func firstRow(_ window: NSWindow) -> CGFloat { bar(window) + 14 + 18 + 34 + 6 + 22 }

    // MARK: The mouse and the keys, from the top left of the window

    private static func send(_ type: NSEvent.EventType, _ point: CGPoint, in window: NSWindow) {
        guard let event = NSEvent.mouseEvent(
            with: type, location: NSPoint(x: point.x, y: window.frame.height - point.y), modifierFlags: [],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            eventNumber: 0, clickCount: 1, pressure: 1)
        else { return }
        // Through the application: the clicks watched for (`onOutsideClick`) are heard there.
        NSApplication.shared.sendEvent(event)
        wait(0.02)
    }

    private static func click(_ point: CGPoint, in window: NSWindow) {
        send(.leftMouseDown, point, in: window)
        send(.leftMouseUp, point, in: window)
    }

    private static func drag(
        from start: CGPoint, through points: [CGPoint], in window: NSWindow, hold: () -> Void = {}
    ) {
        send(.leftMouseDown, start, in: window)
        var last = start
        for point in points {
            for step in 1...10 {
                let share = CGFloat(step) / 10
                send(
                    .leftMouseDragged,
                    CGPoint(x: last.x + (point.x - last.x) * share, y: last.y + (point.y - last.y) * share), in: window)
            }
            last = point
        }
        wait(0.15)
        hold()
        send(.leftMouseUp, last, in: window)
    }

    private static func type(_ character: String, in window: NSWindow, keyCode: UInt16 = 10) {
        guard let event = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: window.windowNumber, context: nil, characters: character,
            charactersIgnoringModifiers: character, isARepeat: false, keyCode: keyCode)
        else { return }
        // The application gives the keys to the key window only, which this one may not be.
        window.sendEvent(event)
        wait(0.03)
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}

/// Says it is the key window, and stays far from the screens. `MIRADOR_CHECK_SCALE=1`: as on a
/// screen that is not Retina, where half a point is half a pixel.
final class CheckWindow: NSWindow {
    private static let scale = ProcessInfo.processInfo.environment["MIRADOR_CHECK_SCALE"].flatMap(Double.init)

    override var backingScaleFactor: CGFloat { Self.scale.map { CGFloat($0) } ?? super.backingScaleFactor }
    override var isKeyWindow: Bool { true }
    override var isMainWindow: Bool { true }
    override var canBecomeKey: Bool { true }
    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect { frameRect }
}

/// SwiftUI only hears taps and drags in the active app, which a check never becomes (it would
/// take the screen from whoever works there): this process says it is.
@MainActor
enum CheckActivation {
    static func pretend() {
        guard let method = class_getInstanceMethod(NSApplication.self, #selector(getter: NSApplication.isActive))
        else { return }
        let active: @convention(block) (AnyObject) -> Bool = { _ in true }
        method_setImplementation(method, imp_implementationWithBlock(active))
    }
}

/// Made-up issues that move when asked, as the core does: at once.
@MainActor
private final class CheckLinearModel: LinearModel {
    let linear = LinearState()
    let workspaces = WindowSample().workspaces
    private(set) var moves: [String] = []
    private(set) var searches: [String] = []
    private(set) var created: [String] = []
    private var full: LinearBoardView

    init() {
        full = LinearSamples.board(workspaces: WindowSample().workspaces)
        // A team without a backlog: its issues are refused there.
        for column in full.columns.indices {
            for index in full.columns[column].issues.indices
            where full.columns[column].issues[index].identifier.hasPrefix("COM") {
                full.columns[column].issues[index].columns.removeAll { $0.hasPrefix("backlog") }
            }
        }
        linear.shown = LinearShownPreference.everything
        linear.board = full
    }

    private func reload() {
        var board = full
        let hidden = Set(linear.shown.hiddenColumns)
        board.columns.removeAll { hidden.contains($0.key) }
        board.columnOptions = LinearSamples.columnOptions(hidden: hidden)
        linear.board = board
    }

    func showLinear(_ shown: LinearShown) {
        if shown.search != linear.shown.search { searches.append(shown.search) }
        linear.shown = shown
        reload()
    }

    func moveLinearIssue(_ issueId: String, to column: String) async -> String? {
        guard let from = full.columns.firstIndex(where: { $0.issues.contains { $0.id == issueId } }),
              let to = full.columns.firstIndex(where: { $0.key == column }),
              let index = full.columns[from].issues.firstIndex(where: { $0.id == issueId })
        else { return "?" }
        var issue = full.columns[from].issues.remove(at: index)
        moves.append("\(issue.identifier) → \(full.columns[to].title)")
        issue.column = column
        issue.stateLabel = full.columns[to].title
        issue.stateKind = full.columns[to].kind
        issue.stateColor = full.columns[to].color
        full.columns[to].issues.insert(issue, at: 0)
        reload()
        return nil
    }

    func readLinearDetail(_ issueId: String) async {
        linear.isReadingDetail(of: issueId)
        try? await Task.sleep(for: .milliseconds(150))
        guard let detail = LinearSamples.opened(on: LinearSamples.board(workspaces: workspaces)).detail else { return }
        linear.receive(detail: .success(detail), of: issueId)
    }

    func refreshLinear() {}
    func loadMoreLinear(_ column: String) {}
    func linearKeyInfo() async -> ApiKeyView? { nil }
    func addLinearKey(_ key: String) async -> LinearKeyOutcome { .refused("") }
    func linearIssueTask(_ issueId: String) -> LinearIssueTask? { nil }
    func expectLinearSession(_ issueId: String, in workspaceId: Int64) {}
    func forgetLinearLaunch(_ issueId: String) {}
    func linearLaunched(_ issueId: String, in workspaceId: Int64?, session: String?) async -> String? { nil }
    func readLinearAgentTools() async -> LinearAgentTools { LinearSamples.missingTools }
    func setLinearPriority(_ issueId: String, to priority: String) async -> String? { nil }
    func assignLinearIssue(_ issueId: String, to assignee: String) async -> String? { nil }
    func linearNewIssueChoices(workspaceId: Int64?, team: String?) -> LinearNewIssueChoices? {
        LinearSamples.newIssueChoices
    }
    func linearNewIssueProjects(team: String, workspaceId: Int64?) async -> [LinearFacetOption] {
        LinearSamples.newIssueProjects
    }
    func createLinearIssue(_ issue: LinearNewIssue) async -> LinearCreation {
        created.append("\(issue.title), priority \(issue.priority), \(issue.description.split(separator: "\n").count) lines")
        return .created(full.columns[1].issues[0])
    }
    func linearIssue(address: String) async -> LinearIssueView? { nil }
    func linearWorkspaceSettings(_ workspaceId: Int64) -> LinearWorkspaceSettings? { nil }
    func setLinearWorkspaceSettings(_ settings: LinearWorkspaceSettings) {}
}
