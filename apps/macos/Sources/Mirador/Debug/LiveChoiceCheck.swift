import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_LIVE=1 Mirador --bench-chat-switch <dir>`: the model, the effort and Ultracode
/// picked for a session Mirador runs while Claude works, in the real chat window, offscreen. What
/// reaches the core, in what order, and what the field shows; then a message with pasted lines. Neither
/// the core nor a session starts.
@MainActor
enum LiveChoiceCheck {
    private static let screen = CGRect(x: -30_000, y: -30_000, width: 1512, height: 900)

    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        let model = BenchChatModel(conversations: [BenchConversation.make(index: 41, count: 60)])
        let id = model.benchConversations[0].id
        model.atWork = id
        let main = WindowState()
        let store = main.chat.store
        let windows = ChatWindows(main: main, defaults: nil, screens: { [screen] }) { window in
            let hosting = NSHostingController(rootView: ChatWindowRoot(model: model, window: window))
            hosting.sizingOptions = []
            return hosting
        }
        main.chat.open(.session(id))
        windows.detach()
        wait(1.5)
        guard let controller = windows.controllers.first, let window = controller.window else { return print("Live: no window") }
        let chat = controller.model.selected.chat
        func picture(_ name: String) {
            ChatReadingCheck.capture(window, to: directory.appendingPathComponent("live-\(name).png"))
        }
        func told(_ step: String) {
            let left = store.choices[id].map { "\($0.model ?? "–") \($0.effort ?? "–")" } ?? "nothing"
            print("Live, \(step): asked \(model.liveCalls), left \(left), shown \(store.composerInfo[.session(sessionId: id)]?.currentModel ?? "–") \(store.composerInfo[.session(sessionId: id)]?.currentEffort ?? "–")")
        }
        picture("1-at-work")

        // Two levels crossed with ←: one change, once the picking pauses.
        chat.popup = ChatPopup(kind: .effort)
        wait(0.3)
        for _ in 0..<2 {
            press(code: 123, in: window)
            wait(0.15)
        }
        picture("2-effort")
        wait(1.6)
        told("← ← in the effort")

        // The model, then ↩ on a message at once: it goes after the change.
        chat.popup = ChatPopup(kind: .model, models: model.live.models, selected: 0)
        wait(0.3)
        for _ in 0..<2 { press(code: 125, in: window) }
        press("\r", code: 36, in: window)
        store.drafts[id] = "La suite"
        wait(0.2)
        picture("3-model-picked")
        press("\r", code: 36, in: window)
        wait(2)
        told("the model, then a message")

        // Lines pasted between typed words, from a pasteboard of its own: they go along, told apart.
        if let field = field(in: window.contentView) {
            let pasteboard = NSPasteboard(name: .init("com.elouanb7.mirador.check"))
            defer { pasteboard.releaseGlobally() }
            field.pasteboard = pasteboard
            window.makeFirstResponder(field)
            field.insertText("Regarde :\n", replacementRange: field.selectedRange())
            for text in ["un mot ", "erreur 1\nerreur 2\n"] {
                pasteboard.clearContents()
                pasteboard.setString(text, forType: .string)
                field.paste(nil)
            }
            wait(0.3)
            picture("5-pasted")
            press("\r", code: 36, in: window)
            wait(1)
            print("Live, pasted lines: asked \(model.liveCalls.suffix(1)), pasted \(model.livePasted), kept \(store.pasted[id] ?? [])")
        } else {
            print("Live: no field")
        }

        // A change that fails: said, and nothing left to try again behind the user's back.
        model.liveFailure = "Claude Code n’a pas montré l’écran attendu : le changement n’est pas fait."
        chat.popup = ChatPopup(kind: .effort)
        wait(0.3)
        press(code: 124, in: window)
        wait(1.6)
        told("a change that fails")
        chat.popup = nil
        wait(0.2)
        picture("4-failed")
    }

    private static func field(in view: NSView?) -> ComposerNSTextView? {
        guard let view else { return nil }
        if let field = view as? ComposerNSTextView { return field }
        return view.subviews.lazy.compactMap { field(in: $0) }.first
    }

    private static func press(_ characters: String = "", code: UInt16, in window: NSWindow) {
        WindowsCheck.press(characters, code: code, in: window)
    }

    private static func wait(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }
}
