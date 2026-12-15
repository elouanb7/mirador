import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_BENCH_PAGING=1 Mirador --bench-chat-switch <dir>`: does the thread stay put when an
/// older page arrives as one scrolls up, and does the next page still come? In the real window
/// offscreen, with long conversations heavy in tools (where a page often ends in a run of
/// tools). Scrolls up as a trackpad does, in small steps; when the first message changes, the
/// top row seen just before must be where it was (to a step). A page that never comes while
/// the view stands near the top, with older messages left, counts as stuck. Writes
/// `chat-paging.txt` into `<dir>`. Neither the core nor the hooks' socket starts.
/// The shift is rough: a row that leaves the lazy stack counts as gone, and rows of a run of tools
/// fold anew as runs merge. Stuck or not is the sure part.
@MainActor
enum ChatPagingBench {
    /// Points per step of the gesture: a row may move this much between two looks.
    static let step: CGFloat = 15

    struct Arrival {
        let conversation: String
        let shift: CGFloat?
        let duringGesture: Bool
        var offsets = (before: CGFloat(0), after: CGFloat(0))
        var counts = (before: 0, after: 0)
        var marker = ""
    }

    static func run(to directory: URL) throws {
        let conversations = (0..<3).map { BenchConversation.make(index: 40 + $0, count: 420 + $0 * 150, toolHeavy: true) }
        NSApplication.shared.setActivationPolicy(.accessory)
        let model = BenchChatModel(conversations: conversations)
        // Slower pages, as on the largest transcripts measured (up to 35 ms a page).
        model.pageDelay = ProcessInfo.processInfo.environment["MIRADOR_BENCH_PAGE_DELAY"].flatMap { Int($0) } ?? 35
        let state = WindowState()
        let watch = PagingWatch()
        let probe = ChatThreadProbe { _, _ in }
        probe.watchesRows = true
        probe.row = { id, _, frame in watch.row(id, frame) }
        probe.viewport = { frame, offset in watch.viewport(frame, offset) }
        let root = MainWindowView(model: model, state: state)
            .environment(\.chatThreadProbe, probe)
        let window = MainWindowController.makeWindow(rootView: root)
        window.setContentSize(NSSize(width: 1440, height: 900))
        // Never seen: far off the screens, transparent, letting the clicks through.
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
        line("Mirador — older pages while scrolling up (\(Date().formatted(.iso8601)))")
        line("Shift: the top row seen before a page arrived, after minus before (points; a step of the gesture is \(Int(step)) pt)")
        line("")

        var stuck = 0
        var reachedTop = 0
        let look = PageLook(state: state, watch: watch)
        state.chat.open(.session(conversations[0].id))
        wait(1.5)
        for conversation in conversations {
            state.chat.select(.session(conversation.id))
            wait(1.5)
            look.start(conversation.id)
            var gestures = 0
            var stuckHere = false
            while gestures < 40 {
                if state.chat.messages.count >= conversation.messages.count {
                    reachedTop += 1
                    break
                }
                gestures += 1
                gesture(points: 900, window: window, watch: watch, look: look)
                // At rest: a page asked for, or due near the top, arrives.
                let before = look.arrivals.count
                for _ in 0..<120 {
                    wait(0.016)
                    look.look(duringGesture: false)
                    let inFlight = state.chat.messageLimit > state.chat.messages.count
                    if look.arrivals.count > before, !inFlight { break }
                }
                let inFlight = state.chat.messageLimit > state.chat.messages.count
                if look.arrivals.count == before, !inFlight, watch.offset < 160,
                   state.chat.messages.count < conversation.messages.count {
                    stuckHere = true
                    break
                }
            }
            if stuckHere { stuck += 1 }
            let mine = look.arrivals.filter { $0.conversation == conversation.id }
            let jumps = mine.filter { ($0.shift.map { abs($0) > 2 * step }) ?? true }
            let end = stuckHere ? "STUCK at offset \(Int(watch.offset))"
                : state.chat.messages.count >= conversation.messages.count ? "all shown" : "stopped after \(gestures) gestures"
            line("\(conversation.id) (\(conversation.messages.count) messages): \(mine.count) pages, \(jumps.count) jumps, \(state.chat.messages.count) shown, \(end)")
            // Written as it goes: what was measured stays if the run stops.
            try report.write(to: directory.appendingPathComponent("chat-paging.txt"), atomically: true, encoding: .utf8)
        }
        let arrivals = look.arrivals
        for a in arrivals.prefix(12) {
            line("  \(a.conversation): messages \(a.counts.before) → \(a.counts.after), offset \(Int(a.offsets.before)) → \(Int(a.offsets.after)), marker \(a.marker), shift \(a.shift.map { String(format: "%.0f", $0) } ?? "gone")")
        }
        let measured = arrivals.compactMap(\.shift).map(abs).sorted()
        let lost = arrivals.filter { $0.shift == nil }.count
        let jumps = measured.filter { $0 > 2 * step }.count
        line("")
        line("Pages arrived: \(arrivals.count) (\(arrivals.filter(\.duringGesture).count) during a gesture)")
        line("Top row kept (|shift| ≤ \(Int(2 * step)) pt): \(measured.count - jumps) · jumped: \(jumps) · gone from the view: \(lost)")
        if let worst = measured.last {
            line("Shift median \(String(format: "%.1f", measured[measured.count / 2])) pt, worst \(String(format: "%.1f", worst)) pt")
        }
        line("Conversations stuck near the top with older messages left: \(stuck) of \(conversations.count) · top reached: \(reachedTop)")
        let url = directory.appendingPathComponent("chat-paging.txt")
        try report.write(to: url, atomically: true, encoding: .utf8)
        print("Wrote \(url.path)")
    }

    /// Up as two fingers on the trackpad, in small steps, without momentum, looking after each.
    private static func gesture(points: CGFloat, window: NSWindow, watch: PagingWatch, look: PageLook) {
        guard let content = window.contentView else { return }
        let center = content.convert(NSPoint(x: watch.view.midX, y: watch.view.midY), to: nil)
        var view = content.hitTest(content.convert(center, from: nil))
        while let current = view, !(current is NSScrollView) { view = current.superview }
        guard let scrollView = view as? NSScrollView else { return }
        let steps = Int((points / step).rounded())
        for index in 0...(steps + 1) {
            let delta = index == 0 || index > steps ? 0 : Int32(step)
            guard let event = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0)
            else { continue }
            event.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
            // CGScrollPhase: began 1, changed 2, ended 4.
            event.setIntegerValueField(.scrollWheelEventScrollPhase, value: index == 0 ? 1 : index > steps ? 4 : 2)
            if let ns = NSEvent(cgEvent: event) { scrollView.scrollWheel(with: ns) }
            wait(0.016)
            look.look(duringGesture: index <= steps)
        }
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}

/// Between two looks: has a page arrived? Then how far did the top row seen before move.
@MainActor
private final class PageLook {
    let state: WindowState
    let watch: PagingWatch
    private(set) var arrivals: [ChatPagingBench.Arrival] = []
    private var conversation = ""
    private var first: String?
    private var marker: (id: String, minY: CGFloat)?

    init(state: WindowState, watch: PagingWatch) {
        self.state = state
        self.watch = watch
    }

    func start(_ conversation: String) {
        self.conversation = conversation
        first = state.chat.messages.first?.id
        marker = watch.topRow(excluding: ChatThreadItem.items(state.chat.messages).first)
    }

    func look(duringGesture: Bool) {
        if state.chat.messages.first?.id != first {
            // The page is in: let the thread settle, then find the row seen on top.
            let before = (offset, count)
            RunLoop.main.run(until: Date().addingTimeInterval(0.3))
            let shift = marker.flatMap { mark in watch.rows[mark.id].map { $0.minY - mark.minY } }
            var arrival = ChatPagingBench.Arrival(conversation: conversation, shift: shift, duringGesture: duringGesture)
            arrival.offsets = (before.0, watch.offset)
            arrival.counts = (before.1, state.chat.messages.count)
            arrival.marker = marker?.id ?? "none"
            arrivals.append(arrival)
            first = state.chat.messages.first?.id
        }
        marker = watch.topRow(excluding: ChatThreadItem.items(state.chat.messages).first)
        offset = watch.offset
        count = state.chat.messages.count
    }
    private var offset: CGFloat = 0
    private var count = 0
}

/// The tool rows' frames in the window, the thread's view and its offset.
@MainActor
private final class PagingWatch {
    private(set) var rows: [String: CGRect] = [:]
    private(set) var view: CGRect = .zero
    private(set) var offset: CGFloat = 0

    func row(_ id: String, _ frame: CGRect) {
        rows[id] = frame.isNull ? nil : frame
    }

    func viewport(_ frame: CGRect, _ offset: CGFloat) {
        if !frame.isNull { view = frame }
        if !offset.isNaN { self.offset = offset }
    }

    /// The row nearest the top of the view, fully in it (SwiftUI's global points, y down), out
    /// of the first item: a run of tools there merges with the older page and folds anew.
    func topRow(excluding first: ChatThreadItem?) -> (id: String, minY: CGFloat)? {
        rows.filter { row in
            guard view.contains(row.value) else { return false }
            guard let first else { return true }
            let id = row.key.hasPrefix("more-") ? String(row.key.dropFirst(5)) : row.key
            return !first.contains(id)
        }
            .min { $0.value.minY < $1.value.minY }
            .map { ($0.key, $0.value.minY) }
    }
}
