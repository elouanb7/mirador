import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_BENCH_UNFOLD=1 Mirador --bench-chat-switch <dir>`: does a tool stay where it was
/// clicked as it opens and closes? In the real window offscreen, with the switch bench's
/// conversations: the thread at its bottom, then scrolled up as a trackpad does (a tool in the
/// middle of the view, one near its top), and « + N actions ». Clicks the row with a mouse
/// event, follows its frame in the window through the animation and at rest. Criterion: under
/// 2 pt. Writes `chat-unfold.txt` into `<dir>`. With `MIRADOR_BENCH_UNFOLD_PANEL=1`, « Images et
/// liens » opens or closes before each click: the thread has just changed width.
@MainActor
enum ChatUnfoldBench {
    static let trials = 20

    static func run(_ switchConversations: [BenchConversation], to directory: URL) throws {
        // Several tools in view at once: more per turn, short answers; two pages and more each.
        let conversations = (0..<8).map { BenchConversation.make(index: 20 + $0, count: 130 + $0 * 20, toolHeavy: true) }
        NSApplication.shared.setActivationPolicy(.accessory)
        let model = BenchChatModel(conversations: conversations)
        let state = WindowState()
        let watch = RowWatch()
        let probe = ChatThreadProbe { _, gap in watch.gap = gap }
        probe.watchesRows = true
        probe.row = { id, opens, frame in watch.row(id, opens, frame) }
        probe.viewport = { frame, offset in watch.viewport(frame, offset) }
        let root = MainWindowView(model: model, state: state)
            .environment(\.chatThreadProbe, probe)
        let window = MainWindowController.makeWindow(rootView: root)
        window.setContentSize(NSSize(width: 1440, height: 900))
        // Never seen: far off the screens, transparent, letting the clicks through. The rows'
        // frames come from the layout, drawn or not; the bench's clicks go to the window itself.
        window.alphaValue = 0
        window.ignoresMouseEvents = true
        window.hasShadow = false
        window.collectionBehavior.insert([.transient, .ignoresCycle])
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        window.orderFrontRegardless()
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        defer { window.orderOut(nil) }
        wait(1)

        var report = ""
        func line(_ text: String) {
            print(text)
            report += text + "\n"
        }
        line("Mirador — a tool's place as it opens (\(Date().formatted(.iso8601)))")
        line("Window 1440 × 900 at \(Int(window.frame.minX)), \(Int(window.frame.minY)), transparent, on a screen: \(NSScreen.screens.contains { $0.frame.intersects(window.frame) }) · reduce motion: \(NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)")
        line("Δ: the clicked row's top in the window, after minus before (points); farthest: the most it moved during the animation")
        line("")

        // The long conversations (their last 60 messages, older pages above).
        let long = conversations.filter { $0.messages.count > ChatState.messagePage }.map(\.id)
        state.chat.open(.session(long[0]))
        wait(2)

        // MIRADOR_BENCH_UNFOLD_PLACES=bottom,middle,top,more: some cases only; _START: from that
        // round on (a run cut short goes on in another).
        let environment = ProcessInfo.processInfo.environment
        let places = environment["MIRADOR_BENCH_UNFOLD_PLACES"].map { names in
            Place.allCases.filter { names.split(separator: ",").contains(Substring($0.name)) }
        } ?? Place.allCases
        let firstRound = environment["MIRADOR_BENCH_UNFOLD_START"].flatMap { Int($0) } ?? 0
        let trialsFile = directory.appendingPathComponent("chat-unfold-trials.txt")
        FileManager.default.createFile(atPath: trialsFile.path, contents: nil)
        let trialsOut = try FileHandle(forWritingTo: trialsFile)
        trialsOut.seekToEndOfFile()
        func keep(_ trial: Trial) {
            let text = "\(trial.place.name) | \(trial.opening ? "open" : "close") | \(trial.id) | \(trial.done ? String(format: "%+.1f", trial.delta) : "no change") | \(String(format: "%.1f", trial.farthest))\n"
            trialsOut.write(Data(text.utf8))
        }

        var all: [Trial] = []
        for place in places {
            var trials: [Trial] = []
            var attempt = firstRound
            var skipped = 0
            var scrolls: [CGFloat] = []
            let rounds = ProcessInfo.processInfo.environment["MIRADOR_BENCH_UNFOLD_ROUNDS"].flatMap { Int($0) } ?? 80
            while trials.count < wanted(for: place), attempt < firstRound + rounds {
                let id = long[attempt % long.count]
                let round = attempt / long.count
                attempt += 1
                state.chat.select(.session(id))
                wait(1.4)
                if environment["MIRADOR_BENCH_UNFOLD_PANEL"] == "1" {
                    state.chat.toggleLinksPanel()
                    wait(0.5)
                }
                guard watch.view.height > 100 else {
                    skipped += 1
                    continue
                }
                // Up as a trackpad scrolls: farther at each round.
                if place != .bottom {
                    scroll(up: 240 + CGFloat(round) * 170 + CGFloat(attempt % 3) * 60, in: window, watch: watch)
                    wait(0.5)
                }
                guard let target = pick(place, watch: watch) else {
                    skipped += 1
                    continue
                }
                let open = toggle(target, place: place, opening: true, window: window, watch: watch)
                trials.append(open)
                keep(open)
                // Closed again, from where it stands (not for « + N actions », which stays open).
                if place != .more, open.done, let frame = watch.rows[target]?.frame, frame.minY > watch.view.minY + 4,
                   frame.minY + 36 < watch.view.maxY {
                    let close = toggle(target, place: place, opening: false, window: window, watch: watch)
                    trials.append(close)
                    keep(close)
                }
                // Then scrolled up from there: by as much as the fingers moved, no more.
                if place == .bottom, let before = watch.rows[target]?.frame.minY {
                    scroll(up: 120, in: window, watch: watch)
                    wait(0.3)
                    scrolls.append((watch.rows[target]?.frame.minY ?? .infinity) - before - 120)
                }
            }
            all += trials
            summarize(place, trials, line: line)
            if !scrolls.isEmpty {
                line("  scrolled up by 120 pt right after: off by \(scrolls.map { String(format: "%.0f", $0) }.joined(separator: ", ")) pt")
            }
            if skipped > 0 {
                line("  (\(place.label): \(skipped) rounds without a row to click, view \(Int(watch.view.height)) pt, \(watch.rows.count) rows now, \(watch.reports) reports, \(watch.gone) gone)")
            }
            // Written as it goes: what was measured stays if the run stops.
            try report.write(to: directory.appendingPathComponent("chat-unfold.txt"), atomically: true, encoding: .utf8)
        }
        line("")
        line("Every trial (case | open or close | row | Δ at rest | farthest | offset before → after | at bottom before):")
        for trial in all {
            line(
                "  \(trial.place.label) | \(trial.opening ? "open" : "close") | \(trial.id.suffix(12)) | \(trial.done ? String(format: "%+.1f", trial.delta) : "no change") | \(String(format: "%.1f", trial.farthest)) | \(String(format: "%.0f → %.0f", trial.offsetBefore, trial.offsetAfter)) | \(trial.wasAtBottom ? "yes" : "no")"
            )
        }
        var paths = ""
        for trial in all {
            paths += "\(trial.place.label) | \(trial.opening ? "open" : "close") | \(trial.id)\n"
            paths += "  row: " + trial.path.map { String(format: "%.0fms %.1f/%.0f", $0.ms, $0.top, $0.height) }.joined(separator: " · ") + "\n"
            paths += "  offset: " + trial.offsets.map { String(format: "%.0fms %.1f", $0.ms, $0.offset) }.joined(separator: " · ") + "\n"
        }
        try paths.write(to: directory.appendingPathComponent("chat-unfold-paths.txt"), atomically: true, encoding: .utf8)
        let url = directory.appendingPathComponent("chat-unfold.txt")
        try report.write(to: url, atomically: true, encoding: .utf8)
        print("Wrote \(url.path)")
    }

    // MARK: Cases

    enum Place: CaseIterable {
        /// The thread at its bottom as opened, the lowest tool in view.
        case bottom
        /// Scrolled up, the tool nearest the middle of the view.
        case middle
        /// Scrolled up, the tool nearest the top of the view.
        case top
        /// Scrolled up, « + N actions » nearest the middle.
        case more

        var name: String {
            switch self {
            case .bottom: "bottom"
            case .middle: "middle"
            case .top: "top"
            case .more: "more"
            }
        }

        var label: String {
            switch self {
            case .bottom: "thread at its bottom"
            case .middle: "middle of the view"
            case .top: "top of the view"
            case .more: "« + N actions »"
            }
        }
    }

    private static func wanted(for place: Place) -> Int {
        // An open and a close per round; « + N actions » only opens.
        place == .more ? trials : trials * 2
    }

    struct Trial {
        let place: Place
        let opening: Bool
        let id: String
        /// The row changed height (the click took).
        var done = false
        /// Its top and height at each frame heard, from the click (ms).
        var path: [(ms: Double, top: CGFloat, height: CGFloat)] = []
        var offsets: [(ms: Double, offset: CGFloat)] = []
        var delta: CGFloat = 0
        var farthest: CGFloat = 0
        var offsetBefore: CGFloat = 0
        var offsetAfter: CGFloat = 0
        var wasAtBottom = false
    }

    /// A row in full view, away from the view's edges, as the case wants it.
    private static func pick(_ place: Place, watch: RowWatch) -> String? {
        let view = watch.view
        let candidates = watch.rows.filter { id, row in
            guard row.opens || place == .more else { return false }
            guard (place == .more) == id.hasPrefix("more-") else { return false }
            // Closed rows only (the tool's header is 28 pt).
            guard place == .more || row.frame.height < 34 else { return false }
            return row.frame.minY > view.minY + 12 && row.frame.maxY < view.maxY - 60
        }
        let aim: CGFloat
        switch place {
        case .bottom: aim = view.maxY
        case .middle, .more: aim = view.midY
        case .top: aim = view.minY + 50
        }
        return candidates.min { abs($0.value.frame.midY - aim) < abs($1.value.frame.midY - aim) }?.key
    }

    /// Clicks the row, then follows it for 0.6 s.
    private static func toggle(_ id: String, place: Place, opening: Bool, window: NSWindow, watch: RowWatch) -> Trial {
        var trial = Trial(place: place, opening: opening, id: id)
        guard let before = watch.rows[id]?.frame else { return trial }
        trial.offsetBefore = watch.offset
        trial.wasAtBottom = watch.atBottom
        // « + N actions » goes; the run's first tool takes its place.
        let follow = id.hasPrefix("more-") ? String(id.dropFirst(5)) : id
        let start = CACurrentMediaTime()
        click(CGPoint(x: before.minX + 60, y: before.minY + min(before.height, 28) / 2), in: window)
        wait(0.6)
        trial.offsetAfter = watch.offset
        let trail = watch.trail.filter { $0.at >= start && $0.id == follow && !$0.frame.isNull }
        trial.path = trail.map { (($0.at - start) * 1000, $0.frame.minY, $0.frame.height) }
        trial.offsets = watch.offsets.filter { $0.at >= start }.map { (($0.at - start) * 1000, $0.offset) }
        guard let after = watch.rows[follow]?.frame else {
            // Out of the lazy stack: the thread went far from it.
            trial.done = true
            trial.delta = .infinity
            trial.farthest = .infinity
            return trial
        }
        trial.done = follow != id || abs(after.height - before.height) > 4
        trial.delta = after.minY - before.minY
        trial.farthest = trail.map { abs($0.frame.minY - before.minY) }.max() ?? abs(trial.delta)
        return trial
    }

    private static func summarize(_ place: Place, _ trials: [Trial], line: (String) -> Void) {
        for opening in [true, false] {
            let done = trials.filter { $0.opening == opening && $0.done }
            let missed = trials.filter { $0.opening == opening && !$0.done }.count
            guard !done.isEmpty || missed > 0 else { continue }
            let deltas = done.map { abs($0.delta) }.sorted()
            let farthest = done.map(\.farthest).sorted()
            let over = done.filter { abs($0.delta) >= 2 || $0.farthest >= 2 }.count
            func median(_ values: [CGFloat]) -> String {
                values.isEmpty ? "–" : String(format: "%.1f", values[values.count / 2])
            }
            line(
                "\(place.label), \(opening ? "open" : "close"): \(done.count) trials (\(missed) clicks missed) · |Δ| median \(median(deltas)), max \(deltas.last.map { String(format: "%.1f", $0) } ?? "–") · farthest median \(median(farthest)), max \(farthest.last.map { String(format: "%.1f", $0) } ?? "–") · moved 2 pt or more: \(over) of \(done.count)"
            )
        }
    }

    // MARK: Input

    /// A left click at a point of SwiftUI's global space (the window's content, from the top).
    private static func click(_ point: CGPoint, in window: NSWindow) {
        guard let content = window.contentView else { return }
        let location = content.convert(NSPoint(x: point.x, y: point.y), to: nil)
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            let event = NSEvent.mouseEvent(
                with: type, location: location, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1,
                pressure: type == .leftMouseDown ? 1 : 0
            )
            if let event { window.sendEvent(event) }
            wait(0.03)
        }
    }

    /// Scrolls the thread up as two fingers on the trackpad do: a gesture in ten steps, without
    /// momentum.
    private static func scroll(up points: CGFloat, in window: NSWindow, watch: RowWatch) {
        guard let content = window.contentView else { return }
        let center = content.convert(NSPoint(x: watch.view.midX, y: watch.view.midY), to: nil)
        var view = content.hitTest(content.convert(center, from: nil))
        while let current = view, !(current is NSScrollView) { view = current.superview }
        guard let scrollView = view as? NSScrollView else { return }
        let steps = 10
        for step in 0...(steps + 1) {
            let delta = step == 0 || step > steps ? 0 : Int32((points / CGFloat(steps)).rounded())
            guard let event = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0)
            else { continue }
            event.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
            // CGScrollPhase: began 1, changed 2, ended 4.
            event.setIntegerValueField(.scrollWheelEventScrollPhase, value: step == 0 ? 1 : step > steps ? 4 : 2)
            if let ns = NSEvent(cgEvent: event) { scrollView.scrollWheel(with: ns) }
            wait(0.016)
        }
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}

/// What the thread tells the bench: its rows' frames in the window, its view and its offset.
@MainActor
private final class RowWatch {
    struct Row {
        var frame: CGRect
        var opens: Bool
    }

    private(set) var rows: [String: Row] = [:]
    private(set) var trail: [(at: CFTimeInterval, id: String, frame: CGRect)] = []
    private(set) var view: CGRect = .zero
    private(set) var offset: CGFloat = 0

    /// Points between the end of the thread and the bottom of its view.
    var gap: CGFloat = 0
    var atBottom: Bool { abs(gap) < 2 }

    private(set) var reports = 0
    private(set) var gone = 0

    func row(_ id: String, _ opens: Bool, _ frame: CGRect) {
        reports += 1
        if frame.isNull { gone += 1 }
        if frame.isNull { rows[id] = nil } else { rows[id] = Row(frame: frame, opens: opens) }
        trail.append((CACurrentMediaTime(), id, frame))
        if trail.count > 20_000 { trail.removeFirst(10_000) }
    }

    private(set) var offsets: [(at: CFTimeInterval, offset: CGFloat)] = []

    func viewport(_ frame: CGRect, _ offset: CGFloat) {
        if !frame.isNull { view = frame }
        if !offset.isNaN {
            self.offset = offset
            offsets.append((CACurrentMediaTime(), offset))
            if offsets.count > 20_000 { offsets.removeFirst(10_000) }
        }
    }
}
