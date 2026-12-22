import AppKit
import MiradorCore
import SwiftUI

/// Renders the main window's views to PNG files (`Mirador --render-window-previews <dir>`),
/// in light and dark, with sample data. ImageRenderer draws neither the source list nor the
/// toolbar, so each page sits in a replica of the window: the sidebar rows in a panel, the
/// toolbar items in a row.
enum WindowPreviews {
    enum Failure: Error {
        case render(String)
        case encode(String)
    }

    @MainActor
    static func render(to directory: URL) throws {
        let data = WindowSample()
        // The real window, offscreen: only on demand, since it creates a window.
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_REAL_WINDOW"] == "1" {
            checkRealWindow(data: data)
        }
        if ProcessInfo.processInfo.environment["MIRADOR_CHECK_LANGUAGE"] == "1" {
            LanguageSwitchCheck.run()
            return
        }
        for scheme in [ColorScheme.light, .dark] {
            let suffix = scheme == .dark ? "dark" : "light"

            try write("window-overview-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble") {
                    OverviewView(
                        pending: data.snapshot.pending,
                        pendingLabel: data.snapshot.pendingLabel,
                        workspaces: data.workspaces,
                        sessions: data.snapshot.sessions,
                        now: WindowSample.now,
                        onRequest: { _, _ in },
                        onOpenWorkspace: { _ in },
                        onDetect: {}
                    )
                    .pageBody
                }
            }

            // A version on its way, found, downloading then downloaded: the notice above « Forfait
            // Claude », Mirador's icon as the bundle carries it. « Plus tard »: only the dot on
            // « Réglages » stays.
            Self.useRepositoryIcon()
            for (name, phase, postponed) in [
                ("available", AppUpdater.Phase.available("0.3.2"), false),
                ("downloading", .downloading("0.3.2", progress: 0.42), false), ("ready", .ready("0.3.2"), false),
                ("postponed", .ready("0.3.2"), true),
            ] {
                AppUpdater.shared.showForPreview(phase)
                if postponed { AppUpdater.shared.postpone() }
                try write("window-update-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                    WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble") {
                        OverviewView(
                            pending: data.snapshot.pending,
                            pendingLabel: data.snapshot.pendingLabel,
                            workspaces: data.workspaces,
                            sessions: data.snapshot.sessions,
                            now: WindowSample.now,
                            onRequest: { _, _ in },
                            onOpenWorkspace: { _ in },
                            onDetect: {}
                        )
                        .pageBody
                    }
                }
            }
            AppUpdater.shared.showForPreview(.idle)

            // « Verre : Barres seulement »: opaque graphite panels.
            if var solid = SampleSettingsModel.plain.settings {
                solid.glassContent = false
                ThemeState.shared.apply(settings: solid, light: nil, dark: nil)
                try write("window-overview-solid-\(suffix).png", scheme: scheme, to: directory) {
                    WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble") {
                        OverviewView(
                            pending: data.snapshot.pending,
                            pendingLabel: data.snapshot.pendingLabel,
                            workspaces: data.workspaces,
                            sessions: data.snapshot.sessions,
                            now: WindowSample.now,
                            onRequest: { _, _ in },
                            onOpenWorkspace: { _ in },
                            onDetect: {}
                        )
                        .pageBody
                    }
                }
                solid.glassContent = true
                ThemeState.shared.apply(settings: solid, light: nil, dark: nil)
            }

            let portal = data.workspaces[0]
            try write("window-workspace-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, selection: .workspace(portal.id), title: portal.name, height: 1120) {
                    WorkspacePage(
                        workspace: portal,
                        requests: data.requests(inWorkspace: portal.id),
                        sessions: data.sessions(inWorkspace: portal.id),
                        workspaces: data.workspaces,
                        now: WindowSample.now,
                        onRequest: { _, _ in },
                        onOpenSession: { _ in },
                        onNewSession: {}
                    )
                    .pageBody
                }
            }

            // The first setup, with this Mac's editors.
            try write("window-setup-\(suffix).png", scheme: scheme, to: directory) {
                SetupSheet(
                    settings: Self.setupSettings,
                    loadEditors: { [] },
                    onDone: { _ in },
                    onConnect: { _ in },
                    previewEditors: Self.sampleEditors
                )
            }

            // The « équivalent API » popover of a session's tokens.
            if let tokens = data.sessions(inWorkspace: portal.id).compactMap(\.tokens).first {
                try write("window-token-cost-\(suffix).png", scheme: scheme, to: directory) {
                    TokenCostDetail(tokens: tokens)
                        .background(Palette.card)
                }
            }

            let quiet = data.workspaces[5]
            try write("window-workspace-empty-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, selection: .workspace(quiet.id), title: quiet.name) {
                    WorkspacePage(
                        workspace: quiet,
                        requests: [],
                        sessions: [],
                        workspaces: data.workspaces,
                        now: WindowSample.now,
                        onRequest: { _, _ in },
                        onOpenSession: { _ in },
                        onNewSession: {}
                    )
                    .pageBody
                }
            }

            try renderSettings(data: data, scheme: scheme, suffix: suffix, to: directory)

            // What the settings change: violet signal, Autoriser in ink, two cards in the notch.
            let themed = SampleSettingsModel.themed
            // The same violet for the accent: buttons, « En cours », switches.
            if let settings = themed.settings {
                ThemeState.shared.apply(
                    settings: settings, light: WindowSample.violetLight, dark: WindowSample.violetDark,
                    accentLight: WindowSample.violetLight, accentDark: WindowSample.violetDark)
            }
            try write("window-settings-themed-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, selection: .settings, title: "Réglages", height: 800) {
                    SettingsPage(
                        model: themed,
                        workspaces: [],
                        onValidate: { _ in },
                        onIgnore: { _ in },
                        onRestore: { _ in },
                        onDetect: {},
                        preview: SettingsPreviewState(tab: .general)
                    )
                    .pageBody
                }
            }
            try write("window-overview-themed-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble") {
                    OverviewView(
                        pending: data.snapshot.pending,
                        pendingLabel: data.snapshot.pendingLabel,
                        workspaces: data.workspaces,
                        sessions: data.snapshot.sessions,
                        now: WindowSample.now,
                        onRequest: { _, _ in },
                        onOpenWorkspace: { _ in },
                        onDetect: {}
                    )
                    .pageBody
                }
            }
            try write("window-notch-themed-\(suffix).png", scheme: scheme, to: directory) {
                NotchView(
                    pendingLabel: "3 demandes",
                    requests: [WindowSample.permission, WindowSample.question, WindowSample.notice],
                    runningCount: 2,
                    geometry: NotchGeometry(hardwareNotchWidth: 185, notchHeight: 32),
                    isExpanded: true,
                    onAction: { _ in }
                )
                .padding(.horizontal, 48)
                .padding(.bottom, 48)
                .frame(width: 680, alignment: .top)
                .background(Palette.desktop)
            }
            if let settings = SampleSettingsModel.plain.settings {
                ThemeState.shared.apply(settings: settings, light: nil, dark: nil, accentLight: nil, accentDark: nil)
            }

            try write("window-overview-calm-\(suffix).png", scheme: scheme, to: directory) {
                let calm = data.workspaces.map { workspace -> WorkspaceView in
                    var copy = workspace
                    if copy.state == .waiting {
                        copy.state = .running
                        copy.stateLabel = "En cours"
                        copy.waitingCount = 0
                        copy.runningCount = 1
                    }
                    return copy
                }
                let snapshot = CoreSnapshot(pending: [], sessions: data.snapshot.sessions, pendingLabel: "Aucune demande", runningCount: 4)
                return WindowReplica(data: data, snapshot: snapshot, workspaces: calm, selection: .overview, title: "Vue d’ensemble", height: 640) {
                    OverviewView(
                        pending: [],
                        pendingLabel: "Aucune demande",
                        workspaces: calm,
                        sessions: data.snapshot.sessions,
                        now: WindowSample.now,
                        onRequest: { _, _ in },
                        onOpenWorkspace: { _ in },
                        onDetect: {}
                    )
                    .pageBody
                }
            }

            // « Ponctuelle »: a one-off session in Sessions (its mark beside the title), the
            // « Ponctuelle ▾ » menu on the strip of « Non classé ».
            try write("window-overview-oneoff-\(suffix).png", scheme: scheme, to: directory) {
                let sessions = data.snapshot.sessions.filter { $0.workspaceId == nil || $0.workspaceId == 8 }
                let snapshot = CoreSnapshot(pending: [], sessions: sessions, pendingLabel: "Aucune demande", runningCount: 1)
                return WindowReplica(data: data, snapshot: snapshot, selection: .overview, title: "Vue d’ensemble", height: 980) {
                    OverviewView(
                        pending: [],
                        pendingLabel: "Aucune demande",
                        workspaces: data.workspaces,
                        sessions: sessions,
                        now: WindowSample.now,
                        onRequest: { _, _ in },
                        onOpenWorkspace: { _ in },
                        onDetect: {}
                    )
                    .pageBody
                }
            }

            try write("window-commandbar-\(suffix).png", scheme: scheme, to: directory) {
                CommandBarSheet(data: data)
            }

            try write("window-components-\(suffix).png", scheme: scheme, to: directory) {
                ComponentSheet(data: data)
            }

            try renderEditorWindows(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderTaskProgressPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderRecapPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderWrapUpPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderIsolationPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderPermissionModePreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderReviewPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderPublishPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderLinear(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderLinearLaunchPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderChat(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderTimelinePreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderChatToolsPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderDictationPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderSurfacesPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderQuestionPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderStatePreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderDetachedPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderSessionNamingPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderContinuePreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderAccentPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderEditorPromptPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderTerminalDialogPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderTagPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderCodexPreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
            try renderTaskQueuePreviews(data: data, scheme: scheme, suffix: suffix, to: directory)
        }
    }

    // MARK: - Real window

    /// Builds the real window with sample data, offscreen, and prints what ImageRenderer cannot
    /// show: the toolbar items SwiftUI bridged, and where the command bar's panel will hang.
    /// (No picture: neither `cacheDisplay` nor `CALayer.render` draws SwiftUI's content.)
    @MainActor
    private static func checkRealWindow(data: WindowSample) {
        NSApplication.shared.setActivationPolicy(.accessory)
        let state = WindowState()
        let window = MainWindowController.makeWindow(rootView: MainWindowView(model: SampleModel(data: data), state: state))
        window.setFrameOrigin(NSPoint(x: -30_000, y: -30_000))
        window.orderFrontRegardless()
        RunLoop.main.run(until: Date().addingTimeInterval(1))
        let items = window.toolbar?.items.map(\.itemIdentifier.rawValue) ?? []
        print("Toolbar items (\(items.count)): \(items)")
        checkChat(window: window, state: state)
        window.orderOut(nil)
        checkAddRules()
        checkNotch()
        checkIsland()
    }

    /// The real notch's panel on a made-up screen: its shadow never reaches the panel's edge
    /// (it would be cut straight there), open, after an answer and while it closes; and it
    /// closes by itself after the last answer.
    @MainActor
    private static func checkNotch() {
        func wait(_ seconds: Double) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }
        func snapshot(_ pending: [RequestView]) -> CoreSnapshot {
            CoreSnapshot(pending: pending, sessions: [], pendingLabel: "\(pending.count) demandes", runningCount: 3)
        }
        let directory = ProcessInfo.processInfo.environment["MIRADOR_CHECK_NOTCH_DIR"].map { URL(fileURLWithPath: $0) }
        let model = AppModel()
        let notch = NotchController(
            model: model,
            sample: .init(
                frame: NSRect(x: -30_000, y: -30_000, width: 1512, height: 982), pointer: NSPoint(x: -30_000, y: -30_000)))
        notch.closeDelay = .seconds(1)
        var step = 0
        func look(_ name: String) {
            step += 1
            guard let image = capture(notch.window) else { return print("Notch, \(name): no capture") }
            let edge = edgeOpacity(of: image)
            print("Notch, \(name): panel \(Int(notch.window.frame.width)) × \(Int(notch.window.frame.height)), open: \(notch.isExpanded), darkest at the sides \(edge.sides), at the bottom \(edge.bottom)")
            if let directory {
                try? NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])?
                    .write(to: directory.appendingPathComponent(String(format: "notch-%02d.png", step)))
            }
        }
        model.showSample(snapshot([WindowSample.permission, WindowSample.question]))
        wait(0.5)
        notch.handle(.expand)
        for moment in [0.08, 0.08, 0.1, 0.2] { wait(moment); look("opening") }
        wait(0.6)
        look("open")
        model.showSample(snapshot([WindowSample.permission]))
        for moment in [0.08, 0.1, 0.4] { wait(moment); look("one answered") }
        wait(1.5)
        look("one left to answer")
        model.showSample(snapshot([]))
        for moment in [0.08, 0.1, 0.4] { wait(moment); look("all answered") }
        wait(0.55)
        for _ in 0..<6 { look("closing"); wait(0.06) }
        wait(0.8)
        look("closed")
        notch.window.orderOut(nil)
    }

    /// The same panel on a made-up screen with an island (the 2026 OLED MacBook Pro's, as its
    /// owners measured it): unseen at rest, its signs clear of macOS's island even widened, and
    /// opened by a pointer that macOS's island keeps for itself.
    @MainActor
    private static func checkIsland() {
        func wait(_ seconds: Double) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }
        func say(_ name: String, _ isRight: Bool, _ detail: String = "") {
            print("Island, \(name): \(isRight ? "ok" : "WRONG") \(detail)")
        }
        func snapshot(_ pending: [RequestView]) -> CoreSnapshot {
            CoreSnapshot(pending: pending, sessions: [], pendingLabel: "\(pending.count) demandes", runningCount: 3)
        }
        let screens: [(CGFloat, CGFloat, Bool)] = [
            (59, 40, true), (70, 47.5, true), (35, 24, true),
            (185, 32, false), (110, 19, false), (220, 38, false), (0, 24, false),
        ]
        for (width, height, isIsland) in screens {
            let geometry = NotchGeometry(hardwareNotchWidth: width, notchHeight: height)
            say("\(width) × \(height)", geometry.isIsland == isIsland, "top \(geometry.islandTop), clear \(geometry.clearWidth)")
        }

        let screen = NSRect(x: -30_000, y: -30_000, width: 1512, height: 993)
        let onIsland = NSPoint(x: screen.midX, y: screen.maxY - 22)
        let away = NSPoint(x: screen.midX + 600, y: screen.midY)
        let model = AppModel()
        let notch = NotchController(
            model: model,
            sample: .init(frame: screen, geometry: .init(hardwareNotchWidth: 59, notchHeight: 40), pointer: away))
        notch.closeDelay = .milliseconds(500)
        notch.hoverDelay = .milliseconds(100)
        let directory = ProcessInfo.processInfo.environment["MIRADOR_CHECK_NOTCH_DIR"].map { URL(fileURLWithPath: $0) }
        /// What the panel draws, from the middle of the screen and its top edge; `lit`: only what
        /// is not black.
        func drawn(_ name: String, lit: Bool = false) -> [CGRect] {
            guard let image = capture(notch.window) else { return [] }
            let bitmap = NSBitmapImageRep(cgImage: image)
            if let directory {
                try? bitmap.representation(using: .png, properties: [:])?
                    .write(to: directory.appendingPathComponent("island-\(name).png"))
            }
            var halves: [CGRect] = [.null, .null]
            for y in 0..<image.height {
                for x in 0..<image.width {
                    guard let color = bitmap.colorAt(x: x, y: y), color.alphaComponent > 0.02 else { continue }
                    if lit, max(color.redComponent, color.greenComponent, color.blueComponent) < 0.15 { continue }
                    let place = CGRect(x: CGFloat(x) - CGFloat(image.width) / 2, y: CGFloat(y), width: 1, height: 1)
                    halves[place.midX < 0 ? 0 : 1] = halves[place.midX < 0 ? 0 : 1].union(place)
                }
            }
            return halves
        }

        model.showSample(snapshot([]))
        wait(0.6)
        let rest = drawn("rest").reduce(CGRect.null) { $0.union($1) }
        say("at rest, under macOS's", CGRect(x: -30, y: 6, width: 60, height: 33).contains(rest), "\(rest)")

        notch.movePointer(to: onIsland)
        wait(0.8)
        say("opens under the pointer", notch.isExpanded)
        notch.movePointer(to: NSPoint(x: screen.midX, y: screen.maxY))
        wait(0.6)
        say("stays open at the very edge", notch.isExpanded)
        let open = drawn("open-empty").reduce(CGRect.null) { $0.union($1) }
        say("the panel holds the shadow", open.width > 600, "\(open)")
        notch.movePointer(to: away)
        wait(1)
        say("closes when the pointer leaves", !notch.isExpanded)

        notch.openOnHover = false
        notch.movePointer(to: onIsland)
        wait(0.6)
        say("« Ouvrir au survol » off: stays closed", !notch.isExpanded)
        notch.movePointer(to: onIsland, clicks: true)
        wait(0.6)
        say("opens on a click", notch.isExpanded)
        notch.movePointer(to: away)
        wait(1)
        notch.openOnHover = true

        model.showSample(snapshot([WindowSample.permission, WindowSample.question]))
        wait(0.8)
        let signs = drawn("signal", lit: true)
        say("square and count clear of a 140 pt island", signs.count == 2 && !signs[0].isNull && !signs[1].isNull
            && signs[0].maxX < -70 && signs[1].minX > 70, "\(signs)")
        notch.movePointer(to: onIsland)
        wait(1)
        say("opens with two requests", notch.isExpanded)
        _ = drawn("open")
        model.showSample(snapshot([]))
        wait(1.4)
        say("closes by itself, the pointer still there", !notch.isExpanded)
        notch.movePointer(to: onIsland)
        wait(0.6)
        say("does not open again until the pointer moves", !notch.isExpanded)
        notch.movePointer(to: away)
        notch.movePointer(to: onIsland)
        wait(0.6)
        say("opens again when the pointer comes back", notch.isExpanded)
        notch.window.orderOut(nil)
    }

    /// The picture of one of Mirador's own windows, its transparency kept. (macOS hides the
    /// function from Swift; ScreenCaptureKit would ask for the screen recording permission.)
    @MainActor
    private static func capture(_ window: NSWindow) -> CGImage? {
        typealias Create = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
        guard let symbol = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage") else { return nil }
        // kCGWindowListOptionIncludingWindow; kCGWindowImageBoundsIgnoreFraming | NominalResolution.
        return unsafeBitCast(symbol, to: Create.self)(.null, 8, UInt32(window.windowNumber), 1 | 16)?.takeRetainedValue()
    }

    /// The highest opacity (0 to 255) on the left and right edges, below the notch's own height,
    /// and on the bottom edge.
    private static func edgeOpacity(of image: CGImage) -> (sides: Int, bottom: Int) {
        let bitmap = NSBitmapImageRep(cgImage: image)
        func alpha(_ x: Int, _ y: Int) -> Int { Int(((bitmap.colorAt(x: x, y: y)?.alphaComponent ?? 0) * 255).rounded()) }
        let rows = min(40, image.height)..<image.height
        let sides = rows.map { max(alpha(0, $0), alpha(image.width - 1, $0)) }.max() ?? 0
        let bottom = (0..<image.width).map { alpha($0, image.height - 1) }.max() ?? 0
        return (sides, bottom)
    }

    /// Règles › « Ajouter », alive in an offscreen window: the field takes the focus, what is
    /// typed is read for its file, and « Ajouter » sends exactly that; the lines to correct
    /// come back in the field.
    @MainActor
    private static func checkAddRules() {
        func wait(_ seconds: Double) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }
        func field(in view: NSView?) -> ComposerNSTextView? {
            guard let view else { return nil }
            if let found = view as? ComposerNSTextView { return found }
            return view.subviews.lazy.compactMap { field(in: $0) }.first
        }
        let sample = SettingsSamples.addRules
        final class Calls { var lines: [String] = [] }
        let calls = Calls()
        let form = AddRulesForm(
            actions: AddRulesActions(
                targets: { sample.targets },
                draft: { file, text in
                    calls.lines.append("read \(file) \(text.debugDescription)")
                    return sample.draft!
                },
                add: { file, text in
                    calls.lines.append("write \(file) \(text.debugDescription)")
                    return AddedRulesView(message: "3 règles ajoutées · Tous les projets", left: "Write(docs/**)")
                }),
            onAdded: { message, isDone in calls.lines.append("added « \(message) », done: \(isDone)") },
            onCancel: { calls.lines.append("cancelled") })
        let window = NSWindow(
            contentRect: NSRect(x: -30_000, y: -30_000, width: 640, height: 480),
            styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let host = NSHostingView(rootView: form.frame(width: 640))
        window.contentView = host
        /// A click on « Ajouter », in the form's bottom right corner.
        func clickAdd() {
            window.setContentSize(NSSize(width: 640, height: host.fittingSize.height))
            wait(0.3)
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                guard let event = NSEvent.mouseEvent(
                    with: type, location: NSPoint(x: 590, y: 28), modifierFlags: [],
                    timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                    context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else { continue }
                window.sendEvent(event)
                wait(0.1)
            }
        }
        window.orderFrontRegardless()
        wait(1)
        guard let text = field(in: window.contentView) else {
            print("Add rules: no field found")
            return
        }
        print("Add rules, field focused: \(window.firstResponder === text)")
        text.insertText("echo \"a\" -- b", replacementRange: NSRange(location: NSNotFound, length: 0))
        text.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        text.insertText("Write(docs/**)", replacementRange: NSRange(location: NSNotFound, length: 0))
        wait(0.6)
        clickAdd()
        wait(0.6)
        print("Add rules, left in the field: \(text.string.debugDescription)")
        text.doCommand(by: #selector(NSResponder.cancelOperation(_:)))
        wait(0.2)
        calls.lines.forEach { print("Add rules, \($0)") }
        window.orderOut(nil)
    }

    /// The ⌘K chat in the real window, with the sample model (its launch does nothing): the
    /// composer takes the focus, grows with its lines, and ↩ launches the new conversation.
    @MainActor
    private static func checkChat(window: NSWindow, state: WindowState) {
        func wait(_ seconds: Double) { RunLoop.main.run(until: Date().addingTimeInterval(seconds)) }
        func composer(in view: NSView?) -> ComposerNSTextView? {
            guard let view else { return nil }
            if let found = view as? ComposerNSTextView { return found }
            return view.subviews.lazy.compactMap { composer(in: $0) }.first
        }
        state.chat.open()
        wait(1)
        guard let text = composer(in: window.contentView) else {
            print("Chat: no composer found")
            return
        }
        print("Chat open: \(state.chat.isOpen), composer focused: \(window.firstResponder === text)")
        let oneLine = text.enclosingScrollView?.frame.height ?? 0
        text.insertText("Ajoute le scope studio au portail", replacementRange: NSRange(location: NSNotFound, length: 0))
        wait(1)
        print("Chat draft: « \(state.commandText) », project: \(String(describing: state.selectedWorkspace))")
        text.insertNewlineIgnoringFieldEditor(nil)
        text.insertText("avec un test", replacementRange: NSRange(location: NSNotFound, length: 0))
        wait(0.5)
        let twoLines = text.enclosingScrollView?.frame.height ?? 0
        print("Chat composer height: \(oneLine) → \(twoLines) pt for 2 lines")
        text.doCommand(by: #selector(NSResponder.insertNewline(_:)))
        wait(0.5)
        print("Chat after ↩: selection \(state.chat.selection), launched « \(state.chat.launched?.text ?? "") », draft « \(state.commandText) »")
        state.chat.close()
        wait(0.5)
        print("Chat closed: \(!state.chat.isOpen)")
    }

    // MARK: - Writing

    static let sampleEditors: [EditorView] = [
        EditorView(id: "cursor", name: "Cursor", family: .vsCode, installed: true, claudeExtension: true,
                   canLaunch: true, bundleIdentifier: "com.todesktop.230313mzl4w4u92"),
        EditorView(id: "kiro", name: "Kiro", family: .vsCode, installed: true, claudeExtension: false,
                   canLaunch: true, bundleIdentifier: "dev.kiro.desktop"),
        EditorView(id: "antigravity", name: "Antigravity", family: .vsCode, installed: true, claudeExtension: false,
                   canLaunch: true, bundleIdentifier: "com.google.antigravity"),
        EditorView(id: "vscode", name: "VS Code", family: .vsCode, installed: false, claudeExtension: false,
                   canLaunch: true, bundleIdentifier: "com.microsoft.VSCode"),
        EditorView(id: "windsurf", name: "Windsurf", family: .vsCode, installed: false, claudeExtension: false,
                   canLaunch: true, bundleIdentifier: "com.exafunction.windsurf"),
    ]

    @MainActor static var setupSettings: SettingsView {
        var settings = SampleSettingsModel.settings()
        settings.setupDone = false
        return settings
    }

    /// The previews run from `.build`, outside a bundle: Mirador's icon from the repository.
    @MainActor
    static func useRepositoryIcon() {
        var folder = Bundle.main.executableURL?.resolvingSymlinksInPath().deletingLastPathComponent()
        for _ in 0..<5 {
            guard let current = folder else { return }
            let icon = current.appendingPathComponent("Resources/AppIcon.icns")
            if let image = NSImage(contentsOf: icon) {
                NSApplication.shared.applicationIconImage = image
                return
            }
            folder = current.deletingLastPathComponent()
        }
    }

    @MainActor
    static func write<Content: View>(
        _ name: String,
        scheme: ColorScheme,
        to directory: URL,
        settles: Bool = false,
        @ViewBuilder content: () -> Content
    ) throws {
        // `MIRADOR_PREVIEWS_ONLY=task-,setup-` : only the files whose names start so (fewer
        // renders while checking one screen).
        if let only = ProcessInfo.processInfo.environment["MIRADOR_PREVIEWS_ONLY"], !only.isEmpty,
           !only.split(separator: ",").contains(where: { name.hasPrefix($0.trimmingCharacters(in: .whitespaces)) }) {
            return
        }
        let view = content()
            .environment(\.colorScheme, scheme)
            // The renderer cannot draw text fields: plain text instead.
            .environment(\.drawsFieldsAsText, true)
            .environment(\.drawsScrollsAsClips, true)
            .environment(\.terminalModel, NoTerminals.shared)
        let renderer = ImageRenderer(content: view)
        // `MIRADOR_PREVIEWS_SCALE=1`: as on a screen that is not Retina.
        renderer.scale = ProcessInfo.processInfo.environment["MIRADOR_PREVIEWS_SCALE"].flatMap(Double.init) ?? 2
        // Palette colors are AppKit dynamic colors: resolve them in the right appearance.
        let appearance = NSAppearance(named: scheme == .dark ? .darkAqua : .aqua)!
        var image: CGImage?
        if settles {
            // A first pass lets a view that decides on its own size measure itself.
            appearance.performAsCurrentDrawingAppearance { _ = renderer.cgImage }
            RunLoop.main.run(until: Date().addingTimeInterval(0.2))
        }
        appearance.performAsCurrentDrawingAppearance {
            image = renderer.cgImage
        }
        guard let image else { throw Failure.render(name) }
        let bitmap = NSBitmapImageRep(cgImage: image)
        guard let data = bitmap.representation(using: .png, properties: [:]) else { throw Failure.encode(name) }
        try data.write(to: directory.appendingPathComponent(name))
        print("Wrote \(name) (\(image.width / 2)x\(image.height / 2) pt)")
    }
}

// MARK: - Window replica

/// The window drawn by hand: desktop, rounded window, glass-like sidebar panel with the real
/// sidebar rows, a toolbar row with the real toolbar items, then the page.
struct WindowReplica<Page: View>: View {
    let data: WindowSample
    var snapshot: CoreSnapshot?
    var workspaces: [WorkspaceView]?
    let selection: WindowDestination
    let title: String
    /// `MIRADOR_PREVIEWS_WIDTH=2200`: the pages as on a large screen, which they must fill.
    var width: CGFloat = ProcessInfo.processInfo.environment["MIRADOR_PREVIEWS_WIDTH"].flatMap(Double.init).map { CGFloat($0) } ?? 1180
    var height: CGFloat = 900
    /// The toolbar field: the chat's draft, and its ring while the chat is open.
    var commandText = ""
    var commandFocused = false
    /// Over the whole window, under the toolbar (the ⌘K chat).
    var overlay: AnyView?
    @ViewBuilder var page: Page

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            sidebar
                .padding(8)
            VStack(alignment: .leading, spacing: 0) {
                toolbar
                page
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .clipped()
            }
        }
        .frame(width: width, height: height, alignment: .topLeading)
        .overlay(alignment: .top) {
            if let overlay {
                overlay.padding(.top, 52)
            }
        }
        .background { ReplicaWindowBackground() }
        .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.window, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: Theme.Radius.window, style: .continuous)
                .strokeBorder(Color.black.opacity(0.25), lineWidth: 0.5)
        )
        .compositingGroup()
        .shadow(color: .black.opacity(0.28), radius: 30, y: 24)
        .padding(28)
        .background { RunwayBackdrop() }
    }

    private var currentSnapshot: CoreSnapshot { snapshot ?? data.snapshot }
    private var currentWorkspaces: [WorkspaceView] { workspaces ?? data.workspaces }

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                ForEach([Color(red: 1, green: 0.37, blue: 0.34), Color(red: 1, green: 0.74, blue: 0.18), Color(red: 0.16, green: 0.78, blue: 0.25)], id: \.self) { color in
                    Circle().fill(color).frame(width: 12, height: 12)
                }
                Spacer()
                Image(systemName: "sidebar.left")
                    .foregroundStyle(Palette.ink2)
            }
            .padding(.horizontal, 12)
            .frame(height: 40)

            VStack(alignment: .leading, spacing: 14) {
                VStack(alignment: .leading, spacing: 1) {
                    replicaRow(isSelected: selection == .overview) {
                        SidebarOverviewRow()
                    }
                    // One replica row each: « En attente », then « Sessions ».
                    if !currentSnapshot.pending.isEmpty {
                        replicaRow(isSelected: false) {
                            SidebarAnchorRows(pendingCount: currentSnapshot.pending.count, sessionCount: 0, onJump: { _ in })
                        }
                    }
                    if !currentSnapshot.sessions.isEmpty {
                        replicaRow(isSelected: false) {
                            SidebarAnchorRows(pendingCount: 0, sessionCount: currentSnapshot.sessions.count, onJump: { _ in })
                        }
                    }
                    replicaRow(isSelected: selection == .review) {
                        SidebarReviewRow(count: currentSnapshot.sessions.count { $0.state == .review })
                    }
                    replicaRow(isSelected: selection == .wrapUp) {
                        SidebarWrapUpRow(count: 3)
                    }
                    replicaRow(isSelected: selection == .activity) {
                        SidebarActivityRow()
                    }
                    replicaRow(isSelected: selection == .linear) {
                        SidebarLinearRow(count: Int(LinearSamples.toLaunchCount))
                    }
                }
                ForEach(
                    [
                        ("Épinglés", SidebarView.ordered(currentWorkspaces.filter(\.pinned))),
                        ("Workspaces", SidebarView.ordered(currentWorkspaces.filter { !$0.pinned })),
                    ].filter { !$0.1.isEmpty },
                    id: \.0
                ) { group in
                    VStack(alignment: .leading, spacing: 1) {
                        Text(group.0)
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(Palette.ink3)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                        ForEach(group.1, id: \.id) { workspace in
                            replicaRow(isSelected: selection == .workspace(workspace.id)) {
                                SidebarWorkspaceRow(workspace: workspace)
                            }
                        }
                        let unsorted = currentSnapshot.sessions.count { $0.workspaceId == nil && !$0.oneOff }
                        if group.0 == "Workspaces", unsorted > 0 {
                            replicaRow(isSelected: false) {
                                SidebarUnsortedRow(count: unsorted) {}
                            }
                        }
                    }
                }
            }
            .padding(.horizontal, 8)
            .padding(.top, 4)

            Spacer(minLength: 0)

            if AppUpdater.shared.showsNotice {
                UpdateNotice(updater: .shared)
                    .padding(.horizontal, 10)
                    .padding(.bottom, Theme.Space.s2)
            }

            PlanUsageFooter(usage: WindowSample.usage)
                .padding(.horizontal, 10)

            SidebarFoot(isSettingsSelected: selection == .settings) {}
                .padding(.horizontal, 10)
                .padding(.bottom, 10)
        }
        .font(.system(size: 13))
        .foregroundStyle(Palette.ink)
        .frame(width: Theme.Size.sidebarWidth)
        .frame(maxHeight: .infinity)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous).fill(Palette.sidebar))
        .overlay(
            RoundedRectangle(cornerRadius: Theme.Radius.xl, style: .continuous)
                .strokeBorder(Palette.line, lineWidth: 0.5)
        )
        .compositingGroup()
        .shadow(color: .black.opacity(0.08), radius: 9, y: 6)
    }

    private func replicaRow<Row: View>(isSelected: Bool, @ViewBuilder row: () -> Row) -> some View {
        row()
            .padding(.horizontal, 8)
            .frame(height: 28)
            .background(
                RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                    .fill(isSelected ? Palette.controlFillHover : .clear)
            )
    }

    private var toolbar: some View {
        HStack(spacing: Theme.Space.s4) {
            ToolbarTitle(title: title, subtitle: title == "Vue d’ensemble" ? dayLabel(atMs: WindowSample.now) : nil)
            Spacer(minLength: 0)
            CommandBarChrome(isFocused: commandFocused) {
                Text(commandText.isEmpty ? CommandBarField.placeholder : commandText)
                    .font(.bodyText)
                    .foregroundStyle(commandText.isEmpty ? Palette.ink3 : Palette.ink)
                    .lineLimit(1)
            }
            .frame(width: 280)
            ToolbarCounters(snapshot: currentSnapshot)
        }
        .padding(.leading, 18)
        .padding(.trailing, 12)
        .frame(height: 52)
    }
}

/// The window's page in the replica: `paper`, or with « Verre » the desktop blurred under
/// `glass-page` (ImageRenderer cannot draw the system's behind-window blur).
struct ReplicaWindowBackground: View {
    var body: some View {
        if ThemeState.shared.glassContent {
            ZStack {
                RunwayBackdrop()
                    .blur(radius: 40, opaque: true)
                Palette.glassPage
            }
        } else {
            Palette.paper
        }
    }
}

/// A desktop for the previews: night graphite, and two rows of runway lights running to the
/// horizon, as in the mockups.
struct RunwayBackdrop: View {
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let isDark = colorScheme == .dark
        let top = isDark ? Color(red: 0.075, green: 0.082, blue: 0.102) : Color(red: 0.847, green: 0.859, blue: 0.886)
        let bottom = isDark ? Color(red: 0.043, green: 0.043, blue: 0.051) : Color(red: 0.788, green: 0.804, blue: 0.839)
        let light = isDark ? Color(red: 0.965, green: 0.906, blue: 0.784) : Color(red: 1, green: 0.98, blue: 0.94)
        Canvas { context, size in
            context.fill(
                Path(CGRect(origin: .zero, size: size)),
                with: .linearGradient(Gradient(colors: [top, bottom]), startPoint: .zero, endPoint: CGPoint(x: 0, y: size.height * 0.7))
            )
            let steps = 16
            for step in 1...steps {
                let t = pow(Double(step) / Double(steps), 1.7)
                let y = size.height * (0.08 + (1.04 - 0.08) * t)
                var lights: [(x: Double, diameter: Double, glow: Double, opacity: Double)] = [0.03, 0.97].map { end in
                    (0.5 + (end - 0.5) * t, 2 + t * 4, 4 + t * 14, 0.35 + t * 0.6)
                }
                if step % 2 == 0 {
                    lights.append((0.5, 1.5 + t * 2.5, 3 + t * 8, 0.2 + t * 0.4))
                }
                for item in lights {
                    let center = CGPoint(x: size.width * item.x, y: y)
                    let glow = CGRect(x: center.x - item.glow, y: center.y - item.glow, width: item.glow * 2, height: item.glow * 2)
                    context.drawLayer { layer in
                        layer.addFilter(.blur(radius: item.glow / 2))
                        layer.fill(Path(ellipseIn: glow.insetBy(dx: item.glow / 2, dy: item.glow / 2)), with: .color(light.opacity(item.opacity * 0.55)))
                    }
                    let dot = CGRect(x: center.x - item.diameter / 2, y: center.y - item.diameter / 2, width: item.diameter, height: item.diameter)
                    context.fill(Path(ellipseIn: dot), with: .color(light.opacity(item.opacity)))
                }
            }
        }
    }
}

// MARK: - Sheets

/// The command bar: at rest, with a draft, and while the chat is open (Chat/).
private struct CommandBarSheet: View {
    let data: WindowSample

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            CommandBarChrome(isFocused: false) {
                Text(CommandBarField.placeholder).font(.bodyText).foregroundStyle(Palette.ink3)
            }
            .frame(width: 460)
            CommandBarChrome(isFocused: false) {
                Text("Ajoute le scope studio au portail").font(.bodyText).foregroundStyle(Palette.ink)
            }
            .frame(width: 460)
            CommandBarChrome(isFocused: true) {
                Text(CommandBarField.placeholder).font(.bodyText).foregroundStyle(Palette.ink3)
            }
            .frame(width: 460)
        }
        .padding(28)
        .frame(width: 560, alignment: .leading)
        .background(Palette.paper)
    }
}

/// Badges of every state, buttons, a question card, a notice card and the toasts.
private struct ComponentSheet: View {
    let data: WindowSample

    var body: some View {
        VStack(alignment: .leading, spacing: 20) {
            HStack(spacing: Theme.Space.s2) {
                StatusBadge(state: .waiting, label: "En attente")
                StatusBadge(state: .running, label: "2 en cours")
                StatusBadge(state: .review, label: "À relire")
                StatusBadge(state: .idle, label: "Au repos")
                StatusBadge(state: .error, label: "Erreur")
                SignalCount(count: 2)
                SoonBadge()
                KeyCap("⌘K")
            }
            HStack(spacing: Theme.Space.s2) {
                Button("Autoriser") {}.buttonStyle(.window(.primary))
                Button("Toujours autoriser") {}.buttonStyle(.window(.secondary))
                Button("Refuser") {}.buttonStyle(.window(.deny))
                Button {} label: { Label("Ouvrir dans Cursor", systemImage: "arrow.up.forward.app") }
                    .buttonStyle(.window(.quiet))
                Button {} label: { Label("Nouvelle session", systemImage: "arrow.right.circle") }
                    .buttonStyle(.window(.accent))
            }
            HStack(spacing: Theme.Space.s2) {
                Button("Valider") {}.buttonStyle(.window(.secondary, size: .sm))
                Button("Toujours autoriser") {}.buttonStyle(.window(.secondary)).disabled(true)
                Button("Option choisie") {}.buttonStyle(.window(.secondary, isSelected: true))
                Button("Portail client") {}.buttonStyle(ChipButtonStyle(isOn: true))
                Button("Bornes interactives") {}.buttonStyle(ChipButtonStyle(isOn: false))
            }
            HStack(alignment: .top, spacing: 14) {
                RequestGrid(
                    requests: [WindowSample.multiQuestion, WindowSample.notice],
                    workspaces: data.workspaces,
                    onRequest: { _, _ in },
                    onOpenWorkspace: { _ in }
                )
            }
            HStack(spacing: Theme.Space.s3) {
                ToastView(toast: WindowToast(message: "Cursor s’ouvre, la demande est pré-remplie : envoie-la dans Cursor."))
                ToastView(toast: WindowToast(message: "Cette demande a déjà reçu une réponse.", tone: .error))
            }
        }
        .padding(28)
        .frame(width: 900, alignment: .leading)
        .background(Palette.paper)
    }
}

// MARK: - WindowSample model

/// The sample data behind the real window: reads only, every action does nothing.
@MainActor
private final class SampleModel: WindowModel {
    let data: WindowSample

    init(data: WindowSample) {
        self.data = data
    }

    var snapshot: CoreSnapshot { data.snapshot }
    var workspaces: [WorkspaceView] { data.workspaces }
    var lastError: String? { nil }

    func requests(inWorkspace id: Int64) -> [RequestView] { data.requests(inWorkspace: id) }
    func sessions(inWorkspace id: Int64) -> [SessionView] { data.sessions(inWorkspace: id) }

    func allow(_ id: Int64) {}
    func allowAlways(_ id: Int64, rule: UInt32) {}
    func deny(_ id: Int64) {}
    func answer(_ id: Int64, _ answers: [String: String]) {}
    func openInEditor(_ id: Int64) {}
    func answerTerminal(_ id: Int64, action: Int) {}
    func validateWorkspace(_ id: Int64) {}
    func ignoreWorkspace(_ id: Int64) {}
    func detectWorkspaces() async {}

    func suggestProject(for text: String) async -> ProjectSuggestion? {
        ProjectSuggestion(
            chosen: data.choices[0].id,
            choices: Array(data.choices.prefix(3)),
            modelInstructions: "",
            modelPrompt: "",
            modelIdentifiers: []
        )
    }

    func launch(_ text: String, in workspaceId: Int64, suggested: Int64?, editor: EditorView?) async {}
    func openSession(_ sessionId: String) async {}
}

// MARK: - WindowSample settings

/// The settings behind the settings page: they change in memory, nothing is written.
@MainActor
final class SampleSettingsModel: SettingsModel {
    var settings: SettingsView?
    let swatches = signalSwatches()
    /// In euros, at a made-up rate.
    let currency = CurrencyMenu(
        systemLabel: tr("Système (\("EUR"))"), options: currencyMenu().options,
        status: "Cours de la Banque centrale européenne : 1 $ = 0,919 € le 9 décembre 2026.")
    let integration: IntegrationStatus
    let rules: [AllowRuleView]

    init(settings: SettingsView, integration: IntegrationStatus, rules: [AllowRuleView]) {
        self.settings = settings
        self.integration = integration
        self.rules = rules
    }

    func updateSettings(_ settings: SettingsView) { self.settings = settings }
    func claudeIntegration() -> IntegrationStatus? { integration }
    /// « Suivi des tâches dans STATUS.md », read by the core from a sample file.
    func statusRule() -> StatusRuleView? { StatusRuleSamples.missing }
    /// « Désinstaller Mirador », as the core words it for a connected Mac.
    func uninstallView() -> UninstallView? {
        UninstallView(
            items: [
                "Ses hooks et sa ligne d’état, dans ~/.claude/settings.json (copié d’abord en settings.json.bak)",
                "Ses 2 règles, dans ~/.claude/CLAUDE.md (copié d’abord en CLAUDE.md.bak.<date>)",
            ],
            note: "Restent : les règles « Toujours autorisé », qui sont celles de Claude Code ; l’historique et les réglages de Mirador, dans ~/Library/Application Support/Mirador ; ses clés API, dans le trousseau. Il ne reste qu’à mettre Mirador à la corbeille.",
            unreadable: [])
    }
    func connectClaudeCode(replaceNotifications: Bool, removeOtherApps: Bool) {}
    func disconnectClaudeCode() {}
    func allowRules() -> [AllowRuleView] { rules }
    func removeAllowRule(_ rule: AllowRuleView) {}
    /// The button shows; nothing is asked to a core.
    var addRules: AddRulesActions? {
        AddRulesActions(
            targets: { SettingsSamples.addRules.targets },
            draft: { _, _ in throw CancellationError() },
            add: { _, _ in throw CancellationError() })
    }

    var linearConnection: LinearKeyStatus? { LinearSamples.keyPresent }
    var linearConnections: [LinearConnectionView] { LinearSamples.connections }
    func apiKeys() async -> [ApiKeyView] { SettingsSamples.keys }
    func saveApiKey(_ kind: ApiKeyKind, key: String) async -> String? { nil }
    func removeApiKey(_ kind: ApiKeyKind) async -> String? { nil }
    func pickerSteps() async -> [PickerStepView] { SettingsSamples.steps }
    func setPickerStep(_ step: PickerStepKind, enabled: Bool) {}

    /// The core's defaults, Claude Code not plugged yet, another notch app and a notification
    /// hook in its settings, rules for every project and for two projects.
    static let plain = SampleSettingsModel(
        settings: settings(),
        integration: IntegrationStatus(
            settingsPath: "~/.claude/settings.json",
            readable: true,
            installed: false,
            upToDate: false,
            otherApps: ["Claude Island"],
            foreignNotifications: ["terminal-notifier -title 'Claude Code' -message 'Claude attend'"],
            label: "Claude Code n'est pas connecté : Mirador ne voit pas les sessions."
        ),
        rules: [
            rule("Bash(npm run *)"),
            rule("Bash(git commit *)"),
            rule("Bash(docker compose *)", project: "Portail client", folder: "~/Code/portail"),
            rule("Bash(psql $DEV_DB -f migrations/*)", project: "Portail client", folder: "~/Code/portail"),
            rule("Bash(pnpm *)", project: "Bornes interactives", folder: "~/Code/kiosk-shell"),
        ]
    )

    /// Violet, Autoriser in ink, two cards, Haiku as fallback; old hooks, no rule.
    static let themed = SampleSettingsModel(
        settings: settings(
            signalColor: "#9a5bd0", allowButtonStyle: .ink, notchCards: 2, notchOpenOnHover: false,
            fallbackPicker: .haiku),
        integration: IntegrationStatus(
            settingsPath: "~/.claude/settings.json",
            readable: true,
            installed: true,
            upToDate: false,
            otherApps: [],
            foreignNotifications: [],
            label: "Les hooks de Mirador sont anciens ou visent un autre mirador-hook : Claude Code est à reconnecter."
        ),
        rules: []
    )

    static func settings(
        signalColor: String? = nil,
        allowButtonStyle: AllowButtonStyle = .color,
        notchCards: UInt32 = 3,
        notchOpenOnHover: Bool = true,
        notchAppearance: NotchAppearance = .dark,
        fallbackPicker: FallbackPicker = .off,
        historyDays: UInt32 = 30
    ) -> SettingsView {
        SettingsView(
            appearance: .auto,
            notchAppearance: notchAppearance,
            signalColor: signalColor,
            allowButtonStyle: allowButtonStyle,
            notchOpenOnHover: notchOpenOnHover,
            notchHoverDelayMs: 400,
            notchSound: true,
            notchCards: notchCards,
            globalShortcut: "⌃⌥Space",
            editor: "cursor",
            historyDays: historyDays,
            launchAtLogin: true,
            showInDock: true,
            showInMenuBar: true,
            fallbackPicker: fallbackPicker,
            ollamaModel: "llama3.2:3b",
            autoUpdatedTools: ["claude-code", "opencode"],
            dictationEngine: .apple
        )
    }

    private static func rule(_ rule: String, project: String? = nil, folder: String = "~/.claude") -> AllowRuleView {
        AllowRuleView(
            rule: rule,
            scopeLabel: project == nil ? "tous les projets" : "ce projet",
            project: project,
            file: project == nil ? "\(folder)/settings.json" : "\(folder)/.claude/settings.local.json"
        )
    }
}

// MARK: - WindowSample data

/// Fictional workspaces, sessions and requests, in the core's words.
@MainActor
/// Fictional workspaces, sessions and requests shared by every preview file (`WindowSample.…`).
struct WindowSample {
    static let now: Int64 = 1_764_600_000_000
    static let minute: Int64 = 60_000

    let workspaces: [WorkspaceView]
    let snapshot: CoreSnapshot
    let sessionsByWorkspace: [Int64: [SessionView]]
    let requestsByWorkspace: [Int64: [RequestView]]

    var choices: [WorkspaceChoice] {
        workspaces.prefix(5).map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) }
    }

    func requests(inWorkspace id: Int64) -> [RequestView] { requestsByWorkspace[id] ?? [] }
    func sessions(inWorkspace id: Int64) -> [SessionView] { sessionsByWorkspace[id] ?? [] }

    init() {
        let status = ProjectStatusView(
            done: ["Refresh token OIDC corrigé pour le studio."],
            toValidate: ["PR #42 : nouveau scope « studio », à tester en staging.", "Migration 014 sur la base de dev."],
            next: ["Brancher la vitrine sur le portail."],
            blockers: [],
            updatedAt: Self.now - 2 * 60 * Self.minute
        )
        workspaces = [
            Self.workspace(1, "Portail client", "Atelier Nord", "portail · studio · vitrine",
                           folders: ["~/Code/atelier/portail", "~/Code/atelier/studio"],
                           state: .waiting, label: "En attente", waiting: 1, running: 1,
                           lastLine: "Scope studio OIDC — une autorisation en attente pour une migration.", status: status),
            Self.workspace(2, "Bornes interactives", "Atelier Nord", "kiosk-shell · player-rpi",
                           state: .waiting, label: "En attente", waiting: 1, running: 1,
                           lastLine: "Export USB des réponses — une question sur le format."),
            Self.workspace(3, "Commissions", "Studio Bleu", "commissions-app · commissions-api",
                           state: .running, label: "En cours", running: 2,
                           lastLine: "Règles du T4 — tests e2e en cours, 14 sur 22."),
            Self.workspace(4, "Gestion de flotte", "Atelier Nord", "flotte-api · flotte-web",
                           state: .review, label: "À relire",
                           lastLine: "V1 parc véhicules — PR #12 prête à relire."),
            Self.workspace(5, "Refonte du site", "Studio Bleu", "site-wp",
                           state: .error, label: "Erreur",
                           lastLine: "Pages services — la session s’est arrêtée sur une erreur."),
            Self.workspace(6, "Référencement", "Studio Bleu", "seo-site",
                           state: .idle, label: "Au repos", lastLine: "Aucune session ouverte."),
            Self.workspace(7, "Recettes", "Perso", "recettes",
                           state: .idle, label: "Au repos", lastLine: "Aucune session ouverte."),
            Self.workspace(8, "Mirador", nil, "mirador",
                           state: .running, label: "En cours", running: 1,
                           lastLine: "Fenêtre principale — compile la barre latérale.", pinned: true),
        ]

        let portalSessions = [
            SessionView(sessionId: "s1", workspaceId: 1, label: "Portail client · Scope studio OIDC", state: .waiting, stateLabel: "En attente",
                        summary: "Claude veut lancer une migration sur la base de dev.", lastActivityAt: Self.now - 2 * Self.minute, inEditor: true, folder: "~/Code/projet"),
            SessionView(sessionId: "s2", workspaceId: 1, label: "Portail client · Refresh token vitrine", state: .running, stateLabel: "En cours",
                        summary: "Tests e2e en cours, 14 sur 22.", lastActivityAt: Self.now - 5 * Self.minute, inEditor: true, folder: "~/Code/projet",
                        tokens: SessionTokensView(total: 1_234_000, totalLabel: "1,2 M tokens", context: 84_000, contextLabel: "contexte 84 k",
                                                  detail: "1,1 M lus en cache · 60 k écrits en cache · 45 k produits · 2 k envoyés · 120 réponses",
                                                  costLabel: "≈ 1,40 $ au tarif de l'API",
                                                  costLines: [
                                                      TokenCostLineView(label: "Opus 5.5 · cache lu", amount: "1,1 M", cost: "0,22 $"),
                                                      TokenCostLineView(label: "Opus 5.5 · cache écrit", amount: "60 k", cost: "0,48 $"),
                                                      TokenCostLineView(label: "Opus 5.5 · produits", amount: "45 k", cost: "0,90 $"),
                                                      TokenCostLineView(label: "Opus 5.5 · envoyés", amount: "2 k", cost: "0,01 $"),
                                                  ],
                                                  costNote: "Ce que ces tokens coûteraient facturés par l'API d'Anthropic, aux tarifs publics du 7 décembre 2026. Un abonnement Claude (Pro, Max, Ultra) ne les facture pas ainsi : il compte en quotas.",
                                                  costTitle: "Équivalent API")),
            SessionView(sessionId: "s3", workspaceId: 1, label: "Portail client · Page de connexion", state: .review, stateLabel: "À relire",
                        summary: "Fait : formulaire et erreurs · À valider : PR #40.", lastActivityAt: Self.now - 3 * 60 * Self.minute, inEditor: true, folder: "~/Code/projet"),
            SessionView(sessionId: "s4", workspaceId: 1, label: "Portail client", state: .idle, stateLabel: "Au repos",
                        summary: nil, lastActivityAt: Self.now - 3 * 24 * 60 * Self.minute, inEditor: false, folder: "~/Code/projet"),
        ]
        let others = [
            SessionView(sessionId: "s5", workspaceId: 2, label: "Bornes interactives · Export USB", state: .waiting, stateLabel: "En attente",
                        summary: nil, lastActivityAt: Self.now - Self.minute, inEditor: true, folder: "~/Code/projet"),
            SessionView(sessionId: "s6", workspaceId: 3, label: "Commissions · Règles du T4", state: .running, stateLabel: "En cours",
                        summary: nil, lastActivityAt: Self.now, inEditor: true, folder: "~/Code/projet"),
            SessionView(sessionId: "s7", workspaceId: 3, label: "Commissions · Export PDF", state: .running, stateLabel: "En cours",
                        summary: nil, lastActivityAt: Self.now, inEditor: true, folder: "~/Code/projet"),
            SessionView(sessionId: "s8", workspaceId: 4, label: "Gestion de flotte · V1 parc véhicules", state: .review, stateLabel: "À relire",
                        summary: nil, lastActivityAt: Self.now, inEditor: true, folder: "~/Code/projet"),
            SessionView(sessionId: "s9", workspaceId: 8, label: "Mirador · Fenêtre principale", state: .running, stateLabel: "En cours",
                        summary: nil, lastActivityAt: Self.now, inEditor: true, folder: "~/Code/projet"),
            SessionView(sessionId: "s10", workspaceId: nil, label: "Non classé · Script de sauvegarde", state: .review, stateLabel: "À relire",
                        summary: "Fait : rotation des archives.", lastActivityAt: Self.now - 40 * Self.minute, inEditor: true,
                        folder: "~/Documents/outils/sauvegarde"),
            // Marked « Ponctuelle »: out of « Non classé », still in Sessions.
            SessionView(sessionId: "s11", workspaceId: nil, label: "Ponctuelle · Conversion des factures", state: .idle, stateLabel: "Au repos",
                        summary: "Fait : 42 factures en CSV.", lastActivityAt: Self.now - 90 * Self.minute, inEditor: true,
                        folder: "~/Mirador", oneOff: true),
        ]
        let sessions = Self.dressed(portalSessions + others, workspaces: workspaces)
        sessionsByWorkspace = [1: Array(sessions.prefix(portalSessions.count))]
        requestsByWorkspace = [1: [Self.permission]]
        snapshot = CoreSnapshot(
            pending: [Self.question, Self.permission],
            sessions: sessions,
            pendingLabel: "2 demandes",
            runningCount: 4
        )
    }

    /// The core's callsigns, start times and figures on the sample sessions.
    private static func dressed(_ sessions: [SessionView], workspaces: [WorkspaceView]) -> [SessionView] {
        let space = "\u{a0}"
        let figures: [(total: String, context: String, cost: String, model: String, minutes: Int64)] = [
            ("18,4\(space)M", "142\(space)k", "≈\(space)31,20\(space)$", "Opus 5.5", 405),
            ("6,1\(space)M", "84\(space)k", "≈\(space)9,80\(space)$", "Opus 5.5", 48),
            ("2,4\(space)M", "51\(space)k", "≈\(space)3,60\(space)$", "Sonnet 5.5", 22),
            ("0,6\(space)M", "21\(space)k", "≈\(space)0,90\(space)$", "Sonnet 5.5", 45),
            ("3,2\(space)M", "38\(space)k", "≈\(space)4,10\(space)$", "Sonnet 5.5", 35),
            ("9,7\(space)M", "118\(space)k", "≈\(space)16,90\(space)$", "Opus 5.5", 85),
            ("1,1\(space)M", "44\(space)k", "≈\(space)1,70\(space)$", "Opus 5.5", 90),
            ("4,8\(space)M", "96\(space)k", "≈\(space)7,40\(space)$", "Opus 5.5", 130),
            ("12,1\(space)M", "131\(space)k", "≈\(space)20,50\(space)$", "Opus 5.5", 210),
            ("0,2\(space)M", "12\(space)k", "≈\(space)0,30\(space)$", "Haiku 4.5", 18),
        ]
        return sessions.enumerated().map { index, session in
            var copy = session
            let workspace = workspaces.first { $0.id == session.workspaceId }
            copy.callsign = workspace?.callsign
                ?? workspaceCallsign(name: URL(fileURLWithPath: session.folder).lastPathComponent, client: nil)
            let figure = figures[index % figures.count]
            copy.startedAt = session.lastActivityAt - figure.minutes * minute
            var tokens = copy.tokens ?? SessionTokensView(
                total: 0, totalLabel: "\(figure.total) tokens", context: nil, contextLabel: "contexte \(figure.context)",
                detail: "", costLabel: "\(figure.cost) au tarif de l'API", costLines: [], costNote: "")
            tokens.totalShort = figure.total
            tokens.contextShort = figure.context
            tokens.costShort = figure.cost
            tokens.model = figure.model
            copy.tokens = tokens
            return copy
        }
    }

    /// « Forfait Claude », as the status line last read it.
    static let usage = UsageView(
        windows: [
            UsageWindowView(name: "5 heures", usedPercent: 42, resetsAt: nil, detail: "42 % · reprise à 20:00",
                            percentLabel: "42\u{a0}%", resetLabel: "Reprise à 20:00"),
            UsageWindowView(name: "Semaine", usedPercent: 61, resetsAt: nil, detail: "61 % · reprise jeudi 09:00",
                            percentLabel: "61\u{a0}%", resetLabel: "Reprise jeudi 09:00"),
        ],
        updatedAt: now
    )

    static let permission = RequestView(
        id: 1,
        kind: .permission,
        label: "Portail client · Scope studio OIDC",
        workspaceId: 1,
        project: "Portail client",
        session: "Scope studio OIDC",
        sentence: "Claude veut lancer une migration sur la base de dev.",
        detail: "psql $DEV_DB -f migrations/014_studio_scope.sql",
        questions: [],
        rules: ["Bash(psql:*) · ce projet", "Bash(psql $DEV_DB -f migrations/014_studio_scope.sql) · ce projet"],
        fromSubagent: false,
        receivedAt: now - 2 * minute,
        sessionId: "s1",
        tool: "Bash",
        callsign: workspaceCallsign(name: "Portail client", client: "Atelier Nord")
    )

    static let question = RequestView(
        id: 2,
        kind: .question,
        label: "Bornes interactives · Export USB",
        workspaceId: 2,
        project: "Bornes interactives",
        session: "Export USB",
        sentence: "Claude pose une question.",
        detail: nil,
        questions: [
            QuestionView(
                question: "Quel format pour l’export des réponses ?",
                header: "Format",
                options: ["Un fichier par code", "Un fichier unique", "Les deux"],
                multiSelect: false
            ),
        ],
        rules: [],
        fromSubagent: true,
        receivedAt: now - minute,
        sessionId: "s5",
        callsign: workspaceCallsign(name: "Bornes interactives", client: "Atelier Nord")
    )

    static let multiQuestion = RequestView(
        id: 3,
        kind: .question,
        label: "Mirador · Réglages",
        workspaceId: 8,
        project: "Mirador",
        session: "Réglages",
        sentence: "Claude pose 2 questions.",
        detail: nil,
        questions: [
            QuestionView(
                question: "Quelles intégrations activer au premier lancement ?",
                header: "Intégrations",
                options: ["Linear", "Cursor", "VS Code"],
                multiSelect: true
            ),
            QuestionView(question: "Quel thème par défaut ?", header: "Apparence", options: ["Auto", "Clair", "Sombre"], multiSelect: false),
        ],
        rules: [],
        fromSubagent: false,
        receivedAt: now,
        sessionId: "s9",
        callsign: workspaceCallsign(name: "Mirador", client: nil)
    )

    static let notice = RequestView(
        id: 4,
        kind: .notice,
        label: "Refonte du site · Pages services",
        workspaceId: 5,
        project: "Refonte du site",
        session: "Pages services",
        sentence: "Claude attend ton retour dans Cursor.",
        detail: nil,
        questions: [],
        rules: [],
        fromSubagent: false,
        receivedAt: now - 4 * minute,
        callsign: workspaceCallsign(name: "Refonte du site", client: "Studio Bleu")
    )

    static let suggested = workspace(
        9, "Notes de réunion", nil, "notes",
        state: .idle, label: "Au repos", lastLine: "Aucune session ouverte.", workspaceStatus: .suggested
    )

    /// A long list for the pages of Réglages › Workspaces: 24 workspaces, two pinned.
    static let manyWorkspaces: [WorkspaceView] = {
        let names = [
            "Portail client", "Bornes interactives", "Commissions", "Gestion de flotte", "Refonte du site",
            "Référencement", "Recettes", "Application mobile", "API publique", "Back-office", "Catalogue",
            "Facturation", "Newsletter", "Paiements", "Planning", "Réservations", "Statistiques", "Support",
            "Tableau de bord", "Traductions", "Vitrine", "Wiki interne", "Zones de livraison", "Mirador",
        ]
        return names.enumerated().map { index, name in
            let folder = name.lowercased().folding(options: .diacriticInsensitive, locale: nil)
                .replacingOccurrences(of: " ", with: "-")
            return workspace(
                Int64(100 + index), name, index % 3 == 0 ? "Atelier Nord" : nil, folder,
                state: .idle, label: "Au repos", lastLine: "Aucune session ouverte.",
                pinned: name == "Mirador" || name == "Portail client")
        }
    }()

    /// « Écartés » in Réglages.
    static let setAside = [
        workspace(
            10, "Téléchargements", nil, "Downloads",
            state: .idle, label: "Au repos", lastLine: "Aucune session ouverte.", workspaceStatus: .ignored
        ),
        workspace(
            11, "Brouillons", nil, "scratch",
            state: .idle, label: "Au repos", lastLine: "Aucune session ouverte.", workspaceStatus: .ignored
        ),
    ]

    /// What the core derives from Violet (#9a5bd0): white on it, a soft tint, a readable text.
    static let violetLight = SignalPalette(
        signal: "#9a5bd0", onSignal: "#ffffff", signalSoft: "#ede1f7", signalText: "#9859cf")
    static let violetDark = SignalPalette(
        signal: "#9a5bd0", onSignal: "#ffffff", signalSoft: "#33273e", signalText: "#af7eda")

    static func workspace(
        _ id: Int64,
        _ name: String,
        _ client: String?,
        _ repos: String,
        folders: [String]? = nil,
        state: SessionState,
        label: String,
        waiting: UInt32 = 0,
        running: UInt32 = 0,
        lastLine: String,
        status: ProjectStatusView? = nil,
        workspaceStatus: WorkspaceStatus = .validated,
        pinned: Bool = false,
        tags: [String]? = nil
    ) -> WorkspaceView {
        let reposLabel = [client, repos].compactMap { $0 }.joined(separator: " · ")
        let statusLabel = switch workspaceStatus {
        case .suggested: "Suggéré"
        case .validated: "Validé"
        case .ignored: "Masqué"
        }
        return WorkspaceView(
            id: id,
            name: name,
            client: client,
            callsign: workspaceCallsign(name: name, client: client),
            reposLabel: reposLabel,
            foldersLabel: repos,
            folders: folders ?? ["~/Code/\(repos.components(separatedBy: " · ")[0])"],
            status: workspaceStatus,
            statusLabel: statusLabel,
            pinned: pinned,
            // Samples: the clients' work is « Freelance », the rest « Perso ».
            tags: tags ?? (client == nil || client == "Perso" ? ["Perso"] : ["Freelance"]),
            state: state,
            stateLabel: label,
            waitingCount: waiting,
            runningCount: running,
            lastLine: lastLine,
            lastOpenedAt: now - 60 * minute,
            projectStatus: status
        )
    }
}

// MARK: - V2: live thumbnails and follow-up messages

extension WindowPreviews {
    /// Live thumbnails (drawn stand-ins for Cursor windows) on the overview and a workspace's
    /// page, the follow-up field in its states, and Réglages with both settings on and the
    /// screen recording permission refused. Everything goes back to normal afterwards.
    @MainActor
    fileprivate static func renderEditorWindows(
        data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL
    ) throws {
        // Workspaces 6 and 7 are at rest, with no Cursor window: no picture.
        var pictures: [Int64: CGImage] = [:]
        for workspace in data.workspaces where ![6, 7].contains(workspace.id) {
            // One taller window, as a real one can be: the tiles must still line up.
            pictures[workspace.id] = FakeEditorWindow.image(
                seed: Int(workspace.id), height: workspace.id == 1 ? 600 : 450
            )
        }
        ThumbnailService.shared.showForPreview(pictures)
        FollowUpSender.shared.previewEnabled = true
        ScreenRecording.previewOverride = false
        defer {
            ThumbnailService.shared.showForPreview([:])
            FollowUpSender.shared.previewEnabled = false
            ScreenRecording.previewOverride = nil
        }

        try write("window-thumbnails-overview-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .overview, title: "Vue d’ensemble", height: 2120) {
                OverviewView(
                    pending: data.snapshot.pending,
                    pendingLabel: data.snapshot.pendingLabel,
                    workspaces: data.workspaces,
                    sessions: data.snapshot.sessions,
                    now: WindowSample.now,
                    onRequest: { _, _ in },
                    onOpenWorkspace: { _ in },
                    onDetect: {}
                )
                .pageBody
            }
        }

        let portal = data.workspaces[0]
        try write("window-thumbnails-workspace-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .workspace(portal.id), title: portal.name, height: 1640) {
                WorkspacePage(
                    workspace: portal,
                    requests: data.requests(inWorkspace: portal.id),
                    sessions: data.sessions(inWorkspace: portal.id),
                    workspaces: data.workspaces,
                    now: WindowSample.now,
                    onRequest: { _, _ in },
                    onOpenSession: { _ in },
                    onNewSession: {}
                )
                .pageBody
            }
        }

        try write("window-followup-\(suffix).png", scheme: scheme, to: directory) {
            FollowUpSheet(data: data)
        }

        var settings = SampleSettingsModel.settings()
        settings.liveThumbnails = true
        settings.followUpMessages = true
        let model = SampleSettingsModel(
            settings: settings, integration: SampleSettingsModel.plain.integration, rules: [])
        try write("window-settings-v2-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .settings, title: "Réglages", height: 720) {
                SettingsPage(
                    model: model,
                    workspaces: [],
                    onValidate: { _ in },
                    onIgnore: { _ in },
                    onRestore: { _ in },
                    onDetect: {},
                    preview: SettingsPreviewState(tab: .cursor, editors: WindowPreviews.sampleEditors)
                )
                .pageBody
            }
        }
    }
}

/// The follow-up field under a session: empty, typed, sent, refused, unconfirmed.
private struct FollowUpSheet: View {
    let data: WindowSample

    var body: some View {
        let session = data.sessions(inWorkspace: 1)[0]
        VStack(alignment: .leading, spacing: 18) {
            FollowUpField(session: session, previewText: "", previewOutcome: nil)
            FollowUpField(session: session, previewText: "Lance aussi les tests e2e du studio.", previewOutcome: nil)
            FollowUpField(session: session, previewText: "", previewOutcome: .sent)
            FollowUpField(
                session: session, previewText: "Ajoute un test pour le refresh token.",
                previewOutcome: .notSent("Un brouillon attend déjà dans la zone de saisie : message non envoyé."))
            FollowUpField(
                session: session, previewText: "/clear",
                previewOutcome: .notSent("Une commande « / » se saisit directement dans Cursor : Mirador ne l’envoie pas."))
            FollowUpField(session: session, previewText: "Relance la migration.", previewOutcome: .unconfirmed)
            FollowUpField(session: session, previewText: "Relance la migration.", previewOutcome: .accessibilityMissing)
        }
        .padding(28)
        .frame(width: 560, alignment: .leading)
        .background(Palette.paper)
    }
}

/// A drawn stand-in for a Cursor window: title bar, file tree, code, the Claude Code panel and
/// its message box, the status bar. The seed varies the theme, the lines and the panel.
private enum FakeEditorWindow {
    static func image(seed: Int, width: Int = 720, height: Int = 450) -> CGImage? {
        var random = Seeded(seed)
        let dark = seed % 3 != 1
        let space = CGColorSpaceCreateDeviceRGB()
        guard let context = CGContext(
            data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
            space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        else { return nil }
        // CoreGraphics draws from the bottom: flip to draw from the top like a window.
        context.translateBy(x: 0, y: CGFloat(height))
        context.scaleBy(x: 1, y: -1)
        let w = CGFloat(width), h = CGFloat(height)

        func fillGray(_ rect: CGRect, _ gray: CGFloat, _ alpha: CGFloat = 1) {
            context.setFillColor(CGColor(gray: gray, alpha: alpha))
            context.fill(rect)
        }
        func fillColor(_ rect: CGRect, _ color: (CGFloat, CGFloat, CGFloat), radius: CGFloat = 2) {
            context.setFillColor(CGColor(red: color.0, green: color.1, blue: color.2, alpha: 1))
            context.addPath(CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil))
            context.fillPath()
        }

        let base: CGFloat = dark ? 0.12 : 0.97
        let chrome: CGFloat = dark ? 0.09 : 0.92
        let lineGray: CGFloat = dark ? 0.3 : 0.75
        fillGray(CGRect(x: 0, y: 0, width: w, height: h), base)
        // Title bar with its three lights.
        fillGray(CGRect(x: 0, y: 0, width: w, height: 26), chrome)
        let lights: [(CGFloat, CGFloat, CGFloat)] = [(1.0, 0.37, 0.34), (1.0, 0.74, 0.18), (0.16, 0.78, 0.25)]
        for (i, color) in lights.enumerated() {
            fillColor(CGRect(x: 10 + CGFloat(i) * 15, y: 8, width: 10, height: 10), color, radius: 5)
        }
        fillGray(CGRect(x: w / 2 - 60, y: 9, width: 120, height: 8), lineGray, 0.8)
        // Activity bar, file tree.
        fillGray(CGRect(x: 0, y: 26, width: 30, height: h - 44), chrome)
        fillGray(CGRect(x: 30, y: 26, width: 140, height: h - 44), dark ? 0.1 : 0.94)
        var y: CGFloat = 40
        while y < h - 40 {
            let indent = CGFloat(random.next(3)) * 10
            fillGray(CGRect(x: 42 + indent, y: y, width: CGFloat(40 + random.next(60)), height: 5), lineGray, 0.9)
            y += 14
        }
        // Code.
        let syntax: [(CGFloat, CGFloat, CGFloat)] = dark
            ? [(0.78, 0.47, 0.87), (0.34, 0.61, 0.84), (0.81, 0.57, 0.47), (0.61, 0.86, 0.99), (0.72, 0.72, 0.72)]
            : [(0.55, 0.2, 0.65), (0.0, 0.36, 0.7), (0.64, 0.24, 0.12), (0.15, 0.5, 0.55), (0.35, 0.35, 0.35)]
        let panelWidth: CGFloat = seed % 2 == 0 ? 230 : 200
        fillGray(CGRect(x: 170, y: 26, width: w - 170 - panelWidth, height: 20), chrome)
        fillGray(CGRect(x: 176, y: 30, width: 90, height: 16), base)
        y = 60
        while y < h - 30 {
            var x: CGFloat = 186 + CGFloat(random.next(4)) * 14
            for _ in 0..<(1 + random.next(4)) {
                let length = CGFloat(18 + random.next(60))
                guard x + length < w - panelWidth - 16 else { break }
                fillColor(CGRect(x: x, y: y, width: length, height: 5), syntax[random.next(syntax.count)])
                x += length + 6
            }
            y += 13
        }
        // The Claude Code panel: messages, then its message box.
        let panel = CGRect(x: w - panelWidth, y: 26, width: panelWidth, height: h - 44)
        fillGray(panel, dark ? 0.1 : 0.95)
        fillGray(CGRect(x: panel.minX, y: panel.minY, width: 1, height: panel.height), lineGray, 0.5)
        y = panel.minY + 16
        while y < panel.maxY - 90 {
            let isUser = random.next(3) == 0
            let lines = 1 + random.next(3)
            let boxHeight = CGFloat(lines) * 9 + 10
            if isUser {
                fillColor(CGRect(x: panel.minX + 12, y: y, width: panelWidth - 24, height: boxHeight), dark ? (0.2, 0.2, 0.22) : (0.88, 0.88, 0.9), radius: 6)
            }
            for line in 0..<lines {
                let length = CGFloat(60 + random.next(Int(panelWidth) - 100))
                fillGray(CGRect(x: panel.minX + 20, y: y + 6 + CGFloat(line) * 9, width: length, height: 4), lineGray, 0.9)
            }
            y += boxHeight + 10
        }
        fillColor(CGRect(x: panel.minX + 10, y: panel.maxY - 62, width: panelWidth - 20, height: 50), dark ? (0.17, 0.17, 0.19) : (1, 1, 1), radius: 8)
        fillGray(CGRect(x: panel.minX + 20, y: panel.maxY - 50, width: 90, height: 5), lineGray, 0.7)
        fillColor(CGRect(x: panel.maxX - 30, y: panel.maxY - 30, width: 12, height: 12), (0.85, 0.45, 0.3), radius: 6)
        // Status bar.
        fillColor(CGRect(x: 0, y: h - 18, width: w, height: 18), seed % 2 == 0 ? (0.16, 0.36, 0.62) : (0.42, 0.28, 0.62), radius: 0)
        return context.makeImage()
    }

    /// A small deterministic generator, so the previews do not change from one run to the next.
    private struct Seeded {
        private var state: UInt64

        init(_ seed: Int) {
            state = UInt64(truncatingIfNeeded: seed &* 2_654_435_761 &+ 1)
        }

        mutating func next(_ bound: Int) -> Int {
            state = state &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            return Int((state >> 33) % UInt64(max(bound, 1)))
        }
    }
}

// MARK: - V1.1: Linear

extension WindowPreviews {
    /// The Linear page (board, list, without key, Linear unreachable) and its pieces elsewhere
    /// (Debug/LinearPreviews.swift).
    @MainActor
    fileprivate static func renderLinear(
        data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL
    ) throws {
        let board = LinearSamples.board(workspaces: data.workspaces)
        // The board as wide as a large screen: its columns scroll sideways.
        let pages: [(String, LinearBoardView, LinearLayout, CGFloat, CGFloat)] = [
            ("board", board, .board, 1600, 900),
            ("list", board, .list, 1180, 1500),
            ("filtered", LinearSamples.filteredBoard(workspaces: data.workspaces), .board, 1600, 760),
            ("offline", LinearSamples.offlineBoard(workspaces: data.workspaces), .board, 1180, 760),
            ("empty", LinearSamples.emptyBoard, .board, 1180, 760),
        ]
        for (name, board, layout, width, height) in pages + [
            ("detail", board, .board, 1440, 1000), ("list-narrow", board, .list, 1000, 1100),
        ] {
            try write("window-linear-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, selection: .linear, title: "Linear", width: width, height: height) {
                    LinearPage(
                        board: board, layout: .constant(layout), workspaces: data.workspaces, picks: ["issue-MIR-151": 8],
                        opened: name == "detail" ? LinearSamples.opened(on: board) : nil
                    ) {
                        EmptyView()
                    }
                    .pageBody
                }
            }
        }
        try write("window-linear-choices-\(suffix).png", scheme: scheme, to: directory) {
            LinearChoicesSheet(workspaces: data.workspaces)
        }
        try write("window-linear-parts-\(suffix).png", scheme: scheme, to: directory) {
            LinearPartsSheet(workspaces: data.workspaces)
        }
    }
}

// MARK: - ⌘K chat

extension WindowPreviews {
    /// The chat over the overview: a new conversation with its project pills, a thread (user,
    /// Claude, tools) with the usage, « Message de suivi » off, a terminal session without
    /// messages yet, a launched request, and no conversation at all (usage unknown).
    @MainActor
    fileprivate static func renderChat(
        data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL
    ) throws {
        let now = WindowSample.now
        let conversations = ChatSamples.conversations(now: now)
        let messages = ChatSamples.messages(now: now)
        let usage = ChatSamples.usage(now: now)
        let portal = conversations[0]
        let terminal = conversations[5]
        let all = data.workspaces.map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) }
        var pick = ChatProjectPick(
            choices: Array(data.choices.prefix(3)), all: all, selected: data.choices[0].id,
            isPicked: false, isSearching: false, hasQuery: true, isLaunching: false
        )
        // « Lancer »'s editors: the project's first, then the others chosen in Réglages.
        pick.editors = ChatLaunchSamples.editors
        pick.folder = ChatFolderPick(sources: [IsolationSamples.source], choice: ChatFolderChoice())
        let launched = LaunchedRequest(
            text: "Afficher la version de l’app dans le pied de page", workspaceId: 8,
            workspaceName: "Mirador", at: now - WindowSample.minute, knownSessions: []
        )

        func panel(
            conversations: [ConversationView] = conversations,
            selection: ChatSelection,
            launched: LaunchedRequest? = nil,
            messages: [ChatMessageView] = [],
            usage: UsageView? = usage,
            usageMissing: String? = nil,
            modelLabel: String? = "Opus 5.5 · effort très élevé",
            composer: ChatComposerMode,
            draft: String = "",
            requests: [RequestView] = [],
            replySuggestion: String? = nil,
            changes: ConversationChangesView? = nil,
            showsChanges: Bool = false,
            find: ChatFind? = nil,
            isFocusView: Bool = false
        ) -> ChatPanel {
            ChatPanel(
                conversations: conversations,
                hasLoadedConversations: true,
                selection: selection,
                selected: selection.sessionId.flatMap { id in conversations.first { $0.sessionId == id } },
                launched: launched,
                messages: messages,
                isLoadingMessages: false,
                usage: usage,
                usageMissing: usageMissing,
                modelLabel: modelLabel,
                tokens: selection.sessionId == nil ? nil : data.snapshot.sessions.first?.tokens,
                opensIn: "Cursor",
                // As the chat does: the editor picked in « Lancer »'s list, else the project's.
                launchEditor: {
                    if case .newConversation(let pick) = composer { return pick.editor?.name ?? "Cursor" }
                    return "Cursor"
                }(),
                now: now,
                composer: composer,
                draft: .constant(draft),
                focusRequest: 0,
                actions: ChatActions(),
                links: selection.sessionId == nil || messages.isEmpty ? nil : ChatToolSamples.links(now: now),
                changes: changes,
                isChangesPanelOpen: showsChanges,
                find: find,
                isFocusView: isFocusView,
                tools: ChatComposerTools(info: ChatToolSamples.info(newSession: selection == .new)),
                requests: requests,
                replySuggestion: replySuggestion
            )
        }
        // « Réponse proposée » : Claude's turn is over and ends with « Fait / À valider / Suite ».
        var portalDone = conversations
        portalDone[0].state = .review
        portalDone[0].stateLabel = "À relire"
        let closing = ChatMessageView(
            id: "m11", role: .assistant,
            text: "Migration 014 appliquée sur la base de dev.\n\nFait — Scope `studio:read` ajouté, `GET /orders` protégé, migration 014 passée en dev.\nÀ valider — Ouvrir la liste des commandes avec le compte du studio.\nSuite — Écrire les tests e2e du studio.",
            detail: nil, at: now)
        // The portal's permission, answered in the conversation rather than in the notch.
        let portalRequests = data.snapshot.pending.filter { $0.kind == .permission }.prefix(1).map { request in
            var request = request
            request.sessionId = portal.sessionId
            return request
        }

        // « Sans workspace » chosen: the scratch folder rather than a project.
        var noWorkspace = pick
        noWorkspace.selected = nil
        noWorkspace.isNoWorkspace = true
        noWorkspace.noWorkspaceFolder = "~/Mirador"

        // « Lancer »'s list: Kiro picked for this one rather than Mirador.
        var inEditor = pick
        inEditor.launchPlace = .editor
        inEditor.editorId = "kiro"
        // The project's button: the user's turn (found, none chosen), then a search under way.
        var toChoose = pick
        toChoose.selected = nil
        var searching = toChoose
        searching.isSearching = true
        // Chosen by a click, in an isolated copy.
        var inCopy = pick
        inCopy.isPicked = true
        inCopy.folder = ChatFolderPick(sources: [IsolationSamples.source], choice: ChatFolderChoice(isIsolated: true))
        // The portal's session, run by Mirador: « Mirador » on its row, its terminal's state
        // under the composer.
        var hostedList = conversations
        hostedList[0].hosted = true
        hostedList[0].launchedInMirador = true
        hostedList[0].state = .running
        hostedList[0].stateLabel = "En cours"
        let hostedView = HostedSessionView(
            sessionId: portal.sessionId, running: true,
            statusLabel: "Lancée dans Mirador, arrêtée quand Mirador quitte", dialog: nil,
            screenTail: [], editorName: "Cursor", startedAt: now - 20 * WindowSample.minute)
        // Its first launch: Claude Code asks whether to trust the project's folder.
        var paidView = hostedView
        paidView.accountLabel = "API · DeepSeek"
        var trustView = hostedView
        trustView.dialog = TerminalDialogView(
            // The core's words (core/src/hosted/screen.rs).
            kind: .folderTrust, title: "Claude Code demande s’il peut faire confiance à ce dossier",
            detail: "Première session de Claude Code dans ce dossier : il demande si son contenu est sûr avant d’en lire les réglages. « Faire confiance au dossier » répond oui, comme dans un terminal ; sinon, arrêter la session.",
            actions: ["Faire confiance au dossier"], id: 1, prompt: [])
        // The session waits on its terminal's screen: « En attente », as for a request.
        var trustList = hostedList
        trustList[0].state = .waiting
        trustList[0].stateLabel = "En attente"
        // Ended on its own: how, and the terminal's last lines.
        var stoppedList = conversations
        stoppedList[0].launchedInMirador = true
        stoppedList[0].state = .idle
        stoppedList[0].stateLabel = "Au repos"
        var stoppedView = hostedView
        stoppedView.running = false
        stoppedView.statusLabel = "Claude Code s’est arrêté (code 1)."
        stoppedView.screenTail = ["Error: Invalid API key · Please run /login"]

        let twoDays = ChatSamples.twoDays(now: now)
        let changes = ChatSamples.changes(now: now)
        let find = ChatFind(
            query: "scope",
            hits: ["d3", "d4", "d11"].map { ConversationHit(messageId: $0, messagesFromEnd: 1) },
            current: "d11", searched: "scope")

        let shots: [(String, ChatPanel, String)] = [
            ("changes", panel(selection: .session(portal.sessionId), messages: twoDays,
                              composer: .followUp(isSending: false, outcome: nil), changes: changes, showsChanges: true), ""),
            ("find", panel(selection: .session(portal.sessionId), messages: twoDays,
                           composer: .followUp(isSending: false, outcome: nil), changes: changes, find: find), ""),
            ("focus", panel(selection: .session(portal.sessionId), messages: twoDays,
                            composer: .followUp(isSending: false, outcome: nil), changes: changes, isFocusView: true), ""),
            ("new", panel(selection: .new, composer: .newConversation(pick), draft: "Ajoute le scope studio au portail"),
             "Ajoute le scope studio au portail"),
            ("no-workspace", panel(selection: .new, composer: .newConversation(noWorkspace), draft: "Convertis ces factures en CSV"),
             "Convertis ces factures en CSV"),
            ("thread", panel(selection: .session(portal.sessionId), messages: messages,
                             composer: .followUp(isSending: false, outcome: nil), draft: "Lance aussi les tests e2e du studio."), ""),
            ("followup-off", panel(selection: .session(portal.sessionId), messages: messages, composer: .followUpOff), ""),
            ("images", panel(selection: .session(portal.sessionId), messages: Array(messages.prefix(2)),
                             composer: .followUp(isSending: false, outcome: nil)), ""),
            ("suggestion", panel(conversations: portalDone, selection: .session(portal.sessionId), messages: messages + [closing],
                                 composer: .followUp(isSending: false, outcome: nil),
                                 replySuggestion: "Ok, vas-y pour les tests e2e du studio, je regarde la liste de mon côté."), ""),
            ("request", panel(selection: .session(portal.sessionId), messages: messages,
                              composer: .followUp(isSending: false, outcome: nil), requests: portalRequests), ""),
            ("terminal", panel(selection: .session(terminal.sessionId), usage: nil,
                               usageMissing: "Quotas non relevés : « Connecter Claude Code » (Réglages › Intégrations) installe la ligne d'état qui les lit.",
                               composer: .terminal), ""),
            ("launched", panel(selection: .launched, launched: launched, composer: .launched), ""),
            ("launch-editor", panel(selection: .new, composer: .newConversation(inEditor), draft: "Ajoute le scope studio au portail"),
             "Ajoute le scope studio au portail"),
            ("project-choose", panel(selection: .new, composer: .newConversation(toChoose), draft: "Ajoute le scope studio au portail"),
             "Ajoute le scope studio au portail"),
            ("project-searching", panel(selection: .new, composer: .newConversation(searching), draft: "Ajoute le scope studio"),
             "Ajoute le scope studio"),
            ("project-copy", panel(selection: .new, composer: .newConversation(inCopy), draft: "Ajoute l’export PDF des tournées"),
             "Ajoute l’export PDF des tournées"),
            ("hosted", panel(conversations: hostedList, selection: .session(portal.sessionId), messages: messages,
                             composer: .hosted(ChatHostedState(view: hostedView)), draft: "Lance aussi les tests e2e du studio."), ""),
            ("hosted-api", panel(conversations: hostedList, selection: .session(portal.sessionId), messages: messages,
                                 composer: .hosted(ChatHostedState(view: paidView)), draft: ""), ""),
            ("hosted-dialog", panel(conversations: trustList, selection: .session(portal.sessionId), messages: Array(messages.prefix(1)),
                                    composer: .hosted(ChatHostedState(view: trustView))), ""),
            ("hosted-stopped", {
                var stopped = panel(conversations: stoppedList, selection: .session(portal.sessionId), messages: messages,
                                    composer: .hosted(ChatHostedState(view: stoppedView)))
                stopped.canContinueInMirador = true
                return stopped
            }(), ""),
            ("empty", panel(conversations: [], selection: .new, usage: nil,
                            composer: .newConversation(ChatProjectPick(
                                choices: [], all: all, selected: nil, isPicked: false,
                                isSearching: false, hasQuery: false, isLaunching: false))), ""),
        ]
        for (name, chat, draft) in shots {
            try write("window-chat-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, draft: draft, panel: chat)
            }
        }

        // The composer of a conversation in its own narrow window: the project's name stays.
        var longName = pick
        longName.choices[0].name = "Internationalisation de l’application"
        for (name, narrowPick) in [("narrow-new", pick), ("narrow-choose", toChoose), ("narrow-long", longName), ("narrow-copy", inCopy)] {
            try write("window-chat-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                VStack(alignment: .leading, spacing: 10) {
                    ChatComposerCard(
                        text: .constant("Ajoute le scope studio au portail"), placeholder: "", focusRequest: 0,
                        tools: ChatComposerTools(info: ChatToolSamples.info(newSession: true)), actions: ChatComposerActions(),
                        accessory: AnyView(ChatProjectChip(
                            pick: narrowPick, onPick: { _ in }, onPickNoWorkspace: {})),
                        onSubmit: {}, onEscape: {}
                    ) {
                        ChatLaunchButton(
                            place: narrowPick.launchPlace, editorName: narrowPick.editor?.name ?? "Cursor", help: "",
                            isEnabled: narrowPick.selected != nil, isSending: false, pick: narrowPick, action: {})
                    }
                    if let folder = narrowPick.folder, folder.isIsolated {
                        ChatCopyLine(pick: folder, projectName: narrowPick.current?.name ?? "", onChoose: { _ in })
                            .padding(.horizontal, 4)
                    }
                }
                .padding(Theme.Space.s3)
                .frame(width: ChatWindowSize.initial.width)
                .background(Palette.paper)
                .environment(\.chatIsNarrow, true)
                .environment(\.chatStaticRendering, true)
            }
        }

        // The list the project's button opens (a popover, drawn on its own): the projects found,
        // the others, « Sans workspace ».
        var menuPick = inCopy
        menuPick.noWorkspaceFolder = "~/Mirador"
        try write("window-chat-project-menu-\(suffix).png", scheme: scheme, to: directory) {
            ChatProjectMenu(pick: menuPick, onPick: { _ in }, onPickNoWorkspace: {})
                .background(Palette.panel)
                .padding(Theme.Space.s4)
                .background(Palette.paper)
        }

        // The list « Lancer »'s ⌄ opens (a popover, drawn on its own): Mirador by default; Kiro
        // picked, in a copy; no project yet (the editor of Réglages first, no copy); a project
        // without git.
        var kiroInCopy = inCopy
        kiroInCopy.launchPlace = .editor
        kiroInCopy.editorId = "kiro"
        var withoutGit = pick
        withoutGit.folder = ChatFolderPick(sources: [], choice: ChatFolderChoice())
        let launchMenus: [(ChatLaunchPlace, ChatProjectPick)] = [
            (.mirador, pick), (.editor, kiroInCopy), (.mirador, toChoose), (.mirador, withoutGit),
        ]
        try write("window-chat-launch-menu-\(suffix).png", scheme: scheme, to: directory) {
            HStack(alignment: .top, spacing: Theme.Space.s4) {
                ForEach(Array(launchMenus.enumerated()), id: \.offset) { _, menu in
                    ChatLaunchMenu(
                        place: menu.0, pick: menu.1, onChooseMirador: {}, onChooseEditor: { _ in }, onChooseFolder: { _ in })
                        .background(Palette.panel)
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                }
            }
            .padding(Theme.Space.s4)
            .background(Palette.paper)
        }
    }
}

/// « Lancer »'s editors in the previews: their icons come from the apps installed on this Mac.
enum ChatLaunchSamples {
    static let editors: [EditorView] = [
        EditorView(
            id: "cursor", name: "Cursor", family: .vsCode, installed: true, claudeExtension: true, canLaunch: true,
            bundleIdentifier: "com.todesktop.230313mzl4w4u92"),
        EditorView(
            id: "kiro", name: "Kiro", family: .vsCode, installed: true, claudeExtension: true, canLaunch: true,
            bundleIdentifier: "dev.kiro.desktop"),
        EditorView(
            id: "antigravity", name: "Antigravity", family: .vsCode, installed: true, claudeExtension: true,
            canLaunch: true, bundleIdentifier: "com.google.antigravity"),
    ]
}

// MARK: - Réglages

extension WindowPreviews {
    /// Réglages: each tab, a search with its results, a search that finds nothing, and the row a
    /// result leads to, lit up.
    @MainActor
    fileprivate static func renderSettings(
        data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL
    ) throws {
        let heights: [SettingsTab: CGFloat] = [
            .general: 1400, .notch: 1240, .workspaces: 1320, .cursor: 1120, .aiTools: 1900,
            .integrations: 760, .apiKeys: 1100, .picker: 760, .dictation: 820, .storage: 760, .rules: 640,
        ]
        for tab in SettingsTab.allCases {
            var state = SettingsSamples.state
            state.tab = tab
            try writeSettings("window-settings-\(tab.rawValue)-\(suffix).png", state: state, height: heights[tab] ?? 800, data: data, scheme: scheme, to: directory)
        }

        // « Mises à jour » as a check runs, downloads, waits, finds nothing or fails: the row and
        // its button, never a window; the sidebar notice once a version is on its way.
        var general = SettingsSamples.state
        general.tab = .general
        let updatePhases: [(String, AppUpdater.Phase)] = [
            ("checking", .checking), ("downloading", .downloading("0.3.0", progress: 0.42)),
            ("ready", .ready("0.3.0")), ("up-to-date", .upToDate), ("failed", .failed),
        ]
        for (name, phase) in updatePhases {
            AppUpdater.shared.showForPreview(phase, failure: phase == .failed ? "The network connection was lost." : nil)
            try writeSettings(
                "window-settings-updates-\(name)-\(suffix).png", state: general, height: 560, data: data,
                scheme: scheme, to: directory)
        }
        AppUpdater.shared.showForPreview(.idle)

        // « Thème de l’encoche : Clair »: the row and the picture under it.
        var lightNotch = SettingsSamples.state
        lightNotch.tab = .notch
        try writeSettings(
            "window-settings-notch-clear-\(suffix).png", state: lightNotch, height: heights[.notch] ?? 800, data: data,
            scheme: scheme, to: directory,
            model: SampleSettingsModel(
                settings: SampleSettingsModel.settings(notchAppearance: .light),
                integration: SampleSettingsModel.plain.integration, rules: []))

        if scheme == .light {
            // What a few searches find, to check the registry's words.
            let entries = SettingsIndex.entries(
                keys: SettingsSamples.keys, steps: SettingsSamples.steps, dictation: DictationSamples.setting,
                storage: SettingsSamples.storage.items,
                workspaces: data.workspaces, rules: SampleSettingsModel.plain.rules,
                oneOffFolders: SettingsSamples.oneOff.folders)
            for query in ["claude.md", "status", "jauge", "codex", "gemini", "openai", "désinstaller", "fait", "raccourci", "clé", "dock", "son", "haiku", "jev", "linear", "apple", "règle", "ecran", "imprimante", "bornes", "atelier", "pnpm", "ponctuel", "sans workspace", "sauvegarde", "dictée", "micro", "wispr", "superwhisper", "espace", "disque", "cache", "vider", "historique", "cleanupperioddays"] {
                let titles = SettingsIndex.search(query, in: entries).map { "\($0.tab.title) › \($0.title)" }
                print("Search « \(query) » → \(titles.isEmpty ? "nothing" : titles.joined(separator: ", "))")
            }
        }

        // Règles, « Ajouter » open: empty, then a pasted list.
        var adding = SettingsSamples.state
        adding.tab = .rules
        adding.addRules = SettingsSamples.addRules
        adding.addRules?.text = ""
        adding.addRules?.draft = nil
        try writeSettings("window-settings-rules-add-empty-\(suffix).png", state: adding, height: 900, data: data, scheme: scheme, to: directory)
        adding.addRules = SettingsSamples.addRules
        try writeSettings("window-settings-rules-add-\(suffix).png", state: adding, height: 1040, data: data, scheme: scheme, to: directory)

        // « Suivi des tâches dans STATUS.md » : its text unfolded; a rule of the user's own.
        var rule = SettingsSamples.state
        rule.tab = .aiTools
        rule.showsRuleText = true
        rule.highlight = .statusRule
        try writeSettings("window-settings-status-rule-\(suffix).png", state: rule, height: 1500, data: data, scheme: scheme, to: directory)
        rule.statusRule = StatusRuleSamples.personal
        rule.showsRuleText = false
        rule.highlight = nil
        try writeSettings("window-settings-status-rule-personal-\(suffix).png", state: rule, height: 1240, data: data, scheme: scheme, to: directory)

        var search = SettingsSamples.state
        search.query = "clé"
        try writeSettings("window-settings-search-\(suffix).png", state: search, height: 820, data: data, scheme: scheme, to: directory)

        search.query = "son"
        search.selectedResult = 0
        try writeSettings("window-settings-search-son-\(suffix).png", state: search, height: 520, data: data, scheme: scheme, to: directory)

        search.query = "ponctuel"
        search.selectedResult = nil
        try writeSettings("window-settings-search-ponctuel-\(suffix).png", state: search, height: 560, data: data, scheme: scheme, to: directory)

        // A result of that search, lit up in Workspaces.
        var oneOffLit = SettingsSamples.state
        oneOffLit.tab = .workspaces
        oneOffLit.highlight = .oneOffFolders
        try writeSettings("window-settings-oneoff-lit-\(suffix).png", state: oneOffLit, height: 1320, data: data, scheme: scheme, to: directory)

        search.query = "imprimante"
        search.selectedResult = nil
        try writeSettings("window-settings-search-empty-\(suffix).png", state: search, height: 440, data: data, scheme: scheme, to: directory)

        // A wide window: the tabs and the panels stay one block, centered.
        var wide = SettingsSamples.state
        wide.tab = .general
        try writeSettings("window-settings-wide-\(suffix).png", state: wide, height: 1000, width: 1600, data: data, scheme: scheme, to: directory)

        // The narrowest window (the page at its 560 pt minimum): the tabs wrap above the panels.
        if scheme == .light {
            var narrow = SettingsSamples.state
            narrow.tab = .picker
            try writeSettings("window-settings-narrow-\(suffix).png", state: narrow, height: 760, width: 800, data: data, scheme: scheme, to: directory)
            narrow.tab = .storage
            try writeSettings("window-settings-storage-narrow-\(suffix).png", state: narrow, height: 1180, width: 800, data: data, scheme: scheme, to: directory)
        }

        // « Enregistrer la clé » on Jev: the TypeSafe key lit up; an Anthropic key refused, kept
        // in its field; « Ajouter une clé » on Linear.
        var lit = SettingsSamples.state
        lit.tab = .apiKeys
        lit.highlight = .apiKey(.typeSafe)
        lit.keyErrors = [.anthropic: "Clé refusée par Anthropic : la clé n'est pas enregistrée."]
        lit.keyEditors = [
            .anthropic: ApiKeyEditorPreview(text: "sk-ant-exemple-0000"),
            .linear: ApiKeyEditorPreview(isFocused: false),
        ]
        try writeSettings("window-settings-apikeys-lit-\(suffix).png", state: lit, height: 1180, data: data, scheme: scheme, to: directory)

        // « Ajouter la clé » on Anthropic, its field focused; ElevenLabs checked by the core.
        var editing = SettingsSamples.state
        editing.tab = .apiKeys
        editing.keyEditors = [
            .anthropic: ApiKeyEditorPreview(),
            .elevenLabs: ApiKeyEditorPreview(text: "sk_9f2c0e7a1b3d4f5a6b7c8d9e", isChecking: true),
        ]
        try writeSettings("window-settings-apikeys-editing-\(suffix).png", state: editing, height: 1180, data: data, scheme: scheme, to: directory)

        // « Mode API » : two keys that pay for sessions, one of them « Compte par défaut », and
        // OpenRouter's models; then its list, open, asked for and refused.
        var paying = SettingsSamples.state
        paying.tab = .apiKeys
        paying.keys = SettingsSamples.payingKeys
        var paid = SampleSettingsModel.settings()
        paid.sessionAccount = "deepseek"
        paid.openrouterModels = Array(SettingsSamples.openRouter.choices.map(\.model).prefix(2))
        let paidModel = SampleSettingsModel(
            settings: paid, integration: SampleSettingsModel.plain.integration, rules: [])
        try writeSettings(
            "window-settings-apikeys-sessions-\(suffix).png", state: paying, height: 1320, data: data, scheme: scheme,
            to: directory, model: paidModel)
        try write("window-settings-apikeys-openrouter-\(suffix).png", scheme: scheme, to: directory) {
            HStack(alignment: .top, spacing: 24) {
                ForEach(Array([SettingsSamples.openRouter, nil, OpenRouterList(error: "OpenRouter injoignable.")].enumerated()), id: \.offset) {
                    OpenRouterModelList(list: $1, picked: []) { _ in }
                        .dropdownSurface()
                }
            }
            .padding(24)
            .environment(\.drawsFieldsAsText, true)
            .environment(\.drawsScrollsAsClips, true)
            .background(Palette.panel)
        }

        // « Stockage » : measuring the first time; then a period saved before these choices
        // (14 days), the images emptied, and a search result lit up.
        var measuring = SettingsSamples.state
        measuring.tab = .storage
        measuring.storage = nil
        try writeSettings("window-settings-storage-measuring-\(suffix).png", state: measuring, height: 760, data: data, scheme: scheme, to: directory)
        var storageLit = SettingsSamples.state
        storageLit.tab = .storage
        storageLit.storage = SettingsSamples.storageEmptied
        storageLit.highlight = .storage(.claudeConversations)
        try writeSettings(
            "window-settings-storage-lit-\(suffix).png", state: storageLit, height: 760, data: data, scheme: scheme, to: directory,
            model: SampleSettingsModel(
                settings: SampleSettingsModel.settings(historyDays: 14),
                integration: SampleSettingsModel.plain.integration, rules: []))

        // « Workspaces » with a long list: ten a page, « 1–10 sur 24 ‹ › » in the header; then a
        // search result on the third page, which that page shows lit up.
        var paged = SettingsSamples.state
        paged.tab = .workspaces
        try writeSettings(
            "window-settings-workspaces-paged-\(suffix).png", state: paged, height: 1320, data: data, scheme: scheme,
            to: directory, workspaces: WindowSample.manyWorkspaces)
        paged.highlight = .workspace(WindowSample.manyWorkspaces[22].id)
        try writeSettings(
            "window-settings-workspaces-paged-lit-\(suffix).png", state: paged, height: 900, data: data, scheme: scheme,
            to: directory, workspaces: WindowSample.manyWorkspaces)

        // « Enregistrer la clé » on ElevenLabs Scribe: its key lit up in Clés API, its editor open.
        if scheme == .light {
            var dictationKey = SettingsSamples.state
            dictationKey.tab = .apiKeys
            dictationKey.highlight = .apiKey(.elevenLabs)
            dictationKey.keyEditors = [.elevenLabs: ApiKeyEditorPreview()]
            try writeSettings("window-settings-dictation-key-lit-\(suffix).png", state: dictationKey, height: 1180, data: data, scheme: scheme, to: directory)
        }
    }

    @MainActor
    private static func writeSettings(
        _ name: String, state: SettingsPreviewState, height: CGFloat, width: CGFloat = 1180,
        data: WindowSample, scheme: ColorScheme, to directory: URL, model: SampleSettingsModel = .plain,
        workspaces: [WorkspaceView]? = nil
    ) throws {
        try write(name, scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .settings, title: "Réglages", width: width, height: height) {
                SettingsPage(
                    model: model,
                    workspaces: workspaces ?? data.workspaces + [WindowSample.suggested],
                    setAside: WindowSample.setAside,
                    onValidate: { _ in },
                    onIgnore: { _ in },
                    onRestore: { _ in },
                    onDetect: {},
                    preview: state
                )
                .pageBody
            }
        }
    }
}

/// The core's words for the keys and the cascade, as `ffi/src/keys.rs` sends them.
@MainActor
enum SettingsSamples {
    /// « Ajouter des règles », in the core's words: a list pasted for every project.
    static let addRules = AddRulesPreview(
        text: "pnpm *\ncargo test\nBash(git commit *)\nWebFetch(domain:docs.rs)\nWrite(docs/**)",
        targets: [
            RuleTargetView(
                title: "Tous les projets", file: "~/.claude/settings.json", fileLabel: "~/.claude/settings.json"),
        ],
        draft: RuleDraftView(
            rules: [
                RuleDraftLine(rule: "Bash(pnpm *)", state: .new, note: nil),
                RuleDraftLine(rule: "Bash(cargo test)", state: .new, note: "Cette commande exacte, sans autre option"),
                RuleDraftLine(rule: "Bash(git commit *)", state: .present, note: "Déjà là"),
                RuleDraftLine(rule: "WebFetch(domain:docs.rs)", state: .new, note: nil),
                RuleDraftLine(
                    rule: "Write(docs/**)", state: .invalid,
                    note: "Sans effet dans Claude Code : écrire Edit(docs/**)"),
            ],
            shown: 5, newCount: 3, addLabel: "Ajouter 3 règles", note: nil))

    static let keys: [ApiKeyView] = sessionKeys(saved: []) + [
        ApiKeyView(
            kind: .linear, name: "Linear",
            usage: "La page Linear",
            purpose: "Une clé ouvre un seul workspace Linear : une clé pour chacun.",
            saved: true, locked: false, status: "Connecté à Atelier Nord et Elouan.", isAbsent: false,
            whereToGet: "https://linear.app/settings/account/security"),
        ApiKeyView(
            kind: .typeSafe, name: "TypeSafe",
            usage: "Choix du projet, réponse proposée",
            purpose: "Jev reçoit la demande et la liste des workspaces ; avec « Réponse proposée », la fin du message de Claude.",
            saved: false, locked: true,
            status: "Clé dans le trousseau, accès refusé par macOS. « Réessayer » repose la question ; « Toujours autoriser » évite qu'elle revienne.", isAbsent: false,
            whereToGet: "https://console.typesafe.ai/keys"),
    ] + DictationSamples.keys

    /// The same, with three keys that can pay for a session.
    static let payingKeys: [ApiKeyView] =
        sessionKeys(saved: [.anthropic, .deepSeek, .openRouter]) + keys.filter { !$0.runsSessions }

    private static func sessionKeys(saved: Set<ApiKeyKind>) -> [ApiKeyView] {
        let billed = { (name: String) in
            "Ce qu'une session lit et écrit part chez \(name), qui la facture au token. Anthropic ne prend pas en charge Claude Code avec les modèles des autres."
        }
        let named: [(ApiKeyKind, String, String, String, String)] = [
            (.anthropic, "Anthropic", "anthropic", "Sessions, choix du projet, réponse proposée, relecture de la dictée",
             "Une session lancée avec cette clé est facturée au token."),
            (.deepSeek, "DeepSeek", "deepseek", "DeepSeek Flash, DeepSeek V4 Pro", billed("DeepSeek")),
            (.kimi, "Kimi", "kimi", "Kimi K3", billed("Kimi")),
            (.meta, "Meta", "meta", "Muse Wonder, Muse Spark, Muse Ember", billed("Meta")),
            (.zai, "Z.ai", "zai", "GLM-5.4, GLM-5.3 Flash", billed("Z.ai")),
            (.openRouter, "OpenRouter", "openrouter", "GPT, Mistral, Grok, Gemini et les autres",
             "Une clé pour les modèles de presque tous les fournisseurs, facturés au token."),
        ]
        return named.map { kind, name, account, usage, purpose in
            let isSaved = saved.contains(kind)
            return ApiKeyView(
                kind: kind, name: name, usage: usage, purpose: purpose, saved: isSaved, locked: false,
                status: isSaved ? "Enregistrée dans le trousseau." : "Aucune clé.", isAbsent: !isSaved,
                whereToGet: "https://example.com", runsSessions: true, account: account)
        }
    }

    /// A few lines of OpenRouter's list.
    static let openRouter: OpenRouterList = {
        let lines: [(String, String, String, String)] = [
            ("mistralai/mistral-large-4", "Mistral Large 4", "Mistral", "2 $ / 6 $"),
            ("openai/gpt-6.3-astra", "GPT-6.3 Astra", "OpenAI", "2 $ / 10 $"),
            ("openai/gpt-6.3-astra-mini", "GPT-6.3 Astra Mini", "OpenAI", "0,25 $ / 2 $"),
            ("x-ai/grok-4.7", "Grok 4.7", "xAI", "3 $ / 15 $"),
        ]
        return OpenRouterList(choices: lines.map { id, name, maker, price in
            OpenRouterChoice(
                model: OpenRouterModelView(id: id, name: name, context: 400_000), maker: maker, priceLabel: price)
        })
    }()

    /// The core's defaults, without a TypeSafe or Anthropic key, Claude Code installed.
    static let steps: [PickerStepView] = [
        PickerStepView(kind: .keywords, name: "Mots-clés", enabled: true, available: true,
                       detail: "Toujours en premier, sans réseau : nom, client, mots-clés et dossiers de chaque workspace.", isProblem: false),
        PickerStepView(kind: .apple, name: "Modèle d'Apple", enabled: false, available: true,
                       detail: "Sur le Mac, hors ligne : rien ne sort du Mac. Présélection quand il rejoint les mots-clés.", isProblem: false),
        PickerStepView(kind: .jev, name: "Jev (TypeSafe)", enabled: true, available: false,
                       detail: "Clé TypeSafe à enregistrer dans Clés API. Sans clé, rien n'est envoyé.", isProblem: true),
        PickerStepView(kind: .haiku, name: "Claude Haiku", enabled: true, available: true,
                       detail: "Sans clé Anthropic : par Claude Code (claude -p), quelques centaines de tokens sur l'abonnement. Présélection quand il rejoint les mots-clés ou Jev.", isProblem: false),
        PickerStepView(kind: .ollama, name: "Ollama", enabled: false, available: true,
                       detail: "Modèle local llama3.2:3b, servi par Ollama : rien ne sort de la machine. Présélection quand il rejoint une autre étape.", isProblem: false),
    ]

    /// « Dossiers ponctuels »: two folders, the default folder for « Sans workspace ».
    static let oneOff = OneOffSettingsView(
        folders: [
            OneOffFolderView(path: "~/Documents/outils/sauvegarde", label: "~/Documents/outils/sauvegarde"),
            OneOffFolderView(path: "~/Downloads", label: "~/Downloads"),
        ],
        scratchFolder: "~/Mirador", scratchIsDefault: true, defaultScratchFolder: "~/Mirador", editorName: "Cursor")

    /// The core's words without an Anthropic key, the TypeSafe key locked: nothing to send with.
    static let replySuggestion = ReplySuggestionSettingView(
        title: "Réponse proposée",
        detail: "À la fin d'un tour de Claude, une réponse courte en italique dans le champ ; Tab l'écrit, rien ne part sans ↩. Clé TypeSafe ou Anthropic à enregistrer dans Clés API. Sans clé, rien n'est envoyé.",
        available: false)

    /// « Stockage » as `ffi/src/storage.rs` sends it: a month of history, a week of pasted
    /// images, Linear's cache, and Claude Code's conversations, much heavier.
    static let storage = StorageReport(
        items: [
            StorageItemView(
                kind: .history, name: "Historique de Mirador", detail: "Demandes, sessions, workspaces et réglages",
                size: "6,8\u{a0}Mo", bytes: 6_800_000, purge: "Demandes réglées effacées après 30 jours",
                keepDays: 30, canClear: false, isMirador: true),
            StorageItemView(
                kind: .chatImages, name: "Images collées dans le chat", detail: "14 images",
                size: "3,2\u{a0}Mo", bytes: 3_200_000, purge: "Effacées après 7 jours",
                keepDays: 7, canClear: true, isMirador: true),
            StorageItemView(
                kind: .cache, name: "Cache de l'app", detail: "Pages et images déjà affichées ; il se reconstruit tout seul",
                size: "31\u{a0}Mo", bytes: 31_000_000, purge: "Pas de vidage automatique",
                keepDays: nil, canClear: true, isMirador: true),
            StorageItemView(
                kind: .claudeConversations, name: "Conversations de Claude Code",
                detail: "1284 conversations, lues par Mirador, gardées par Claude Code",
                size: "4,7\u{a0}Go", bytes: 4_700_000_000,
                purge: "Effacées par Claude Code après 30 jours sans activité (cleanupPeriodDays)",
                keepDays: 30, canClear: false, isMirador: false),
        ],
        miradorTotal: "41\u{a0}Mo")

    /// The same after « Vider » on the images, with a history kept 14 days.
    static var storageEmptied: StorageReport {
        var report = storage
        report.items[0].purge = "Demandes réglées effacées après 14 jours"
        report.items[1].detail = "0 image"
        report.items[1].size = "0\u{a0}o"
        report.items[1].bytes = 0
        report.miradorTotal = "38\u{a0}Mo"
        return report
    }

    /// « Outils d’IA » as `ffi/src/ai_tools.rs` sends it: Claude Code and Codex installed (their
    /// apps found by the core where this Mac has them), then the tools to come.
    static let aiTools: [AiToolView] = [
        AiToolView(
            id: "claude-code", name: "Claude Code", installed: true, upcoming: false, state: "Installé",
            role: "Ses demandes et ses questions arrivent dans l’encoche ; ses sessions se rangent par workspace et se suivent dans le chat.",
            folder: "~/.claude", appPath: "/Applications/Claude.app",
            bundleIdentifier: "com.anthropic.claudefordesktop"),
        AiToolView(
            id: "codex", name: "Codex", installed: false, upcoming: false, state: "Non installé",
            role: "Ses sessions s’affichent à côté de celles de Claude Code, en lecture seule : rien ne lui est envoyé.",
            folder: "~/.codex", appPath: nil, bundleIdentifier: "com.openai.codex"),
        AiToolView(
            id: "opencode", name: "OpenCode", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "gemini-cli", name: "Gemini CLI", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "cursor-agent", name: "Cursor Agent", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "mistral-vibe", name: "Mistral Vibe", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "kimi-code", name: "Kimi Code", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "grok-cli", name: "Grok CLI", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "hermes", name: "Hermes", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "muse-code", name: "Muse Code", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "devin", name: "Devin", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "fx", name: "fx", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "antigravity", name: "Antigravity", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
        AiToolView(
            id: "copilot-cli", name: "GitHub Copilot CLI", installed: false, upcoming: true, state: "À venir",
            role: nil, folder: nil, appPath: nil, bundleIdentifier: nil),
    ]

    /// The versions as `tool_updates` words them: one waiting, one updating, one that failed,
    /// one only the tool can tell.
    static let toolVersions: [ToolVersionView] = [
        ToolVersionView(
            id: "claude-code", state: .available, label: "Version 2.1.336, la 2.1.355 est disponible",
            note: nil, error: nil, canUpdate: true, updatable: true),
        ToolVersionView(
            id: "cursor-agent", state: .unknown, label: "Version 2025.09.18",
            note: "La version n’a pas changé. Cursor Agent répond : Already up to date", error: nil, canUpdate: true, updatable: true),
        ToolVersionView(
            id: "opencode", state: .updating, label: "Version 1.18.2, mise à jour vers la 1.19.6…",
            note: nil, error: nil, canUpdate: false, updatable: true),
        ToolVersionView(
            id: "copilot-cli", state: .failed, label: "Version 1.0.116, la 1.0.129 est disponible",
            note: nil, error: "La mise à jour a échoué : EACCES: permission denied", canUpdate: true, updatable: true),
        ToolVersionView(
            id: "gemini-cli", state: .available, label: "Version 0.21.0, la 0.22.4 est disponible",
            note: "Mirador ne sait pas mettre à jour cette copie de Gemini CLI : reprenez ce qui l’a installée.",
            error: nil, canUpdate: false, updatable: false),
    ]

    static var state: SettingsPreviewState {
        SettingsPreviewState(
            keys: keys, steps: steps, replySuggestion: replySuggestion, dictation: DictationSamples.setting,
            editors: WindowPreviews.sampleEditors, aiTools: aiTools, toolVersions: toolVersions, oneOff: oneOff, storage: storage)
    }
}
