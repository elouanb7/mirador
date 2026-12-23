import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_FLICKER=1 Mirador --bench-chat-switch <dir>`: the chat's moves as the screen shows
/// them, filmed about a hundred times a second from another thread while the main one draws: the side
/// panels opening and closing, the window changing size, a conversation coming in, the chat closing;
/// over the main window, then in a detached one. A line per move, « OK » or « FAILED »: the thread must
/// never lose its words on the way, nor darken at once. The pictures of a move that fails are kept in
/// `<dir>/<move>` (of all of them with `MIRADOR_FLICKER_PICTURES=1`), named by their milliseconds.
/// `MIRADOR_CHECK_FLICKER=links,resize`: those moves alone; `many`: a panel opened and closed 48 times
/// at all widths, for what only goes wrong now and then. Far from the screens: nothing is seen.
@MainActor
enum ChatFlickerCheck {
    private static let origin = NSPoint(x: -30_000, y: -30_000)
    private static var asked: [String] = []
    private static var directory = URL(fileURLWithPath: "/")
    private static var failures = 0
    /// The thread's frame in its window, from the top left.
    private static var thread = CGRect.zero

    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        // White on black: a word's brightness tells how much of it shows.
        NSApplication.shared.appearance = NSAppearance(named: .darkAqua)
        Self.directory = directory
        asked = (ProcessInfo.processInfo.environment["MIRADOR_CHECK_FLICKER"] ?? "1").split(separator: ",").map(String.init)
        // The last ones are not among the conversations read ahead: opened, they are read.
        let sizes = [300, 40, 120, 80, 60, 50, 60, 50, 60, 50, 60, 200, 60]
        let model = BenchChatModel(conversations: sizes.enumerated().map { BenchConversation.make(index: $0, count: $1) })
        for conversation in model.benchConversations {
            model.tasks.lists[conversation.id] = ChatTaskSamples.list(ChatTaskSamples.items)
        }
        model.tasks.contents["a1"] = ChatTaskSamples.content(
            of: ChatTaskSamples.agent, messages: ChatTaskSamples.agentMessages(now: WindowSample.now))
        if wants("detached") { detachedWindow(model) }
        if asked == ["1"] || asked.contains(where: { !$0.hasPrefix("detached") && $0 != "many" }) { mainWindow(model) }
        if wants("many") { manyChanges(model) }
        print(failures == 0 ? "Flicker: every move is clean" : "Flicker: \(failures) FAILED")
    }

    private static func wants(_ name: String) -> Bool {
        asked == ["1"] || asked.contains { name.hasPrefix($0) || $0.hasPrefix(name) }
    }

    private static func probe() -> ChatThreadProbe {
        let probe = ChatThreadProbe { _, _ in }
        probe.frame = { name, frame in if name == "thread" { thread = frame } }
        return probe
    }

    private static func makeWindow(_ model: BenchChatModel, _ state: WindowState) -> NSWindow {
        let window = CheckWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1440, height: 900),
            styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        let hosting = NSHostingController(
            rootView: MainWindowView(model: model, state: state).environment(\.chatThreadProbe, probe()))
        hosting.sizingOptions = []
        hosting.sceneBridgingOptions = [.toolbars, .title]
        window.contentViewController = hosting
        window.titlebarAppearsTransparent = true
        window.toolbarStyle = .unified
        window.setFrame(NSRect(origin: origin, size: NSSize(width: 1440, height: 900)), display: true)
        window.orderFrontRegardless()
        return window
    }

    // MARK: Over the main window

    private static func mainWindow(_ model: BenchChatModel) {
        let state = WindowState()
        let chat = state.chat
        let linksWereOpen = chat.showsLinksPanel
        defer { if chat.showsLinksPanel != linksWereOpen { chat.toggleLinksPanel() } }
        let window = makeWindow(model, state)
        func size(_ width: CGFloat) {
            window.setFrame(NSRect(origin: origin, size: NSSize(width: width, height: 900)), display: true)
        }
        defer { window.orderOut(nil) }
        wait(0.8)

        let ids = model.benchConversations.map(\.id)
        if chat.showsLinksPanel { chat.toggleLinksPanel() }
        chat.open(.session(ids[1]))
        wait(2)

        panels("wide", chat, in: window)
        film("resize-narrower", in: window) { for step in 1...30 { size(1440 - CGFloat(step) * 12); wait(0.012) } }
        panels("narrow", chat, in: window)
        // Up in the conversation, as when reading (the wheel does nothing off the screens).
        for step in 1...3 {
            film("request-above-\(step)", in: window) { chat.goToPrompt(-1) }
        }
        film("links-open-reading", in: window) { chat.toggleLinksPanel() }
        film("links-close-reading", in: window) { chat.toggleLinksPanel() }
        film("resize-wider-reading", in: window) { for step in 1...30 { size(1080 + CGFloat(step) * 12); wait(0.012) } }
        film("switch", in: window) { chat.select(.session(ids[2])) }
        film("switch-back", in: window) { chat.select(.session(ids[1])) }
        model.firstDelay = 60
        film("switch-read", in: window) { chat.select(.session(ids[11])) }
        model.firstDelay = 700
        film("switch-read-long", for: 1.4, in: window, mayCover: true) { chat.select(.session(ids[12])) }
        model.firstDelay = 0
        chat.toggleLinksPanel()
        wait(0.6)
        film("switch-with-links", in: window) { chat.select(.session(ids[3])) }
        film("close", in: window, leaves: true) { chat.close() }
    }

    /// The thread's lazy stack lost its rows once in a few changes of width: many of them, at its end
    /// and higher up, in windows of every width; and the way up to the request above.
    private static func manyChanges(_ model: BenchChatModel) {
        let state = WindowState()
        let chat = state.chat
        let window = makeWindow(model, state)
        defer { window.orderOut(nil) }
        let linksWereOpen = chat.showsLinksPanel
        defer { if chat.showsLinksPanel != linksWereOpen { chat.toggleLinksPanel() } }
        if linksWereOpen { chat.toggleLinksPanel() }
        wait(0.5)
        chat.open(.session(model.benchConversations[1].id))
        wait(1.5)
        var trouble: [String] = []
        var moves = 0
        func check(_ name: String, for seconds: Double, _ change: () -> Void) {
            let (ink, film) = shot(in: window, for: seconds, change)
            // Mission Control resizes the picture of every window, those off the screens too.
            guard film.isSteady, let first = ink.first, let last = ink.last else { return }
            moves += 1
            let least = max(first.words, last.words) * 0.2
            let isLost = last.words < least
            guard isLost || ink.contains(where: { $0.words < least }) else { return }
            trouble.append("\(isLost ? "stays blank" : "blinks") \(name)")
            film.write(to: directory.appendingPathComponent("many-\(moves)"))
        }
        for round in 0..<12 {
            window.setFrame(NSRect(origin: origin, size: NSSize(width: 1440 - CGFloat(round % 6) * 72, height: 900)), display: true)
            chat.select(.session(model.benchConversations[1 + round % 4].id))
            wait(0.4)
            let isHigher = round % 3 == 2
            if isHigher { check("on the way up", for: 0.4) { chat.goToPrompt(-1) } }
            for _ in 0..<4 {
                check(isHigher ? "higher up" : "at its end", for: 0.3) { chat.toggleLinksPanel() }
            }
        }
        let told = Dictionary(grouping: trouble, by: \.self).map { "\($0) \($1.count) times" }.sorted()
        expect("many changes of width", trouble.isEmpty, (["\(moves) moves"] + told).joined(separator: ", "))
    }

    // MARK: In its own window

    private static func detachedWindow(_ model: BenchChatModel) {
        let main = WindowState()
        let windows = ChatWindows(main: main, defaults: nil, screens: { [CGRect(origin: origin, size: CGSize(width: 1512, height: 900))] }) { window in
            let hosting = NSHostingController(
                rootView: ChatWindowRoot(model: model, window: window).environment(\.chatThreadProbe, probe()))
            hosting.sizingOptions = []
            return hosting
        }
        main.chat.open(.session(model.benchConversations[1].id))
        windows.detach()
        wait(2)
        guard let controller = windows.controllers.first, let window = controller.window else {
            return expect("detached window", false, "not made")
        }
        defer { controller.closeForGood() }
        let chat = controller.model.selected.chat
        for (place, width) in [("small", 480.0), ("middle", 760.0), ("large", 1160.0)] {
            window.setFrame(NSRect(origin: origin, size: NSSize(width: width, height: 760)), display: true)
            wait(0.5)
            // Over the thread where there is no room beside it: then it is covered, not lost.
            panels("detached-\(place)", chat, in: window, mayCover: place != "large")
        }
        film("detached-resize", in: window) {
            for step in 1...30 {
                window.setFrame(NSRect(origin: origin, size: NSSize(width: 1160 - CGFloat(step) * 20, height: 760)), display: true)
                wait(0.012)
            }
        }
    }

    // MARK: The moves

    private static func panels(_ place: String, _ chat: ChatState, in window: NSWindow, mayCover: Bool = false) {
        let prefix = place.hasPrefix("detached") ? "\(place)-" : ""
        let suffix = prefix.isEmpty ? "-\(place)" : ""
        film("\(prefix)links-open\(suffix)", in: window, mayCover: mayCover) { chat.toggleLinksPanel() }
        film("\(prefix)links-close\(suffix)", in: window, mayCover: mayCover) { chat.toggleLinksPanel() }
        film("\(prefix)changes-open\(suffix)", in: window, mayCover: mayCover) { chat.toggleChangesPanel() }
        film("\(prefix)changes-to-links\(suffix)", in: window, mayCover: mayCover) { chat.toggleLinksPanel() }
        film("\(prefix)links-to-tasks\(suffix)", in: window, mayCover: mayCover) { chat.toggleTasksPanel() }
        film("\(prefix)tasks-open-one\(suffix)", in: window, mayCover: mayCover) { chat.tasks.open(ChatTaskSamples.agent) }
        film("\(prefix)tasks-back\(suffix)", in: window, mayCover: mayCover) { chat.tasks.backToList() }
        film("\(prefix)tasks-close\(suffix)", in: window, mayCover: mayCover) { chat.toggleTasksPanel() }
        if chat.showsLinksPanel { chat.closeSidePanels(); wait(0.3) }
    }

    /// `mayCover`: something may come over the thread; `leaves`: the thread goes, but not at once.
    private static func film(
        _ name: String, for seconds: Double = 0.45, in window: NSWindow, mayCover: Bool = false, leaves: Bool = false,
        _ change: () -> Void
    ) {
        guard asked == ["1"] || asked.contains(where: { name.hasPrefix($0) }) else {
            change()
            return wait(0.3)
        }
        let (ink, film) = shot(in: window, for: seconds, change)
        guard let first = ink.first, let last = ink.last, ink.count > 10 else {
            return expect(name, false, "\(ink.count) pictures")
        }
        var trouble: String?
        if leaves {
            // One picture to the next: a fade, never a fall.
            let fall = zip(ink, ink.dropFirst()).map { ($0.1.ms, $0.0.bright - $0.1.bright) }.max { $0.1 < $1.1 }!
            if fall.1 > first.bright * 0.35 { trouble = "falls by \(Int(fall.1 / first.bright * 100)) % at \(fall.0) ms" }
        } else if !mayCover {
            let least = min(first.words, last.words) * 0.35
            let lost = ink.filter { $0.words < least }
            if last.words < 0.5 { trouble = "nothing left at the end" }
            if let from = lost.first?.ms, let to = lost.last?.ms { trouble = "the words are gone from \(from) to \(to) ms" }
        }
        expect(name, trouble == nil, trouble ?? "\(ink.count) pictures")
        if trouble != nil || ProcessInfo.processInfo.environment["MIRADOR_FLICKER_PICTURES"] == "1" {
            film.write(to: directory.appendingPathComponent(name))
        }
        wait(0.2)
    }

    /// The move, filmed, and what is written in the part of the thread there at both ends (without its
    /// scroll bar, nor the request pinned at its top).
    private static func shot(
        in window: NSWindow, for seconds: Double, _ change: () -> Void
    ) -> (ink: [(ms: Int, words: Double, bright: Double)], film: Film) {
        let before = thread
        let film = Film(window: UInt32(window.windowNumber))
        film.start()
        wait(0.05)
        film.mark()
        change()
        wait(seconds)
        film.stop()
        var area = before.intersection(thread).insetBy(dx: 16, dy: 0)
        area = CGRect(x: area.minX, y: area.minY + 64, width: area.width, height: max(0, area.height - 80))
        return (film.ink(in: area), film)
    }

    private static func expect(_ name: String, _ isMet: Bool, _ detail: String) {
        if !isMet { failures += 1 }
        print("\(isMet ? "OK    " : "FAILED") \(name): \(detail)")
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}

/// Pictures of a window as fast as they come, from a thread of its own.
private final class Film: @unchecked Sendable {
    private typealias Create = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
    private let window: UInt32
    private let lock = NSLock()
    private var frames: [(at: Double, image: CGImage)] = []
    private var isRunning = true
    private var origin = ProcessInfo.processInfo.systemUptime
    private let done = DispatchSemaphore(value: 0)

    init(window: UInt32) { self.window = window }

    func start() {
        Thread.detachNewThread { [self] in
            defer { done.signal() }
            guard let symbol = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage") else { return }
            let create = unsafeBitCast(symbol, to: Create.self)
            while lock.withLock({ isRunning }) {
                let at = ProcessInfo.processInfo.systemUptime
                // The window alone, without its shadow, a pixel a point.
                if let image = create(.null, 8, window, 1 | 16)?.takeRetainedValue() {
                    lock.withLock { frames.append((at, image)) }
                }
                let left = 0.008 - (ProcessInfo.processInfo.systemUptime - at)
                if left > 0 { Thread.sleep(forTimeInterval: left) }
            }
        }
    }

    /// The move starts now: its pictures are named from here.
    func mark() { origin = ProcessInfo.processInfo.systemUptime }

    func stop() {
        lock.withLock { isRunning = false }
        done.wait()
    }

    /// The window kept its size.
    var isSteady: Bool {
        frames.allSatisfy { $0.image.width == frames[0].image.width && $0.image.height == frames[0].image.height }
    }

    private func milliseconds(_ at: Double) -> Int { Int(((at - origin) * 1000).rounded()) }

    /// For each picture, how much is written in `area` (the share of the pixels that contrast with
    /// the one before them, in %) and its brightest point.
    func ink(in area: CGRect) -> [(ms: Int, words: Double, bright: Double)] {
        frames.compactMap { frame in
            guard let part = frame.image.cropping(to: area.integral), part.width > 20, part.height > 20 else { return nil }
            var pixels = [UInt8](repeating: 0, count: part.width * part.height)
            guard let context = CGContext(
                data: &pixels, width: part.width, height: part.height, bitsPerComponent: 8, bytesPerRow: part.width,
                space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
            else { return nil }
            context.draw(part, in: CGRect(x: 0, y: 0, width: part.width, height: part.height))
            // One row in four: enough to tell a page of words from an empty one.
            var (marks, seen, bright) = (0, 0, UInt8(0))
            for row in stride(from: 0, to: part.height, by: 4) {
                var before = pixels[row * part.width]
                for index in (row * part.width)..<((row + 1) * part.width) {
                    let pixel = pixels[index]
                    if (pixel > before ? pixel - before : before - pixel) > 40 { marks += 1 }
                    if pixel > bright { bright = pixel }
                    before = pixel
                }
                seen += part.width
            }
            return (milliseconds(frame.at), Double(marks) / Double(seen) * 100, Double(bright))
        }
    }

    func write(to directory: URL) {
        try? FileManager.default.removeItem(at: directory)
        try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        for frame in frames {
            let ms = milliseconds(frame.at)
            let name = (ms < 0 ? "-" : "") + String(format: "%04d.png", abs(ms))
            try? NSBitmapImageRep(cgImage: frame.image).representation(using: .png, properties: [:])?
                .write(to: directory.appendingPathComponent(name))
        }
    }
}
