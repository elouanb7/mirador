import AppKit
import MiradorCore
import Observation
import SwiftUI

/// `MIRADOR_CHECK_TASKS=1 Mirador --bench-chat-switch <dir>`: « Agents et tâches » in the real main
/// window and in a detached one, offscreen, on invented tasks: the list, one opened with a click,
/// back, another conversation, answers that come late, when it reads and when it stops. A line per
/// expectation, « OK » or « FAILED ». Neither the core nor the hooks' socket starts.
@MainActor
enum ChatTasksCheck {
    private static let screen = CGRect(x: -30_000, y: -30_000, width: 1512, height: 900)
    private static var failures = 0

    /// AppKit counts a window off the screens as hidden: here, it is seen when the check says so.
    @MainActor
    @Observable
    fileprivate final class Sight {
        var isSeen = true
        /// The side panel's frame in the window, from its top left.
        @ObservationIgnored var panel = CGRect.zero
        @ObservationIgnored lazy var probe: ChatThreadProbe = {
            let probe = ChatThreadProbe { _, _ in }
            probe.frame = { [weak self] name, frame in if name == "links" { self?.panel = frame } }
            return probe
        }()
    }

    private struct Seen<Content: View>: View {
        let sight: Sight
        @ViewBuilder let content: Content

        var body: some View {
            content
                .environment(\.chatIsSeen, sight.isSeen)
                .environment(\.chatThreadProbe, sight.probe)
        }
    }

    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        CheckActivation.pretend()
        checkOutputEnd()
        let model = BenchChatModel(conversations: [
            BenchConversation.make(index: 41, count: 200), BenchConversation.make(index: 42, count: 60),
        ])
        fill(model.tasks, session: model.benchConversations[0].id)
        mainWindow(model, to: directory)
        fill(model.tasks, session: model.benchConversations[0].id)
        detachedWindow(model, to: directory)
        print(failures == 0 ? "Tasks: every expectation met" : "Tasks: \(failures) FAILED")
    }

    /// The samples, with enough ended ones for the list to scroll.
    private static func fill(_ tasks: BenchTasks, session: String) {
        typealias Samples = ChatTaskSamples
        let older = (1...30).map { n in
            Samples.task("z\(n)", .command, "Tâche terminée \(n)", detail: "make step-\(n)", .done, "Terminé",
                         time: "Terminé hier, en \(n) s", lasted: "\(n) s")
        }
        tasks.lists = [session: Samples.list(Samples.items + older)]
        tasks.atWork = [session: Samples.atWork]
        tasks.contents = [
            "a1": Samples.content(of: Samples.agent, messages: Samples.agentMessages(now: WindowSample.now)),
            "b1": Samples.content(
                of: Samples.server, command: "npm run dev -- --port 4100", output: lines(1...80),
                note: "Seule la fin de la sortie est affichée."),
            "b2": Samples.content(of: Samples.failed, command: Samples.testCommand, output: Samples.testOutput),
        ]
        tasks.delays = [:]
        tasks.reads = []
    }

    private static func lines(_ range: ClosedRange<Int>) -> String {
        range.map { "ligne \($0)" }.joined(separator: "\n")
    }

    // MARK: The main window

    private static func mainWindow(_ model: BenchChatModel, to directory: URL) {
        let (first, second) = (model.benchConversations[0].id, model.benchConversations[1].id)
        let bench = model.tasks
        let state = WindowState()
        let chat = state.chat
        let tasks = chat.tasks
        let sight = Sight()
        // The user's choice in this (unbundled) binary's preferences, as it was.
        let linksWereOpen = chat.showsLinksPanel
        defer { if chat.showsLinksPanel != linksWereOpen { chat.toggleLinksPanel() } }
        if linksWereOpen { chat.toggleLinksPanel() }
        let window = MainWindowController.makeWindow(
            rootView: Seen(sight: sight) { MainWindowView(model: model, state: state) })
        window.setContentSize(NSSize(width: 1440, height: 900))
        window.setFrameOrigin(screen.origin)
        window.orderFrontRegardless()
        window.setFrameOrigin(screen.origin)
        defer { window.orderOut(nil) }
        func picture(_ name: String) {
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("tasks-\(name).png"))
        }
        func click(_ x: CGFloat, _ y: CGFloat) {
            LinearCheck.click(CGPoint(x: sight.panel.minX + x, y: sight.panel.minY + y), in: window)
        }
        wait(1)

        chat.open(.session(first))
        wait(1.2)
        expect("folded: read once, for the button", tasks.hasSome && bench.reads == [first], "\(bench.reads)")
        picture("1-folded")
        wait(3.5)
        expect("folded: not read again", bench.reads.count == 1, "\(bench.reads.count) reads")

        chat.toggleTasksPanel()
        wait(1)
        expect("the list shows", tasks.list?.items.count == ChatTaskSamples.items.count + 30 && sight.panel.width > 299,
               "\(tasks.list?.items.count ?? 0) rows, \(Int(sight.panel.width)) pt")
        picture("2-list")
        var before = bench.reads.count
        let drawing = mainThreadTime { wait(9.3) }
        expect("the list is read every 3 s", bench.reads.count - before == 3, "\(bench.reads.count - before) in 9.3 s")
        print("  the main thread works \(Int(drawing * 1000)) ms in these 9.3 s, nothing changing")

        // Scrolled, then one opened and back: where it was.
        scroll(-240, at: CGPoint(x: sight.panel.midX, y: sight.panel.midY), in: window)
        wait(0.3)
        let offset = tasks.listOffset
        expect("the list scrolls", offset > 100, "\(Int(offset)) pt")
        click(60, sight.panel.height / 2)
        wait(0.8)
        let openedBelow = tasks.openedId
        click(22, 26)
        wait(0.8)
        let back = scrollView(at: CGPoint(x: sight.panel.midX, y: sight.panel.midY), in: window)?.contentView.bounds.minY ?? -1
        expect("one opened, then back: the list where it was", openedBelow != nil && tasks.openedId == nil && abs(back - offset) < 2,
               "\(openedBelow ?? "nothing opened"), \(Int(offset)) → \(Int(back)) pt")
        scroll(600, at: CGPoint(x: sight.panel.midX, y: sight.panel.midY), in: window)
        wait(0.3)

        // The first row: the agent at work.
        let listWidth = sight.panel.width
        click(80, 93)
        wait(1)
        expect("a click opens the agent", tasks.openedId == "a1" && tasks.messages.count == 6, tasks.openedId ?? "nothing opened")
        expect("wider for its conversation", sight.panel.width > listWidth + 100, "\(Int(listWidth)) → \(Int(sight.panel.width)) pt")
        picture("3-agent")
        // It ends: what it wrote last is there, then nothing more is read.
        var ended = ChatTaskSamples.agent
        (ended.state, ended.stateLabel, ended.timeLabel, ended.activity) = (.done, "Terminé", "Terminé à l’instant, en 5 min", nil)
        let messages = bench.contents["a1"]?.messages ?? []
        let last = ChatMessageView(id: "agent-7", role: .assistant, text: "Terminé : deux routes à protéger.", detail: nil, at: WindowSample.now)
        bench.contents["a1"] = ChatTaskSamples.content(of: ended, messages: messages)
        wait(3.2)
        bench.contents["a1"] = ChatTaskSamples.content(of: ended, messages: messages + [last])
        wait(3.4)
        expect("ended: a last read brings its last words", tasks.messages.last?.id == "agent-7" && !tasks.isAtWork, "\(tasks.messages.count) messages")
        before = bench.reads.count
        wait(4)
        expect("ended: not read any more", bench.reads.count == before, "\(bench.reads.count - before) more")
        picture("4-agent-ended")

        // A command: its end stays in sight, unless scrolled up.
        click(22, 26)
        wait(0.8)
        expect("back to the list", tasks.openedId == nil && tasks.list != nil)
        tasks.open(ChatTaskSamples.server)
        wait(1)
        let output = CGPoint(x: sight.panel.midX, y: sight.panel.maxY - 80)
        func place() -> (top: CGFloat, left: CGFloat) {
            guard let view = scrollView(at: output, in: window), let document = view.documentView else { return (-1, -1) }
            return (view.contentView.bounds.minY, document.frame.height - view.contentView.bounds.maxY)
        }
        expect("an output opens at its end", place().top > 0 && place().left < 2, "\(Int(place().left)) pt under")
        bench.contents["b1"]?.output = lines(21...100)
        wait(3.4)
        expect("more lines: still at its end", tasks.output.hasSuffix("ligne 100") && place().left < 2, "\(Int(place().left)) pt under")
        picture("5-output")
        scroll(300, at: output, in: window)
        wait(0.3)
        let read = place().top
        bench.contents["b1"]?.output = lines(41...120)
        wait(3.4)
        expect("scrolled up: more lines do not move it",
               tasks.output.hasPrefix("ligne 1\n") && tasks.output.hasSuffix("ligne 120") && abs(place().top - read) < 1,
               "\(Int(read)) → \(Int(place().top)) pt")

        // Another conversation while a slow answer is on its way.
        click(22, 26)
        wait(0.6)
        bench.delays["b2"] = 1500
        tasks.open(ChatTaskSamples.failed)
        wait(0.4)
        chat.select(.session(second))
        wait(0.3)
        expect("another conversation: its list", tasks.isOpen && tasks.openedId == nil && tasks.task == nil && tasks.sessionId == second)
        wait(2)
        expect("the late answer is dropped", !tasks.hasContent && tasks.output.isEmpty && tasks.list?.items.isEmpty == true)
        picture("6-other-conversation")
        bench.delays[first] = 1500
        chat.select(.session(first))
        wait(0.3)
        chat.select(.session(second))
        wait(2)
        expect("a late list is dropped", tasks.list?.items.isEmpty == true, "\(tasks.list?.items.count ?? -1) rows")
        bench.delays = [:]
        chat.select(.session(first))
        wait(1)

        // Hidden, then seen again.
        sight.isSeen = false
        wait(0.2)
        before = bench.reads.count
        wait(4)
        expect("window hidden: not read", bench.reads.count == before, "\(bench.reads.count - before) reads")
        sight.isSeen = true
        wait(0.6)
        expect("seen again: read at once", bench.reads.count == before + 1, "\(bench.reads.count - before) reads")
        // What the core says is at work changes: read before the 3 s are over.
        bench.atWork[first]?.total = 3
        wait(0.6)
        expect("the core tells of a change: read at once", bench.reads.count == before + 2, "\(bench.reads.count - before) reads")

        // One panel at a time.
        chat.toggleChangesPanel()
        wait(0.5)
        expect("« Modifications » takes its place", chat.isChangesPanelOpen && !tasks.isOpen)
        chat.toggleTasksPanel()
        wait(0.5)
        expect("it takes the place of « Modifications »", !chat.isChangesPanelOpen && tasks.isOpen)
        chat.toggleLinksPanel()
        wait(0.5)
        expect("« Images et liens » takes its place", chat.showsLinksPanel && !tasks.isOpen)
        chat.toggleTasksPanel()
        wait(0.8)

        // Closed with its button, from an opened one.
        tasks.open(ChatTaskSamples.server)
        wait(0.8)
        click(sight.panel.width - 28, 26)
        wait(0.6)
        expect("its close button closes it", !tasks.isOpen && tasks.openedId == nil)
        before = bench.reads.count
        wait(4)
        expect("closed: not read any more", bench.reads.count == before, "\(bench.reads.count - before) reads")
        expect("never two reads at once", bench.mostAtOnce == 1, "\(bench.mostAtOnce)")

        // The smallest window: one of them covers the thread, a click beside it closes.
        window.setContentSize(MainWindowController.minimumSize)
        chat.toggleTasksPanel()
        wait(0.8)
        picture("7-small-list")
        tasks.open(ChatTaskSamples.agent)
        wait(0.8)
        picture("8-small-agent")
        LinearCheck.click(CGPoint(x: 380, y: 300), in: window)
        wait(0.6)
        expect("covering the thread, a click beside it closes it", !tasks.isOpen)
        // The thread, narrowed and widened at its end: its lazy stack is left blank now and then,
        // with « Images et liens » too. Told, not expected: the panel is not what does it.
        var moves = 0, blanks = 0
        func move(_ change: () -> Void) {
            change()
            wait(0.7)
            moves += 1
            if isThreadBlank(in: window) {
                blanks += 1
                picture("9-blank-\(blanks)")
            }
        }
        for _ in 0..<6 {
            window.setContentSize(NSSize(width: 1440, height: 900))
            wait(0.4)
            window.setContentSize(MainWindowController.minimumSize)
            move { chat.toggleTasksPanel() }
            move { tasks.open(ChatTaskSamples.agent) }
            move { tasks.backToList() }
            move { chat.toggleTasksPanel() }
        }
        print("  the thread left blank by a change of width: \(blanks) times of \(moves)")
        chat.close()
        wait(0.5)
        before = bench.reads.count
        wait(3.5)
        expect("the chat closed: not read", bench.reads.count == before, "\(bench.reads.count - before) reads")
    }

    // MARK: A conversation in a window of its own

    private static func detachedWindow(_ model: BenchChatModel, to directory: URL) {
        let bench = model.tasks
        let main = WindowState()
        let sight = Sight()
        let windows = ChatWindows(main: main, defaults: nil, screens: { [screen] }) { window in
            let hosting = NSHostingController(rootView: Seen(sight: sight) { ChatWindowRoot(model: model, window: window) })
            hosting.sizingOptions = []
            return hosting
        }
        main.chat.open(.session(model.benchConversations[0].id))
        windows.detach()
        wait(1.5)
        guard let controller = windows.controllers.first, let window = controller.window else {
            return expect("a detached window", false)
        }
        let chat = controller.model.selected.chat
        func picture(_ name: String) {
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("tasks-window-\(name).png"))
        }
        chat.toggleTasksPanel()
        wait(1)
        expect("detached: the list shows", chat.tasks.list?.items.isEmpty == false)
        expect("detached: the main window's stays folded", !main.chat.tasks.isOpen)
        picture("1-list")
        chat.tasks.open(ChatTaskSamples.agent)
        wait(1)
        expect("detached: the agent's conversation", chat.tasks.messages.count == 6)
        picture("2-agent")
        chat.tasks.backToList()
        chat.tasks.open(ChatTaskSamples.failed)
        wait(1)
        expect("detached: the output", chat.tasks.output == ChatTaskSamples.testOutput)
        picture("3-failed")
        window.setContentSize(NSSize(width: 900, height: 700))
        wait(0.8)
        picture("4-beside")
        chat.toggleTasksPanel()
        wait(0.4)
        let before = bench.reads.count
        wait(3.5)
        expect("detached, closed: not read any more", bench.reads.count == before, "\(bench.reads.count - before) reads")
        controller.closeForGood()
    }

    // MARK: The end of an output

    private static func checkOutputEnd() {
        func check(_ name: String, _ shown: String, _ read: String, _ joined: String) {
            let result = TaskOutputEnd.joined(shown, read)
            expect("output, \(name)", result == joined, result.debugDescription)
        }
        check("the first read", "", "a\nb", "a\nb")
        check("lines added", "a\nb", "a\nb\nc", "a\nb\nc")
        check("the last line written further", "a\nb", "b…\nc", "b…\nc")
        check("the window slid", "a\nb\nc", "b\nc\nd", "a\nb\nc\nd")
        check("slid, the last line written further", "a\nb\nc", "b\nc more\nd", "a\nb\nc more\nd")
        check("nothing in common", "a\nb", "x\ny", "x\ny")
    }

    // MARK: Tools

    private static func expect(_ name: String, _ isMet: Bool, _ found: String = "") {
        if !isMet { failures += 1 }
        print("\(isMet ? "OK    " : "FAILED") \(name)\(found.isEmpty ? "" : " (\(found))")")
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }

    /// The processor time the main thread takes, in seconds.
    private static func mainThreadTime(_ work: () -> Void) -> Double {
        let start = clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID)
        work()
        return Double(clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) - start) / 1_000_000_000
    }

    /// Nothing drawn in the thread of the smallest window, at its left, under the pinned request.
    private static func isThreadBlank(in window: NSWindow) -> Bool {
        guard let image = ChatReadingCheck.image(of: window) else { return false }
        let bitmap = NSBitmapImageRep(cgImage: image)
        let scale = CGFloat(image.width) / window.frame.width
        var tones: Set<Int> = []
        for y in stride(from: 200, to: window.frame.height - 200, by: 3) {
            for x in stride(from: CGFloat(345), to: 435, by: 3) {
                let color = bitmap.colorAt(x: Int(x * scale), y: Int(y * scale))
                tones.insert(Int((color?.brightnessComponent ?? 0) * 40))
            }
        }
        return tones.count < 4
    }

    /// The scroll view under a point, from the top left of the window.
    private static func scrollView(at point: CGPoint, in window: NSWindow) -> NSScrollView? {
        guard let content = window.contentView else { return nil }
        let y = content.isFlipped ? point.y : content.bounds.height - point.y
        var view = content.hitTest(content.convert(NSPoint(x: point.x, y: y), to: content.superview))
        while let current = view, !(current is NSScrollView) { view = current.superview }
        return view as? NSScrollView
    }

    /// Two fingers on the trackpad, sent to that view alone: `points` up (negative: down).
    private static func scroll(_ points: Int, at point: CGPoint, in window: NSWindow) {
        guard let view = scrollView(at: point, in: window) else { return print("  nothing to scroll there") }
        let steps = abs(points) / 10
        for index in 0...(steps + 1) {
            let delta = index == 0 || index > steps ? 0 : Int32(points.signum() * 10)
            guard let event = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0)
            else { continue }
            event.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
            event.setIntegerValueField(.scrollWheelEventScrollPhase, value: index == 0 ? 1 : index > steps ? 4 : 2)
            if let ns = NSEvent(cgEvent: event) { view.scrollWheel(with: ns) }
            wait(0.016)
        }
    }
}

/// The agents and tasks the check serves, and what was read of them.
@MainActor
@Observable
final class BenchTasks {
    var atWork: [String: TasksAtWorkView] = [:]
    @ObservationIgnored var lists: [String: SessionTasksView] = [:]
    @ObservationIgnored var contents: [String: SessionTaskContentView] = [:]
    /// Milliseconds a read takes, by session (its list) or by task.
    @ObservationIgnored var delays: [String: Int] = [:]
    /// The session, or « session/task », in order.
    @ObservationIgnored var reads: [String] = []
    @ObservationIgnored private(set) var mostAtOnce = 0
    @ObservationIgnored private var atOnce = 0

    /// As the core: an answer that comes whatever became of who asked, of when it was asked.
    func read<T>(_ name: String, delay: Int?, _ answer: (BenchTasks) -> T?) async -> Result<T, ChatComposeError> {
        reads.append(name)
        atOnce += 1
        mostAtOnce = max(mostAtOnce, atOnce)
        let answer = answer(self)
        await withCheckedContinuation { continuation in
            DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(delay ?? 3)) { continuation.resume() }
        }
        atOnce -= 1
        return answer.map(Result.success) ?? .failure(ChatComposeError(message: "Cette tâche n’est plus dans la session."))
    }
}
