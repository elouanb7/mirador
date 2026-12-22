import AppKit
import MiradorCore
import SwiftUI

/// `MIRADOR_CHECK_KEYS=1 Mirador --bench-chat-switch <dir>`: « Clés API » in a real window far from
/// the screens, with made-up keys: « Compte par défaut » changed, a model found in a long OpenRouter
/// list, added, then taken away; then the models of a launch, too many to show at once. Says what
/// each step gives and takes its picture. Neither the core nor OpenRouter is called.
@MainActor
enum KeysCheck {
    static func run(to directory: URL) {
        NSApplication.shared.setActivationPolicy(.accessory)
        if let dark = ProcessInfo.processInfo.environment["MIRADOR_CHECK_DARK"] {
            NSApplication.shared.appearance = NSAppearance(named: dark == "0" ? .aqua : .darkAqua)
        }
        CheckActivation.pretend()
        let state = KeysCheckState()
        let window = makeWindow(KeysCheckTab(state: state))
        func picture(_ name: String, of shown: NSWindow? = nil) {
            ChatReadingCheck.capture(shown ?? window, to: directory.appendingPathComponent("keys-\(name).png"))
        }
        let lists = { NSApplication.shared.windows.filter { $0 !== window && $0.isVisible && $0.parent === window } }
        LinearCheck.wait(1)
        LinearCheck.click(CGPoint(x: 400, y: 40), in: window)
        picture("1-tab")

        guard let account = state.frames["account"], let models = state.frames["models"] else {
            return print("Rows not found")
        }
        let edge = window.frame.width - 24 - 16
        LinearCheck.click(CGPoint(x: edge - 40, y: account.midY), in: window)
        LinearCheck.wait(0.6)
        print("Click on « Compte par défaut »: \(lists().count) list open")
        if let list = lists().first {
            picture("2-account", of: list)
            LinearCheck.type("\u{F701}", in: list, keyCode: 125)
            LinearCheck.type("\r", in: list, keyCode: 36)
            LinearCheck.wait(0.5)
        }
        print("↓ ↩: account \(state.settings.sessionAccount ?? "subscription"), \(lists().count) list open")

        LinearCheck.click(CGPoint(x: edge - 40, y: models.minY + 30), in: window)
        LinearCheck.wait(0.2)
        if let list = lists().first { picture("3-reading", of: list) }
        let start = Date()
        while !state.hasAnswered, Date().timeIntervalSince(start) < 3 { LinearCheck.wait(0.01) }
        let answered = Date()
        LinearCheck.wait(0.01)
        print("The list drawn in \(Int(Date().timeIntervalSince(answered) * 1000)) ms, \(state.listed.count) models")
        LinearCheck.wait(0.5)
        if let list = lists().first {
            print("List: \(Int(list.frame.width)) × \(Int(list.frame.height))")
            picture("4-list", of: list)
            for character in "mistral 7" { LinearCheck.type(String(character), in: list) }
            LinearCheck.wait(0.4)
            picture("5-found", of: list)
            LinearCheck.type("\r", in: list, keyCode: 36)
            LinearCheck.wait(0.5)
        }
        print("« mistral 7 », ↩: \(state.settings.openrouterModels.map(\.id)), \(lists().count) list open")
        picture("6-added")
        window.orderOut(nil)

        // The models of a launch: the one picked in sight, though far down the list.
        let models30 = ChatToolSamples.accountModels + (1...24).map {
            ChatModelOption(
                alias: "maker/model-\($0)", label: "Modèle \($0)", detail: "", account: "openrouter",
                section: "API · OpenRouter, facturé au token", billed: true)
        }
        var info = ChatToolSamples.info(newSession: true)
        info.launchModels = models30
        let tools = ChatComposerTools(
            info: info, choice: ChatSessionChoice(model: "maker/model-20", effort: nil, ultracode: nil, account: "openrouter"),
            choiceRoute: .launch)
        let popup = ChatPopup(kind: .model, models: models30, selected: models30.firstIndex { $0.alias == "maker/model-20" } ?? 0)
        let list = makeWindow(
            Color.clear.overlay(alignment: .bottomLeading) {
                Color.clear.frame(height: 0).overlay(alignment: .bottomLeading) {
                    ChatPopupList(popup: popup, tools: tools, actions: ChatComposerActions())
                }
                .padding(24)
            })
        LinearCheck.wait(0.8)
        picture("7-models", of: list)
        print("Button: « \(tools.modelTitle) »")
        list.orderOut(nil)
    }

    private static func makeWindow(_ content: some View) -> NSWindow {
        let frame = CGRect(x: -30_000, y: -30_000, width: 860, height: 980)
        let window = CheckWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentViewController = NSHostingController(rootView: content.background(Palette.paper))
        window.setFrame(frame, display: true)
        window.orderFrontRegardless()
        return window
    }
}

@MainActor
@Observable
private final class KeysCheckState {
    var settings: SettingsView = {
        var settings = SampleSettingsModel.settings()
        settings.openrouterModels = [SettingsSamples.openRouter.choices[1].model]
        return settings
    }()
    var hasAnswered = false
    @ObservationIgnored var frames: [String: CGRect] = [:]

    /// As many as OpenRouter lists.
    let listed: [OpenRouterChoice] = (1...430).map { index in
        let maker = ["Anthropic", "Google", "Mistral", "OpenAI", "Qwen", "xAI"][(index - 1) * 6 / 430]
        return OpenRouterChoice(
            model: OpenRouterModelView(id: "\(maker.lowercased())/model-\(index)", name: "Modèle \(index)", context: 200_000),
            maker: maker, priceLabel: "2 $ / 10 $")
    }
}

private struct KeysCheckTab: View {
    let state: KeysCheckState

    var body: some View {
        VStack(alignment: .leading, spacing: 24) {
            SettingsPanel {
                SessionAccountRow(
                    keys: SettingsSamples.payingKeys.filter { $0.runsSessions && $0.saved }, settings: state.settings
                ) { state.settings = $0 }
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { state.frames["account"] = $0 }
                OpenRouterModelsRow(settings: state.settings, limit: 12) {
                    try? await Task.sleep(for: .milliseconds(700))
                    state.hasAnswered = true
                    return OpenRouterList(choices: state.listed)
                } onChange: { state.settings = $0 }
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { state.frames["models"] = $0 }
            }
            Spacer(minLength: 0)
        }
        .padding(24)
    }
}
