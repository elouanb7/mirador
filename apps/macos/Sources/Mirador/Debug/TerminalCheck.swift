import AppKit
import MiradorCore
import SwiftTerm
import SwiftUI

/// `MIRADOR_CHECK_TERMINAL=1 Mirador --bench-chat-switch <dir>`: « Terminal » under a
/// conversation, in the real windows, offscreen, with a real shell (`zsh -f`, in a temporary
/// folder): ⌃⌥T, the keys of a French keyboard, Échap, the past drawn again without answering
/// its questions twice, a second tab, the narrow window. `MIRADOR_CHECK_DARK=1`: in dark.
/// Neither the core nor the hooks' socket starts.
@MainActor
enum TerminalCheck {
    static func run(to directory: URL) throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        let isDark = ProcessInfo.processInfo.environment["MIRADOR_CHECK_DARK"] == "1"
        app.appearance = NSAppearance(named: isDark ? .darkAqua : .aqua)
        let suffix = isDark ? "dark" : "light"
        let model = BenchChatModel(conversations: [
            BenchConversation.make(index: 41, count: 60), BenchConversation.make(index: 42, count: 20),
        ])
        let id = model.benchConversations[0].id
        let state = WindowState()
        let height = model.terminals.height
        defer { model.terminals.height = height }
        model.terminals.height = 260
        let window = MainWindowController.makeWindow(rootView: MainWindowView(model: model, state: state), as: CheckWindow.self)
        show(window, size: NSSize(width: 1440, height: 900))
        defer { window.orderOut(nil) }
        state.chat.open(.session(id))
        wait(1.5)

        func say(_ what: String, _ isRight: Bool, _ detail: String = "") {
            print("\(isRight ? "ok  " : "WRONG") \(what)\(detail.isEmpty ? "" : " (\(detail))")")
        }
        func picture(_ name: String, _ window: NSWindow) {
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("terminal-\(name)-\(suffix).png"))
        }
        func front() -> SampleShell? { model.terminals.front(of: id).flatMap { model.shells[$0.id] } }

        press("t", code: 17, [.control, .option], in: window)
        wait(1.2)
        say("⌃⌥T opens a shell", front()?.text.isEmpty == false, "\(model.terminals.lists[id]?.count ?? 0) terminal")
        say("it takes the keyboard", window.firstResponder is ShellScreen, "\(window.firstResponder.map { String(describing: Swift.type(of: $0)) } ?? "none")")
        if !(window.firstResponder is ShellScreen), let screen = model.terminals.screens.allObjects.first {
            window.makeFirstResponder(screen)
        }

        // This window is out of sight, where the view would stop drawing.
        model.terminals.screens.allObjects.forEach { $0.suspendsRenderingWhenNotVisible = false }

        // ⌥ gives { and | on a French keyboard: they reach the shell as they are.
        front()?.typed = []
        press("{", code: 23, .option, in: window)
        press("|", code: 37, [.option, .shift], in: window)
        press("~", code: 45, .option, in: window)
        wait(0.3)
        say("⌥ writes { | ~", front()?.typed == Array("{|~".utf8), "\(front()?.typed ?? [])")
        press("\u{3}", code: 8, .control, in: window)
        wait(0.5)
        type("printf '\\033[6n'; for i in 0 1 2 3 4 5 6 7; do printf \"\\033[3${i}mcouleur $i \\033[9${i}mvive\\033[0m  \"; done; echo\r", in: window)
        wait(0.8)
        front()?.typed = []
        press("\u{1b}", code: 53, [], in: window)
        wait(0.3)
        say("Échap goes to the shell", front()?.typed == [27] && state.chat.isOpen, "\(front()?.typed ?? [])")
        type("\u{3}", in: window)
        wait(0.5)
        type("sleep 30\r", in: window)
        model.commands[model.terminals.front(of: id)?.id ?? ""] = "sleep 30"
        wait(3.4)
        picture("open", window)

        press("t", code: 17, [.control, .option], in: window)
        wait(0.5)
        say("⌃⌥T folds it", !model.terminals.opened.contains(id) && !(window.firstResponder is ShellScreen))
        picture("folded", window)
        front()?.typed = []
        press("t", code: 17, [.control, .option], in: window)
        wait(0.8)
        say("the past asks nothing again", front()?.typed == [], "\(front()?.typed ?? [])")
        say("the past is drawn again", model.terminals.screens.allObjects.contains { $0.shownText.contains("couleur 7") })
        Task { await model.openTerminal(for: id) }
        wait(1)
        say("a second terminal", model.terminals.lists[id]?.count == 2)
        picture("two", window)
        window.setContentSize(NSSize(width: 1000, height: 620))
        wait(0.6)
        let rows = front()?.size.map { "\($0.rows) × \($0.cols)" } ?? "none"
        say("the shell knows the view's size", (front()?.size?.cols ?? 0) > 20, rows)
        picture("small", window)
        state.chat.open(.session(model.benchConversations[1].id))
        wait(0.8)
        say("another conversation has none", !(window.firstResponder is ShellScreen))

        // A detached, narrow window.
        let store = ChatWindows(main: state, defaults: nil, screens: { [CGRect(x: -30_000, y: -30_000, width: 1512, height: 900)] }) { window in
            let hosting = NSHostingController(rootView: ChatWindowRoot(model: model, window: window))
            hosting.sizingOptions = []
            return hosting
        }
        state.chat.open(.session(id))
        wait(0.6)
        store.detach()
        wait(1.2)
        if let detached = store.controllers.first?.window { picture("narrow", detached) }
        model.shells.values.forEach { $0.stop() }
    }

    private static func show(_ window: NSWindow, size: NSSize) {
        window.setContentSize(size)
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        window.makeKeyAndOrderFront(nil)
        window.orderFrontRegardless()
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        wait(1)
    }

    private static func type(_ text: String, in window: NSWindow) {
        for character in text { press(String(character), code: character == "\r" ? 36 : 0, character == "\u{3}" ? .control : [], in: window) }
    }

    private static func press(_ characters: String, code: UInt16, _ modifiers: NSEvent.ModifierFlags, in window: NSWindow) {
        let bare = characters == "\u{3}" ? "c" : characters
        guard let event = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers,
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            characters: characters, charactersIgnoringModifiers: bare, isARepeat: false, keyCode: code)
        else { return }
        NSApplication.shared.sendEvent(event)
    }

    private static func wait(_ seconds: Double) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }
}

/// `zsh -f` in a pseudo-terminal of this process, in place of the core's.
final class SampleShell: ShellLine, LocalProcessDelegate, @unchecked Sendable {
    let id: String
    private var process: LocalProcess!
    private var bytes: [UInt8] = []
    private let onOutput: @MainActor (String) -> Void
    /// What the view sent.
    var typed: [UInt8] = []
    private(set) var size: (rows: Int, cols: Int)?

    @MainActor
    init(id: String, onOutput: @escaping @MainActor (String) -> Void) {
        self.id = id
        self.onOutput = onOutput
        process = LocalProcess(delegate: self, dispatchQueue: .main)
        process.startProcess(
            executable: "/bin/zsh", args: ["-f", "-i"],
            environment: ["TERM=xterm-256color", "PATH=/usr/bin:/bin", "PS1=~/code/portail %% ", "HOME=\(NSTemporaryDirectory())"])
    }

    var text: String { String(decoding: bytes, as: UTF8.self) }

    func output(from: UInt64?) -> TerminalOutput? {
        TerminalOutput(bytes: Data(bytes[Int(from ?? 0)...]), next: UInt64(bytes.count), startsOver: false)
    }

    func write(_ bytes: [UInt8]) {
        typed += bytes
        process.send(data: bytes[...])
    }

    func resize(rows: Int, cols: Int) {
        size = (rows, cols)
        var size = getWindowSize()
        _ = process.updateWindowSize(&size)
    }

    func stop() { process.terminate() }

    func processTerminated(_ source: LocalProcess, exitCode: Int32?) {}

    func dataReceived(slice: ArraySlice<UInt8>) {
        bytes += slice
        MainActor.assumeIsolated { onOutput(id) }
    }

    func getWindowSize() -> winsize {
        winsize(ws_row: UInt16(size?.rows ?? 16), ws_col: UInt16(size?.cols ?? 100), ws_xpixel: 0, ws_ypixel: 0)
    }
}

extension BenchChatModel: TerminalModel {
    func readTerminals(of sessionId: String) async {
        terminals.lists[sessionId] = terminals.lists[sessionId]?.map { terminal in
            var terminal = terminal
            terminal.command = commands[terminal.id]
            return terminal
        }
    }

    func openTerminal(for sessionId: String) async {
        let id = "shell-\(shells.count)"
        shells[id] = SampleShell(id: id) { [weak self] in self?.terminals.draw($0) }
        terminals.lists[sessionId, default: []].append(
            SessionTerminalView(id: id, folder: NSHomeDirectory() + "/code/portail", command: nil, isRunning: true))
        pickTerminal(id, of: sessionId)
    }

    func closeTerminal(_ id: String, of sessionId: String) async {
        shells.removeValue(forKey: id)?.stop()
        terminals.lists[sessionId]?.removeAll { $0.id == id }
    }

    func line(to id: String) -> (any ShellLine)? { shells[id] }
}
