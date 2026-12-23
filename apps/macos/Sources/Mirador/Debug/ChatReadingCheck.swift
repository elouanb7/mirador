import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_READING=1 Mirador --bench-chat-switch <dir>`: the chat's reading tools in the
/// real window, offscreen: the request pinned while its answer scrolls, ⌥⌘↑ and ⌥⌘↓, ⌘F over
/// the whole conversation, « Vue concentrée », a change opened from « Modifications ». Presses
/// the keys as the keyboard does and takes a picture after each step. Neither the core nor the
/// hooks' socket starts.
@MainActor
enum ChatReadingCheck {
    static func run(to directory: URL) throws {
        NSApplication.shared.setActivationPolicy(.accessory)
        let conversation = BenchConversation.make(index: 41, count: 420)
        let model = BenchChatModel(conversations: [conversation])
        let state = WindowState()
        let chat = state.chat
        let keptFocusView = chat.isFocusView
        defer { chat.isFocusView = keptFocusView }
        chat.isFocusView = false
        let window = MainWindowController.makeWindow(rootView: MainWindowView(model: model, state: state), as: CheckWindow.self)
        window.setContentSize(NSSize(width: 1440, height: 900))
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        window.orderFrontRegardless()
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        defer { window.orderOut(nil) }
        wait(1)

        func picture(_ name: String) {
            capture(window, to: directory.appendingPathComponent("reading-\(name).png"))
        }

        chat.open(.session(conversation.id))
        wait(1.5)
        picture("1-opened")
        press(.up, [.command, .option], in: window)
        wait(0.8)
        press(.up, [.command, .option], in: window)
        wait(0.8)
        print("⌥⌘↑: step \(chat.promptStep.map { "\($0.delta)" } ?? "not received")")
        picture("2-two-requests-up")
        scroll(-260, in: window)
        wait(0.5)
        picture("3-pinned")
        press(.down, [.command, .option], in: window)
        wait(0.8)
        picture("4-one-request-down")

        press(.letterF, .command, in: window)
        wait(0.4)
        print("⌘F: search \(chat.find == nil ? "not open" : "open")")
        if chat.find == nil { chat.openFind() }
        chat.find?.query = "scope"
        wait(1.2)
        picture("5-search")
        let read = chat.messages.count
        if let oldest = chat.find?.hits.first {
            // As « Résultat suivant » from the latest: around the end, to the first one.
            chat.find?.current = oldest.messageId
            chat.jump(to: oldest.messageId, messagesFromEnd: oldest.messagesFromEnd)
        }
        wait(3)
        print("Search: \(chat.find?.hits.count ?? 0) results; messages read \(read) → \(chat.messages.count)")
        picture("6-oldest-result")
        press(.escape, [], in: window)
        wait(0.4)
        print("Échap: search \(chat.find == nil ? "closed" : "still open"), chat \(chat.isOpen ? "open" : "closed")")

        chat.focusComposer()
        wait(0.4)
        WindowsCheck.typeAt(in: window, chat: chat, name: "Main window")
        picture("6-at")
        chat.popup = nil
        chat.store.drafts[conversation.id] = nil
        wait(0.3)

        press(.letterF, [.control, .option], in: window)
        wait(0.6)
        print("⌃⌥F: focus view \(chat.isFocusView ? "on" : "off")")
        picture("7-focus-view")
        chat.isFocusView = false
        wait(0.4)

        chat.toggleChangesPanel()
        wait(0.6)
        if let file = chat.changes[conversation.id]?.files.last {
            chat.jump(to: file.messageId, messagesFromEnd: file.messagesFromEnd, opensTool: true)
            wait(2)
            print("Change: \(file.name), message \(file.messageId)")
        }
        picture("8-change-opened")
    }

    enum Press: UInt16 {
        case letterF = 3
        case escape = 53
        case down = 125
        case up = 126

        var characters: String {
            switch self {
            case .letterF: "f"
            case .escape: "\u{1b}"
            case .down: "\u{f701}"
            case .up: "\u{f700}"
            }
        }
    }

    static func press(_ key: Press, _ modifiers: NSEvent.ModifierFlags, in window: NSWindow) {
        let arrows: NSEvent.ModifierFlags = key == .up || key == .down ? [.function, .numericPad] : []
        guard let event = NSEvent.keyEvent(
            with: .keyDown, location: .zero, modifierFlags: modifiers.union(arrows),
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            characters: key.characters, charactersIgnoringModifiers: key.characters, isARepeat: false,
            keyCode: key.rawValue)
        else { return }
        NSApplication.shared.sendEvent(event)
    }

    /// Two fingers on the trackpad over the thread, `points` up (negative: down).
    private static func scroll(_ points: Int, in window: NSWindow) {
        guard let content = window.contentView else { return }
        var view = content.hitTest(NSPoint(x: content.bounds.midX, y: content.bounds.midY))
        while let current = view, !(current is NSScrollView) { view = current.superview }
        guard let scrollView = view as? NSScrollView else { return print("No thread to scroll") }
        let steps = abs(points) / 10
        for index in 0...(steps + 1) {
            let delta = index == 0 || index > steps ? 0 : Int32(points.signum() * 10)
            guard let event = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 1, wheel1: delta, wheel2: 0, wheel3: 0)
            else { continue }
            event.setIntegerValueField(.scrollWheelEventIsContinuous, value: 1)
            event.setIntegerValueField(.scrollWheelEventScrollPhase, value: index == 0 ? 1 : index > steps ? 4 : 2)
            if let ns = NSEvent(cgEvent: event) { scrollView.scrollWheel(with: ns) }
            wait(0.016)
        }
    }

    /// The window as the screen composes it, its shadow left out; used by `WindowsCheck` too.
    static func capture(_ window: NSWindow, to url: URL) {
        guard let image = image(of: window) else { return print("\(url.lastPathComponent): no capture") }
        try? NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])?.write(to: url)
    }

    static func image(of window: NSWindow) -> CGImage? {
        typealias Create = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
        guard let symbol = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage") else { return nil }
        return unsafeBitCast(symbol, to: Create.self)(.null, 8, UInt32(window.windowNumber), 1)?.takeRetainedValue()
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}
