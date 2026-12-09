import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_BENCH_MOTION=1 Mirador --bench-chat-switch <dir>`: where the chat's parts stand
/// before and after its moves, in the real window offscreen (transparent, never seen): from one
/// conversation to another, « Images et liens » opening and closing. The header must not move;
/// the thread gives the panel its width. (A picture of the window taken while it moves shows
/// the state before: the moves themselves are not drawn here.) Writes `chat-motion.txt` into
/// `<dir>`.
@MainActor
enum ChatMotionBench {
    static func run(_ conversations: [BenchConversation], to directory: URL) throws {
        NSApplication.shared.setActivationPolicy(.accessory)
        let model = BenchChatModel(conversations: conversations)
        let state = WindowState()
        let probe = ChatThreadProbe { _, _ in }
        var frames: [String: CGRect] = [:]
        probe.frame = { name, frame in frames[name] = frame }
        let root = MainWindowView(model: model, state: state)
            .environment(\.chatThreadProbe, probe)
        let window = MainWindowController.makeWindow(rootView: root)
        window.setContentSize(NSSize(width: 1440, height: 900))
        // Never seen: transparent, letting the clicks through (macOS brings it back on a screen).
        window.alphaValue = 0
        window.ignoresMouseEvents = true
        window.hasShadow = false
        window.collectionBehavior.insert([.transient, .ignoresCycle])
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        window.orderFrontRegardless()
        defer { window.orderOut(nil) }
        // The panel's state is a preference: as it was, at the end.
        let linksWereOpen = state.chat.isLinksPanelOpen
        defer { if state.chat.isLinksPanelOpen != linksWereOpen { state.chat.toggleLinksPanel() } }
        wait(1)

        var report = ""
        func line(_ text: String) {
            print(text)
            report += text + "\n"
        }
        line("Mirador — the chat's moves (\(Date().formatted(.iso8601)))")
        line("Window 1440 × 900, transparent · reduce motion: \(NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)")
        line("")

        let ids = conversations.map(\.id)
        if state.chat.isLinksPanelOpen { state.chat.toggleLinksPanel() }
        state.chat.open(.session(ids[1]))
        // Read ahead, as in the switch bench.
        let deadline = Date().addingTimeInterval(12)
        while Date() < deadline, !state.chat.uncached(Array(ids.prefix(6))).isEmpty { wait(0.2) }
        wait(1.5)

        func move(_ name: String, _ change: () -> Void) {
            let before = frames
            change()
            wait(0.6)
            line("\(name):")
            for key in ["header", "thread", "links"] {
                let old = before[key].map(describe) ?? "–"
                let new = frames[key].map(describe) ?? "–"
                line("  \(key): \(old) → \(new)")
            }
        }

        move("switch") { state.chat.select(.session(ids[2])) }
        wait(0.6)
        move("links-open") { state.chat.toggleLinksPanel() }
        wait(0.6)
        move("links-close") { state.chat.toggleLinksPanel() }
        wait(0.6)
        // With the panel open: switching keeps it, the thread beside it.
        state.chat.toggleLinksPanel()
        wait(0.8)
        move("switch-with-links") { state.chat.select(.session(ids[3])) }

        let url = directory.appendingPathComponent("chat-motion.txt")
        try report.write(to: url, atomically: true, encoding: .utf8)
        print("Wrote \(url.path)")
    }

    private static func describe(_ frame: CGRect) -> String {
        String(format: "x %.0f y %.0f w %.0f h %.0f", frame.minX, frame.minY, frame.width, frame.height)
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}
