import AppKit
import MiradorCore
import SwiftUI

/// `Mirador --bench-chat-switch <dir>`: how smoothly the ⌘K chat goes from one conversation to
/// another, measured offscreen with synthetic conversations (40 to 300 messages: long answers,
/// code blocks, tables, tools with their diffs and outputs). Times the Markdown of each
/// conversation, then opens the real window offscreen (as `MIRADOR_CHECK_REAL_WINDOW` does)
/// with the chat on a model serving those conversations after the core's delays, and goes from
/// one to the next: time to the first frame, the main thread's work and its longest stall in
/// the 1.5 s after, where the thread's scroll stands. Writes `chat-switch.txt` into `<dir>`.
/// Neither the core nor the hooks' socket starts: no request of the user's can be caught.
@MainActor
enum ChatSwitchBench {
    /// The conversations' sizes, in messages (the core gives the chat their last 60).
    static let sizes = [300, 40, 120, 80, 250, 60, 200, 150, 100, 45, 280, 90, 300, 70]

    static func run(to directory: URL) throws {
        // MIRADOR_CHECK_READING=1: the request pinned, the search, the focus view, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_READING"] == "1" {
            try ChatReadingCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_WINDOWS=1: the small floating window and the detached conversation, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_WINDOWS"] == "1" {
            try WindowsCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_TERMINAL=1: « Terminal » under a conversation, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_TERMINAL"] == "1" {
            try TerminalCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_SIDEBAR=1: the sidebar while a new version arrives, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_SIDEBAR"] == "1" {
            SidebarCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_QUESTION=1: a long question with previews on the overview's card, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_QUESTION"] == "1" {
            QuestionCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_KEYS=1: the accounts of « Clés API » and the models of a launch, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_KEYS"] == "1" {
            KeysCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_LIVE=1: the model and the effort of a session at work in Mirador, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_LIVE"] == "1" {
            LiveChoiceCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_FLICKER=1: the panels, the window's size and the conversations, filmed, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_FLICKER"] != nil {
            ChatFlickerCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_TASKS=1: « Agents et tâches » beside the thread, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_TASKS"] == "1" {
            ChatTasksCheck.run(to: directory)
            return
        }
        // MIRADOR_CHECK_LINEAR=1: the Linear page, its cards carried and clicked, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_LINEAR"] != nil {
            LinearCheck.run(to: directory)
            return
        }
        try renderTools(to: directory)
        // MIRADOR_BENCH_TOOLS_ONLY=1: the tool pictures alone, no timing.
        if ProcessInfo.processInfo.environment["MIRADOR_BENCH_TOOLS_ONLY"] == "1" { return }
        var report = BenchReport()
        report.line("Mirador — passage d’une conversation à l’autre (\(Date().formatted(.iso8601)))")
        report.line("Build: \(isDebugBuild ? "debug" : "release")")
        let conversations = sizes.enumerated().map { index, size in
            BenchConversation.make(index: index, count: size)
        }
        // MIRADOR_BENCH_UNFOLD=1: whether a tool stays where it was clicked as it opens, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_BENCH_UNFOLD"] == "1" {
            try ChatUnfoldBench.run(conversations, to: directory)
            return
        }
        // MIRADOR_BENCH_PAGING=1: whether the thread stays put as older pages arrive, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_BENCH_PAGING"] == "1" {
            try ChatPagingBench.run(to: directory)
            return
        }
        // MIRADOR_BENCH_MOTION=1: the chat's moves drawn as they go, alone.
        if ProcessInfo.processInfo.environment["MIRADOR_BENCH_MOTION"] == "1" {
            try ChatMotionBench.run(conversations, to: directory)
            return
        }
        report.line("Conversations: \(conversations.count), \(conversations.map(\.messages.count)) messages")
        report.line("")
        measureMarkdown(conversations, into: &report)
        report.line("")
        measureWindow(conversations, into: &report)
        let url = directory.appendingPathComponent("chat-switch.txt")
        try report.text.write(to: url, atomically: true, encoding: .utf8)
        print("Wrote \(url.path)")
    }

    private static var isDebugBuild: Bool {
        #if DEBUG
            true
        #else
            false
        #endif
    }

    // MARK: Tools

    /// A tool of the thread closed, then opened, with the row under it (`chat-tool-*.png`): what
    /// the card looks like before and after its animation (a picture cannot show it running).
    private static func renderTools(to directory: URL) throws {
        let now = WindowSample.now
        func messages(open: Bool) -> [ChatMessageView] {
            var stop = ChatMessageView(id: "t1", role: .tool, text: "TaskStop · b7k2", detail: "TaskStop b7k2 --reason \"done\"", at: now)
            stop.toolName = "TaskStop"
            stop.toolTarget = "b7k2"
            stop.toolMeta = "code 0"
            if open { stop.output = "Task b7k2 stopped.\nOutput kept in .claude/tasks/b7k2.log" }
            var edit = ChatMessageView(id: "t2", role: .tool, text: "Modification · STATUS.md", detail: "~/Code/bench/STATUS.md", at: now)
            edit.toolName = "Edit"
            edit.toolTarget = "…/STATUS.md"
            edit.diff = [
                DiffLineView(kind: .removed, text: "- [ ] Relire le fil", number: 12),
                DiffLineView(kind: .added, text: "- [x] Relire le fil", number: 12),
            ]
            edit.added = 1
            edit.removed = 1
            return [
                ChatMessageView(id: "a1", role: .assistant, text: "J’arrête la tâche, puis je coche l’étape.", detail: nil, at: now),
                stop, edit,
                ChatMessageView(id: "a2", role: .assistant, text: "C’est fait.", detail: nil, at: now),
            ]
        }
        for scheme in [ColorScheme.light, .dark] {
            for open in [false, true] {
                let name = "chat-tool-\(open ? "open" : "closed")-\(scheme == .dark ? "dark" : "light").png"
                try WindowPreviews.write(name, scheme: scheme, to: directory) {
                    ChatThread(sessionId: "tools", messages: messages(open: open))
                        .frame(width: 640, height: open ? 330 : 230)
                        .background(Palette.paper)
                        .environment(\.chatStaticRendering, true)
                }
            }
        }
    }

    // MARK: Markdown

    /// What drawing the messages costs in Markdown alone: blocks, then the inline styles of each
    /// paragraph and heading, for the page the chat shows (60) and for the whole conversation.
    private static func measureMarkdown(_ conversations: [BenchConversation], into report: inout BenchReport) {
        report.line("## Markdown (ChatMarkdown.blocks + inline), best of 3")
        var pageTotal = 0.0
        for conversation in conversations {
            let page = Array(conversation.messages.suffix(ChatState.messagePage))
            let pageMs = best(of: 3) { parseAll(page) }
            let allMs = best(of: 3) { parseAll(conversation.messages) }
            pageTotal += pageMs
            let chars = page.filter { $0.role != .tool }.reduce(0) { $0 + $1.text.count }
            report.line(
                "  #\(conversation.index) \(conversation.messages.count) msgs: page of 60 \(ms(pageMs)) (\(chars / 1000) k chars) · all \(ms(allMs))"
            )
        }
        report.line("  Mean per page of 60: \(ms(pageTotal / Double(conversations.count)))")
    }

    private static func parseAll(_ messages: [ChatMessageView]) {
        for message in messages where message.role != .tool {
            for block in ChatMarkdown.blocks(message.text) {
                switch block {
                case .paragraph(let source), .heading(let source): _ = ChatMarkdown.inline(source)
                case .table(let header, let rows): for cell in header + rows.flatMap({ $0 }) { _ = ChatMarkdown.inline(cell) }
                case .code: break
                }
            }
        }
    }

    // MARK: Real window

    private static func measureWindow(_ conversations: [BenchConversation], into report: inout BenchReport) {
        NSApplication.shared.setActivationPolicy(.accessory)
        let model = BenchChatModel(conversations: conversations)
        let state = WindowState()
        let probe = RunLoopProbe()
        let root = MainWindowView(model: model, state: state)
            .environment(\.chatThreadProbe, ChatThreadProbe { sessionId, gap in probe.heard(sessionId, gap) })
        let window = MainWindowController.makeWindow(rootView: root)
        window.setContentSize(NSSize(width: 1440, height: 900))
        // Offscreen, AppKit counts the window as hidden; MIRADOR_BENCH_ONSCREEN=1 puts it on the
        // screen, transparent and letting the clicks through, for what changes when it is seen.
        let onScreen = ProcessInfo.processInfo.environment["MIRADOR_BENCH_ONSCREEN"] == "1"
        if onScreen {
            window.alphaValue = 0.01
            window.ignoresMouseEvents = true
            window.setFrameOrigin(NSScreen.main?.visibleFrame.origin ?? .zero)
        } else {
            // macOS brings a window back onto a screen: transparent and letting the clicks
            // through, never seen.
            window.alphaValue = 0
            window.ignoresMouseEvents = true
            window.hasShadow = false
            window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        }
        window.orderFrontRegardless()
        probe.start()
        defer {
            probe.stop()
            window.orderOut(nil)
        }
        func wait(_ seconds: Double) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }
        wait(1)

        let ids = conversations.map(\.id)
        state.chat.open(.session(ids[0]))
        // The read ahead takes the 10 most recent, 3 per round of 2 s.
        let deadline = Date().addingTimeInterval(12)
        while Date() < deadline, !state.chat.uncached(Array(ids.prefix(10))).isEmpty { wait(0.2) }
        wait(2.5)
        report.line("## Real window, chat open (1440 × 900, offscreen)")
        report.line(
            "  Window \(onScreen ? "on screen, transparent" : "offscreen"), visible to AppKit: \(window.occlusionState.contains(.visible)) · read ahead: \(10 - state.chat.uncached(Array(ids.prefix(10))).count) of 10"
        )
        report.line(
            "  Core delays simulated: messages \(BenchChatModel.messagesFirst) ms the first time then \(BenchChatModel.messagesAgain) ms, links \(BenchChatModel.linksFirst) ms then \(BenchChatModel.linksAgain) ms"
        )
        report.line("  first frame: the click's run of the main loop, until its frame is committed")
        report.line("  shown: when the new conversation's thread is on screen")
        report.line("  gap: points between its end and the bottom of the view when shown → farthest after → at rest; moves: scroll changes heard after it was shown")
        report.line("")
        report.line("  to | msgs | kind | first frame | shown | main thread busy in 1.5 s (runs > 0.2 ms) | longest run | gap shown → farthest → rest | moves | older page asked | last run")
        if ProcessInfo.processInfo.environment["MIRADOR_BENCH_PROFILE"] == "1" {
            print("PROFILE START"); fflush(stdout)
            for round in 0..<100 {
                state.chat.select(.session(ids[1 + round % 9]))
                wait(0.3)
            }
            return
        }
        var cached: [SwitchMeasure] = []
        var uncached: [SwitchMeasure] = []
        let sequence: [(Int, String)] =
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 4, 1].map { ($0, "read ahead") } + [10, 11, 12, 13].map { ($0, "never read") }
        for (index, kind) in sequence {
            let id = ids[index]
            let wasCached = state.chat.uncached([id]).isEmpty
            let measure = switchTo(id, state: state, probe: probe)
            let gap = measure.gapWhenShown.map {
                String(format: "%.0f → %.0f → %.0f pt", $0, measure.farthestGap ?? $0, measure.restGap ?? .nan)
            } ?? "–"
            report.line(
                "  #\(index) | \(conversations[index].messages.count) | \(kind) | \(ms(measure.firstFrame)) | \(measure.shownAt.map(ms) ?? "–") | \(ms(measure.busy)) (\(measure.runs)) | \(ms(measure.longest)) | \(gap) | \(measure.moves) | \(measure.olderAsked ? "yes" : "no") | \(ms(measure.lastRun))"
            )
            if wasCached { cached.append(measure) } else { uncached.append(measure) }
        }
        report.line("")
        summarize("Read ahead (shown from the cache)", cached, into: &report)
        summarize("Never read (read on the click)", uncached, into: &report)

        // From « Nouvelle conversation » to a conversation, « Images et liens » open: the panel
        // comes back with the conversation.
        report.line("")
        report.line("## From « Nouvelle conversation » to a conversation (« Images et liens » open)")
        let linksWere = state.chat.showsLinksPanel
        if !linksWere { state.chat.toggleLinksPanel() }
        var fromNew: [SwitchMeasure] = []
        for index in [2, 5, 8, 3] {
            state.chat.select(.new)
            wait(0.6)
            let measure = switchTo(ids[index], state: state, probe: probe)
            let gap = measure.gapWhenShown.map {
                String(format: "%.0f → %.0f → %.0f pt", $0, measure.farthestGap ?? $0, measure.restGap ?? .nan)
            } ?? "–"
            report.line(
                "  #\(index) | \(conversations[index].messages.count) | from new | \(ms(measure.firstFrame)) | \(measure.shownAt.map(ms) ?? "–") | \(ms(measure.busy)) (\(measure.runs)) | \(ms(measure.longest)) | \(gap) | \(measure.moves) | \(measure.olderAsked ? "yes" : "no") | \(ms(measure.lastRun))"
            )
            fromNew.append(measure)
        }
        summarize("From « Nouvelle conversation »", fromNew, into: &report)
        if !linksWere { state.chat.toggleLinksPanel() }

        // While a conversation is shown: the read loop every 2 s, nothing new.
        report.line("")
        report.line("## Read loop while a conversation is shown (12 s, nothing changes)")
        probe.reset()
        wait(12)
        let slices = probe.slices.filter { $0.duration > 0.0005 }
        report.line(
            "  Runs > 0.5 ms: \(slices.count) · busy \(ms(slices.reduce(0) { $0 + $1.duration } * 1000)) · longest \(ms((slices.map(\.duration).max() ?? 0) * 1000))"
        )

        // « Images et liens » beside the conversation shown, opened and closed (as it was at the
        // end: the state is a preference).
        report.line("")
        report.line("## « Images et liens » opened and closed (6 times)")
        report.line("  (offscreen, nothing paces the frames to a display: an animation's frames run back to back)")
        report.line("  move | main thread busy in 1 s (runs > 0.2 ms) | per run | longest run | last run")
        for _ in 0..<6 {
            probe.reset()
            let opening = !state.chat.showsLinksPanel
            let timer = Timer(timeInterval: 0.001, repeats: false) { _ in
                MainActor.assumeIsolated {
                    probe.clickedAt = CACurrentMediaTime()
                    state.chat.toggleLinksPanel()
                }
            }
            RunLoop.main.add(timer, forMode: .common)
            RunLoop.main.run(until: Date().addingTimeInterval(1))
            let runs = probe.slices.filter { $0.end > probe.clickedAt && $0.duration > 0.0002 }
            let busy = runs.reduce(0) { $0 + $1.duration } * 1000
            report.line(
                "  \(opening ? "open" : "close") | \(ms(busy)) (\(runs.count)) | \(ms(runs.isEmpty ? 0 : busy / Double(runs.count))) | \(ms((runs.map(\.duration).max() ?? 0) * 1000)) | \(ms(((runs.last?.end ?? probe.clickedAt) - probe.clickedAt) * 1000))"
            )
        }
    }

    private static func summarize(_ title: String, _ measures: [SwitchMeasure], into report: inout BenchReport) {
        guard !measures.isEmpty else { return }
        func median(_ values: [Double]) -> Double {
            let sorted = values.sorted()
            return sorted.isEmpty ? 0 : sorted[sorted.count / 2]
        }
        let first = measures.map(\.firstFrame)
        let shown = measures.compactMap(\.shownAt)
        let busy = measures.map(\.busy)
        let longest = measures.map(\.longest)
        let offBottom = measures.filter { abs($0.gapWhenShown ?? 0) > 2 || abs($0.farthestGap ?? 0) > 2 || abs($0.restGap ?? 0) > 2 }.count
        report.line("  \(title), \(measures.count) switches:")
        report.line("    first frame median \(ms(median(first))), max \(ms(first.max() ?? 0))")
        report.line("    shown median \(ms(median(shown))), max \(ms(shown.max() ?? 0))")
        report.line("    longest run median \(ms(median(longest))), max \(ms(longest.max() ?? 0)) · busy median \(ms(median(busy)))")
        report.line("    thread away from its bottom at some frame: \(offBottom) of \(measures.count)")
    }

    /// Selects the conversation as a click on its row does, then watches the main thread for
    /// 1.5 s: every run of its loop (from waking to sleeping again, the frame committed) and
    /// where the thread stood at its end.
    private static func switchTo(_ id: String, state: WindowState, probe: RunLoopProbe) -> SwitchMeasure {
        probe.reset()
        let timer = Timer(timeInterval: 0.001, repeats: false) { _ in
            MainActor.assumeIsolated {
                probe.clickedAt = CACurrentMediaTime()
                state.chat.select(.session(id))
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        RunLoop.main.run(until: Date().addingTimeInterval(1.5))
        let clickedAt = probe.clickedAt
        let slices = probe.slices.filter { $0.end > clickedAt && $0.duration > 0.0002 }
        var measure = SwitchMeasure()
        guard let first = slices.first else { return measure }
        measure.firstFrame = (first.end - clickedAt) * 1000
        measure.busy = slices.reduce(0) { $0 + $1.duration } * 1000
        measure.runs = slices.count
        measure.longest = (slices.map(\.duration).max() ?? 0) * 1000
        measure.lastRun = ((slices.last?.end ?? clickedAt) - clickedAt) * 1000
        if let at = slices.first(where: { $0.thread?.sessionId == id }) {
            measure.shownAt = (at.end - clickedAt) * 1000
            measure.gapWhenShown = at.thread?.gap
            let after = probe.heard.filter { $0.at > at.end && $0.sessionId == id }
            measure.moves = after.count
            measure.farthestGap = after.map(\.gap).max { abs($0) < abs($1) }
            measure.restGap = probe.thread?.sessionId == id ? probe.thread?.gap : nil
        }
        measure.olderAsked = state.chat.canLoadOlder && state.chat.messages.count > ChatState.messagePage
        return measure
    }

    private static func best(of count: Int, _ work: () -> Void) -> Double {
        (0..<count).map { _ in
            let start = CACurrentMediaTime()
            work()
            return (CACurrentMediaTime() - start) * 1000
        }.min() ?? 0
    }

    private static func ms(_ value: Double) -> String {
        String(format: "%.1f ms", value)
    }
}

private struct BenchReport {
    var text = ""
    mutating func line(_ line: String) {
        print(line)
        text += line + "\n"
    }
}

private struct SwitchMeasure {
    var firstFrame = 0.0
    var shownAt: Double?
    var busy = 0.0
    var runs = 0
    var longest = 0.0
    /// When the main loop last worked after the click (an animation still going shows here).
    var lastRun = 0.0
    var gapWhenShown: CGFloat?
    /// The farthest from the bottom the thread went after it was shown, and where it rests.
    var farthestGap: CGFloat?
    var restGap: CGFloat?
    /// Scroll changes heard after the thread was shown.
    var moves = 0
    var olderAsked = false
}

// MARK: - Main thread probe

/// Times each run of the main run loop: from waking up to going to sleep again, after Core
/// Animation committed the frame (its observer runs before ours); notes what the thread showed
/// then (`chatThreadProbe`).
@MainActor
final class RunLoopProbe {
    struct Slice {
        let start: CFTimeInterval
        let end: CFTimeInterval
        var duration: CFTimeInterval { end - start }
        /// The conversation the thread showed once the run was over, and its gap to the bottom.
        let thread: (sessionId: String, gap: CGFloat)?
    }

    private(set) var slices: [Slice] = []
    /// When the bench clicked (CACurrentMediaTime).
    var clickedAt: CFTimeInterval = 0
    /// As the thread last reported it.
    private(set) var thread: (sessionId: String, gap: CGFloat)?
    /// Every report of the thread's since the last reset.
    private(set) var heard: [(at: CFTimeInterval, sessionId: String, gap: CGFloat)] = []

    func heard(_ sessionId: String, _ gap: CGFloat) {
        thread = (sessionId, gap)
        heard.append((CACurrentMediaTime(), sessionId, gap))
    }
    private var wokeAt: CFTimeInterval?
    private var observers: [CFRunLoopObserver] = []

    func start() {
        let wake = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.afterWaiting.rawValue, true, CFIndex.min) { _, _ in
            MainActor.assumeIsolated { self.wokeAt = CACurrentMediaTime() }
        }
        let sleep = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, CFIndex.max) { _, _ in
            MainActor.assumeIsolated {
                let end = CACurrentMediaTime()
                guard let start = self.wokeAt else { return }
                self.wokeAt = nil
                self.slices.append(Slice(start: start, end: end, thread: self.thread))
            }
        }
        for observer in [wake, sleep].compactMap({ $0 }) {
            CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
            observers.append(observer)
        }
    }

    func stop() {
        for observer in observers { CFRunLoopRemoveObserver(CFRunLoopGetMain(), observer, .commonModes) }
        observers = []
    }

    func reset() {
        slices = []
        heard = []
    }
}

// MARK: - Synthetic conversations

/// A conversation as the core would give it: prompts, Claude's answers in Markdown (headings,
/// lists, code blocks, tables, long paragraphs), tools with their diffs and outputs.
struct BenchConversation {
    let index: Int
    let id: String
    let view: ConversationView
    let messages: [ChatMessageView]
    let links: ConversationLinksView

    @MainActor
    /// `toolHeavy`: more tools per turn and short answers, several tools in view at once (the
    /// unfold bench).
    static func make(index: Int, count: Int, toolHeavy: Bool = false) -> BenchConversation {
        var random = BenchRandom(seed: UInt64(index + 1) * 7919)
        let id = "bench-\(index)"
        let now = WindowSample.now
        var messages: [ChatMessageView] = []
        var at = now - Int64(count) * 30_000
        func add(_ role: ChatRole, _ text: String, _ detail: String? = nil, _ shape: (inout ChatMessageView) -> Void = { _ in }) {
            at += 30_000
            var message = ChatMessageView(id: "\(id)-m\(messages.count)", role: role, text: text, detail: detail, at: at)
            shape(&message)
            messages.append(message)
        }
        while messages.count < count {
            add(.user, random.prompt())
            add(.assistant, random.sentences(1...2))
            for _ in 0..<random.int(toolHeavy ? 2...9 : 1...7) where messages.count < count - 1 {
                random.tool(add)
            }
            if messages.count < count { add(.assistant, toolHeavy ? random.sentences(1...3) : random.answer()) }
        }
        let conversation = ChatSamples.conversation(
            id, Int64(index % 4 + 1), ["Portail client", "Commissions", "Gestion de flotte", "Mirador"][index % 4],
            random.sentence(words: 4...9), index % 5 == 0 ? .running : .review, index % 5 == 0 ? "En cours" : "À relire",
            last: random.sentence(words: 6...12), at: now - Int64(index) * 7 * 60_000, folder: "~/Code/bench-\(index)"
        )
        let links = (0..<random.int(3...14)).map { n in
            ChatLinkView(
                kind: n % 3 == 0 ? .link : .file, sender: n % 4 == 0 ? .user : .claude,
                name: "src/module_\(n).ts", target: "~/Code/bench-\(index)/src/module_\(n).ts",
                open: n % 3 == 0 ? "https://example.com/docs/\(n)" : nil,
                label: n % 3 == 0 ? "Page lue" : "Lu", senderLabel: n % 4 == 0 ? "Moi" : "Claude",
                at: now - Int64(n) * 60_000, time: "17:\(10 + n)", messageId: messages[max(0, messages.count - 1 - n * 3)].id,
                messagesFromEnd: UInt64(n * 3), count: 1
            )
        }
        return BenchConversation(
            index: index, id: id, view: conversation, messages: messages,
            links: ConversationLinksView(
                items: links, total: UInt32(links.count), files: UInt32(links.filter { $0.kind != .link }.count),
                links: UInt32(links.filter { $0.kind == .link }.count), messageCount: UInt64(count), complete: true
            )
        )
    }
}

/// splitmix64: the same conversations at every run.
struct BenchRandom {
    var state: UInt64

    init(seed: UInt64) { state = seed }

    mutating func next() -> UInt64 {
        state &+= 0x9E37_79B9_7F4A_7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58_476D_1CE4_E5B9
        z = (z ^ (z >> 27)) &* 0x94D0_49BB_1331_11EB
        return z ^ (z >> 31)
    }

    mutating func int(_ range: ClosedRange<Int>) -> Int {
        range.lowerBound + Int(next() % UInt64(range.count))
    }

    mutating func chance(_ percent: Int) -> Bool { int(0...99) < percent }

    mutating func pick<T>(_ items: [T]) -> T { items[int(0...(items.count - 1))] }

    private static let words = (
        "le la les un une des du de dans pour avec sans sur sous entre après avant puis ensuite donc mais car "
            + "module fichier fonction composant scope portail commande migration test tests requête réponse cache "
            + "session conversation transcription message fil liste panneau encoche fenêtre réglage valeur clé index "
            + "lit écrit vérifie corrige ajoute supprime déplace renomme garde montre calcule compare relance attend "
            + "rapide lent stable propre complet partiel vide long court premier dernier nouveau ancien même autre"
    ).split(separator: " ").map(String.init)

    private static let identifiers = [
        "requireScope", "config/oidc.ts", "orders:read", "ChatThread", "MessageReader::read", "npm test",
        "studio:read", "src/lib.rs", "useMemo", "LazyVStack", "conversation_messages", "migrations/014.sql",
    ]

    mutating func sentence(words count: ClosedRange<Int>) -> String {
        var parts: [String] = []
        for _ in 0..<int(count) {
            switch int(0...29) {
            case 0: parts.append("`\(pick(Self.identifiers))`")
            case 1: parts.append("**\(pick(Self.words))**")
            case 2: parts.append("*\(pick(Self.words))*")
            case 3: parts.append("[\(pick(Self.words))](https://example.com/\(pick(Self.words)))")
            default: parts.append(pick(Self.words))
            }
        }
        let text = parts.joined(separator: " ")
        return text.prefix(1).uppercased() + text.dropFirst() + "."
    }

    mutating func sentences(_ count: ClosedRange<Int>) -> String {
        (0..<int(count)).map { _ in sentence(words: 8...24) }.joined(separator: " ")
    }

    mutating func codeLines(_ count: ClosedRange<Int>) -> [String] {
        let templates = [
            "export function handle%ld(request: Request): Response {",
            "  const value%ld = await store.read(\"key-%ld\", { timeout: 300 })",
            "  if (!value%ld) return Response.error(404, \"absent\")",
            "    let item_%ld = items.iter().filter(|x| x.score > %ld).count();",
            "func update%ld(_ state: inout State) { state.count += %ld }",
            "}",
            "  // %ld: keep the order of the rows",
            "  return { ok: true, id: %ld, items: rows.slice(0, %ld) }",
        ]
        return (0..<int(count)).map { n in
            String(format: pick(templates), n, n * 7 % 97, n)
        }
    }

    mutating func prompt() -> String {
        switch int(0...9) {
        case 0...5: return sentences(1...3)
        case 6...7:
            return sentences(2...4) + "\n\n" + (0..<int(3...6)).map { _ in "- " + sentence(words: 5...14) }.joined(separator: "\n")
        default:
            return sentences(1...2) + "\n\n```\n" + codeLines(20...80).joined(separator: "\n") + "\n```"
        }
    }

    mutating func answer() -> String {
        var parts: [String] = []
        if chance(60) { parts.append("## " + sentence(words: 2...5).dropLast()) }
        for _ in 0..<int(1...5) { parts.append(sentences(2...7)) }
        if chance(70) {
            parts.append((0..<int(3...8)).map { _ in "- " + sentence(words: 6...18) }.joined(separator: "\n"))
        }
        if chance(50) {
            parts.append("```ts\n" + codeLines(6...40).joined(separator: "\n") + "\n```")
        }
        if chance(25) {
            let rows = (0..<int(3...8)).map { n in "| `\(pick(Self.identifiers))` | \(pick(Self.words)) | \(n * 13) ms |" }
            parts.append((["| Fichier | État | Durée |", "|---|---|---|"] + rows).joined(separator: "\n"))
        }
        if chance(40) { parts.append("### " + sentence(words: 2...4).dropLast()) ; parts.append(sentences(3...9)) }
        if chance(50) {
            parts.append("Fait — " + sentence(words: 6...12) + "\nÀ valider — " + sentence(words: 6...12) + "\nSuite — " + sentence(words: 6...12))
        }
        return parts.joined(separator: "\n\n")
    }

    mutating func tool(_ add: (ChatRole, String, String?, (inout ChatMessageView) -> Void) -> Void) {
        let file = "src/\(pick(["portal", "orders", "scope", "chat", "core"]))/\(pick(Self.words))_\(int(1...99)).ts"
        switch int(0...9) {
        case 0...2:
            let lines = int(40...900)
            add(.tool, "Lecture · \(file)", "~/Code/bench/\(file)") { message in
                message.toolName = "Read"
                message.toolTarget = file
                message.toolMeta = "\(lines) lignes"
            }
        case 3:
            add(.tool, "Recherche · requireScope", "requireScope") { message in
                message.toolName = "Grep"
                message.toolTarget = "requireScope"
                message.toolMeta = "\(int(1...20)) fichiers"
            }
        case 4...6:
            let code = codeLines(6...60)
            var number = UInt64(int(1...400))
            var diff: [DiffLineView] = []
            var added: UInt32 = 0
            var removed: UInt32 = 0
            for line in code {
                let kind: DiffKind = pick([.context, .context, .added, .removed])
                if kind == .added { added += 1 }
                if kind == .removed { removed += 1 }
                diff.append(DiffLineView(kind: kind, text: line, number: number))
                number += 1
            }
            add(.tool, "Modification · \(file)", "~/Code/bench/\(file)") { message in
                message.toolName = "Edit"
                message.toolTarget = file
                message.diff = diff
                message.added = added
                message.removed = removed
                message.output = "Fichier modifié."
            }
        default:
            let command = pick(["npm test -- oidc --reporter=dot", "cargo test -p mirador-core", "swift build", "git status --short"])
            let failed = chance(15)
            let output = codeLines(3...150).joined(separator: "\n")
            add(.tool, "Bash · \(command)", command) { message in
                message.toolName = "Bash"
                message.toolTarget = command
                message.toolMeta = failed ? "code 1" : "code 0"
                message.output = output
                message.outputIsError = failed
            }
        }
    }
}

// MARK: - Model

/// The window's sample data, and the chat's conversations served as the core would: off the
/// main thread, one read at a time (the core's lock), after its measured delays, as new values
/// each time (UniFFI makes new strings at every call). Every action does nothing.
@MainActor
final class BenchChatModel: WindowModel, ChatModel {
    /// Milliseconds, from `bench_chat_switch_reads` in the core (a 6 to 17 MB transcript read in
    /// 1.4 ms the first time, 0.25 ms after; its links in 4 to 11 ms), plus the crossing.
    nonisolated static let messagesFirst = 3
    nonisolated static let messagesAgain = 1
    nonisolated static let linksFirst = 12
    nonisolated static let linksAgain = 1

    let data = WindowSample()
    let benchConversations: [BenchConversation]
    /// Milliseconds more for a page beyond the first (the paging bench: the largest transcripts).
    var pageDelay = 0
    /// And for a conversation read for the first time (`ChatFlickerCheck`: one long to read).
    var firstDelay = 0
    private var readOnce: Set<String> = []
    private var linksOnce: Set<String> = []
    private let coreQueue = DispatchQueue(label: "bench.core")
    /// « Terminal », for `TerminalCheck`: its shells, what runs in them.
    let terminals = TerminalState()
    var shells: [String: SampleShell] = [:]
    var commands: [String: String] = [:]

    init(conversations: [BenchConversation]) {
        benchConversations = conversations
    }

    /// Requests waiting in the bench's conversations, for `WindowsCheck`.
    var pending: [RequestView]?
    var snapshot: CoreSnapshot {
        var snapshot = data.snapshot
        if let pending { snapshot.pending = pending }
        return snapshot
    }
    var workspaces: [WorkspaceView] { data.workspaces }
    var lastError: String? { nil }
    func requests(inWorkspace id: Int64) -> [RequestView] { [] }
    func sessions(inWorkspace id: Int64) -> [SessionView] { [] }
    func allow(_ id: Int64) {}
    func allowAlways(_ id: Int64, rule: UInt32) {}
    func deny(_ id: Int64) {}
    func answer(_ id: Int64, _ answers: [String: String]) {}
    func openInEditor(_ id: Int64) {}
    func answerTerminal(_ id: Int64, action: Int) {}
    func validateWorkspace(_ id: Int64) {}
    func ignoreWorkspace(_ id: Int64) {}
    func detectWorkspaces() async {}
    func suggestProject(for text: String) async -> ProjectSuggestion? { nil }
    func launch(_ text: String, in workspaceId: Int64, suggested: Int64?, editor: EditorView?) async {}
    func openSession(_ sessionId: String) async {}

    /// Off the main thread, after `delay` ms, one at a time.
    private func core<T: Sendable>(_ delay: Int, _ make: @escaping @Sendable () -> T) async -> T {
        await withCheckedContinuation { continuation in
            coreQueue.async {
                Thread.sleep(forTimeInterval: Double(delay) / 1000)
                continuation.resume(returning: make())
            }
        }
    }

    /// The one Mirador runs, at work, for `LiveChoiceCheck`: what it was asked, in order.
    var atWork: String?
    var live = ChatToolSamples.info()
    var liveFailure: String?
    private(set) var liveCalls: [String] = []
    private(set) var livePasted: [String] = []
    private(set) var liveAtOnce = 0
    func hostedSession(_ sessionId: String) async -> HostedSessionView? {
        guard sessionId == atWork else { return nil }
        var view = PermissionModeSamples.hosted
        view.sessionId = sessionId
        return view
    }
    func changeHostedChoice(_ sessionId: String, to choice: ChatSessionChoice) async -> String? {
        liveCalls.append([choice.model, choice.effort, choice.ultracode.map { "ultracode \($0)" }]
            .compactMap { $0 }.joined(separator: " + "))
        liveAtOnce += 1
        defer { liveAtOnce -= 1 }
        if liveAtOnce > 1 { liveCalls.append("two at once") }
        try? await Task.sleep(for: .milliseconds(500))
        if let liveFailure { return liveFailure }
        if let model = live.models.first(where: { $0.alias == choice.model }) {
            (live.currentModel, live.currentModelAlias) = (model.label, model.alias)
        }
        live.currentEffort = choice.effort ?? live.currentEffort
        live.ultracode = choice.ultracode ?? live.ultracode
        return nil
    }
    func sendToHosted(_ text: String, pasted: [String], toSession sessionId: String) async -> String? {
        liveCalls.append("« \(text) »")
        livePasted = pasted
        return nil
    }

    func conversations() async -> [ConversationView]? {
        let list = benchConversations.map { conversation in
            var view = conversation.view
            guard view.sessionId == atWork else { return view }
            (view.hosted, view.launchedInMirador, view.state) = (true, true, .running)
            (view.mode, view.modeLabel) = (.acceptEdits, "Modifications acceptées")
            return view
        }
        return await core(1) { list.map(Fresh.conversation) }
    }

    func conversationMessages(_ sessionId: String, limit: UInt32) async -> [ChatMessageView]? {
        guard let conversation = benchConversations.first(where: { $0.id == sessionId }) else { return nil }
        let delay = (readOnce.insert(sessionId).inserted ? Self.messagesFirst + firstDelay : Self.messagesAgain)
            + (Int(limit) > ChatState.messagePage ? pageDelay : 0)
        let page = Array(conversation.messages.suffix(Int(limit)))
        return await core(delay) { page.map(Fresh.message) }
    }

    func usage() async -> UsageView? { ChatSamples.usage(now: WindowSample.now) }
    func usageMissingLabel() async -> String? { nil }
    func conversationModel(_ sessionId: String) async -> String? {
        await core(Self.messagesAgain) { "Opus 5.5 · effort très élevé" }
    }
    var followUpEnabled: Bool { true }
    var followUpSendingSession: String? { nil }
    /// What would have gone into the editor, in order.
    private(set) var sent: [String] = []
    func sendFollowUp(
        _ text: String, settings: [String], toSession sessionId: String
    ) async -> FollowUpSender.Outcome {
        sent += settings + [text]
        return .sent
    }
    func markSessionRead(_ sessionId: String) {}
    /// The conversation whose requests the notch would leave out, as last told.
    var focused: String? { focusedByPlace.values.sorted().first }
    private(set) var focusedByPlace: [UUID: String] = [:]
    func setFocusedConversation(_ sessionId: String?, in place: UUID) { focusedByPlace[place] = sessionId }

    func conversation(_ sessionId: String) async -> ConversationView? {
        benchConversations.first { $0.id == sessionId }?.view
    }

    func searchConversations(_ query: String) async -> [ConversationMatch] {
        benchConversations.compactMap { conversation in
            let found = conversation.messages.filter { $0.role != .tool && $0.text.localizedStandardContains(query) }
            guard !found.isEmpty || conversation.view.title.localizedStandardContains(query) else { return nil }
            let excerpt = found.last.flatMap { message -> String? in
                guard let range = message.text.range(of: query, options: [.caseInsensitive, .diacriticInsensitive]) else { return nil }
                let start = message.text.index(range.lowerBound, offsetBy: -30, limitedBy: message.text.startIndex) ?? message.text.startIndex
                return String(message.text[start...].prefix(120)).replacingOccurrences(of: "\n", with: " ")
            }
            return ConversationMatch(conversation: conversation.view, excerpt: excerpt, messages: UInt32(found.count))
        }
    }

    private(set) var marked: [BookmarkView] = []
    func bookmarks() async -> [BookmarkView]? { marked }
    func setBookmark(_ sessionId: String, messageId: String, _ bookmarked: Bool) async -> String? {
        marked.removeAll { $0.sessionId == sessionId && $0.uuid == messageId }
        guard bookmarked, let conversation = benchConversations.first(where: { $0.id == sessionId }),
              let message = conversation.messages.first(where: { $0.id == messageId })
        else { return nil }
        marked.insert(BookmarkView(
            sessionId: sessionId, title: conversation.view.title, uuid: messageId,
            excerpt: String(message.text.prefix(120)), at: message.at, fromClaudeCode: false), at: 0)
        return nil
    }
    func bookmarkPlace(_ sessionId: String, uuid: String) async -> ConversationHit? {
        guard let messages = benchConversations.first(where: { $0.id == sessionId })?.messages,
              let index = messages.firstIndex(where: { $0.id == uuid }) else { return nil }
        return ConversationHit(messageId: uuid, messagesFromEnd: UInt64(messages.count - index))
    }

    func conversationLinks(_ sessionId: String) async -> ConversationLinksView? {
        guard let conversation = benchConversations.first(where: { $0.id == sessionId }) else { return nil }
        let delay = linksOnce.insert(sessionId).inserted ? Self.linksFirst : Self.linksAgain
        let links = conversation.links
        return await core(delay) { links }
    }

    /// The edits of the sample, as the core groups them by file, for `ChatReadingCheck`.
    func conversationChanges(_ sessionId: String) async -> ConversationChangesView? {
        guard let messages = benchConversations.first(where: { $0.id == sessionId })?.messages else { return nil }
        var files: [ChangedFileView] = []
        for (index, message) in messages.enumerated().reversed() where message.added + message.removed > 0 {
            guard let name = message.toolTarget, !files.contains(where: { $0.name == name }) else { continue }
            files.append(ChangedFileView(
                name: name, path: "/nonexistent/\(name)", created: false, label: "Modifié", added: message.added,
                removed: message.removed, time: "17:10", messageId: message.id,
                messagesFromEnd: UInt64(messages.count - index)))
        }
        let added = files.reduce(0) { $0 + $1.added }
        let removed = files.reduce(0) { $0 + $1.removed }
        return ConversationChangesView(
            files: files, added: added, removed: removed, addedLabel: "+\(added)", removedLabel: "−\(removed)", complete: true)
    }

    /// « Agents et tâches », for `ChatTasksCheck`.
    let tasks = BenchTasks()
    var tasksAtWork: [String: TasksAtWorkView] { tasks.atWork }
    func sessionTasks(_ sessionId: String) async -> Result<SessionTasksView, ChatComposeError> {
        await tasks.read(sessionId, delay: tasks.delays[sessionId]) { $0.lists[sessionId] ?? ChatTaskSamples.list([], older: nil) }
    }
    func sessionTaskContent(
        _ sessionId: String, taskId: String, limit: UInt32
    ) async -> Result<SessionTaskContentView, ChatComposeError> {
        await tasks.read("\(sessionId)/\(taskId)", delay: tasks.delays[taskId]) { $0.contents[taskId] }
    }

    func searchConversation(_ sessionId: String, query: String) async -> [ConversationHit] {
        guard let messages = benchConversations.first(where: { $0.id == sessionId })?.messages else { return [] }
        return messages.enumerated().filter { $0.element.role != .tool && $0.element.text.localizedStandardContains(query) }
            .map { ConversationHit(messageId: $0.element.id, messagesFromEnd: UInt64(messages.count - $0.offset)) }
    }

    func composerInfo(_ target: ChatTarget) async -> ChatComposerInfo? {
        if case .session(let id) = target { return id == atWork ? live : ChatToolSamples.info() }
        return ChatToolSamples.info(newSession: true)
    }
    func chatFiles(_ target: ChatTarget, query: String) async -> [WorkspaceFileView] {
        guard query.isEmpty || "rules.ts".hasPrefix(query) else { return [] }
        return [WorkspaceFileView(path: "src/planning/rules.ts", name: "rules.ts", dir: "src/planning")]
    }
    func chatCommands(_ target: ChatTarget, query: String) async -> [SlashCommandView] { [] }
    func composeMessage(_ target: ChatTarget, text: String, mentions: [String], attachments: [String]) async
        -> Result<String, ChatComposeError>
    { .success(text) }
}

/// New strings for each read, as UniFFI makes them: equal values, other storage.
private enum Fresh {
    static func string(_ text: String) -> String { String(decoding: Array(text.utf8), as: UTF8.self) }

    static func message(_ message: ChatMessageView) -> ChatMessageView {
        var copy = message
        copy.id = string(message.id)
        copy.text = string(message.text)
        copy.detail = message.detail.map(string)
        copy.output = message.output.map(string)
        copy.toolName = message.toolName.map(string)
        copy.toolTarget = message.toolTarget.map(string)
        copy.toolMeta = message.toolMeta.map(string)
        copy.diff = message.diff.map { DiffLineView(kind: $0.kind, text: string($0.text), number: $0.number) }
        return copy
    }

    static func conversation(_ conversation: ConversationView) -> ConversationView {
        var copy = conversation
        copy.sessionId = string(conversation.sessionId)
        copy.title = string(conversation.title)
        copy.lastMessage = conversation.lastMessage.map(string)
        return copy
    }
}
