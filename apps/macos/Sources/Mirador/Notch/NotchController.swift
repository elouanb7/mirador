import AppKit
import MiradorCore
import Observation
import SwiftUI

/// The notch's window: a borderless panel that never takes the focus, sitting on the hardware
/// notch (or at the top center of the main screen on a Mac without one).
///
/// The panel is only as big as what it shows: collapsed, it covers the notch and its wings and
/// nothing of the menu bar; it grows before the notch opens and shrinks after it has closed.
@MainActor
final class NotchController {
    private let model: AppModel
    private let state = NotchState()
    private let panel = NotchPanel()
    private var hoverTask: Task<Void, Never>?
    private var shrinkTask: Task<Void, Never>?
    private var keyMonitor: Any?
    private var screenObserver: NSObjectProtocol?

    /// Réglages › Encoche: open on hover, and after how long.
    var openOnHover = true
    var hoverDelay: Duration = .milliseconds(400)
    /// « Ouvrir Mirador », at the bottom of the open notch.
    var onOpenWindow: (() -> Void)?
    /// Delay before leaving the open notch closes it.
    private static let leaveDelay: Duration = .milliseconds(300)
    /// Room for the open notch's shadow (drawn outside the view's size).
    private static let shadow = NotchView.shadowInsets

    init(model: AppModel) {
        self.model = model
        let root = NotchRoot(model: model, state: state) { [weak self] action in
            self?.handle(action)
        } onHover: { [weak self] hovering in
            self?.hoverChanged(hovering)
        } onSize: { [weak self] size in
            self?.contentSizeChanged(size)
        }
        let host = FirstClickHostingView(rootView: root)
        host.sizingOptions = []
        panel.contentView = host
        updateGeometry()
        panel.orderFrontRegardless()

        screenObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.updateGeometry() }
        }
        keyMonitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard event.keyCode == 53, let self, self.state.isExpanded else { return event }
            self.collapse()
            return nil
        }
    }

    private func handle(_ action: NotchAction) {
        switch action {
        case .expand: expand()
        case .collapse: collapse()
        case .allow(let id): model.allow(id)
        case .always(let id, let rule): model.allowAlways(id, rule: rule)
        case .deny(let id): model.deny(id)
        case .answer(let id, let answers): model.answer(id, answers)
        case .open(let id):
            model.openInEditor(id)
            collapse()
        case .terminal(let id, let action): model.answerTerminal(id, action: action)
        case .openWindow:
            onOpenWindow?()
            collapse()
        }
    }

    private func hoverChanged(_ hovering: Bool) {
        hoverTask?.cancel()
        if hovering && !openOnHover { return }
        let delay = hovering ? hoverDelay : Self.leaveDelay
        hoverTask = Task { [weak self] in
            try? await Task.sleep(for: delay)
            guard !Task.isCancelled, let self else { return }
            if hovering { self.expand() } else { self.collapse() }
        }
    }

    private func expand() {
        guard !state.isExpanded else { return }
        shrinkTask?.cancel()
        // Grow the panel first, so the notch has room to open.
        setPanelSize(CGSize(width: NotchState.maxWidth + Self.shadow.leading + Self.shadow.trailing,
                            height: min(NotchState.maxHeight, state.availableHeight) + Self.shadow.bottom))
        panel.contentView?.layoutSubtreeIfNeeded()
        // Open on the next turn, once the bigger panel is laid out: otherwise the spring also
        // animates the re-centering, and the notch seems to come from the left.
        DispatchQueue.main.async { [weak self] in
            self?.state.isExpanded = true
        }
    }

    private func collapse() {
        guard state.isExpanded else { return }
        state.isExpanded = false
    }

    /// The view's size for the current state: grow at once, shrink once the animation is over.
    private func contentSizeChanged(_ size: CGSize) {
        let shadow = state.isExpanded ? Self.shadow : EdgeInsets()
        let wanted = CGSize(width: size.width + shadow.leading + shadow.trailing,
                            height: size.height + shadow.bottom)
        let current = panel.frame.size
        shrinkTask?.cancel()
        // Each side that grows grows at once (a taller notch that is also narrower used to wait,
        // its shadow cut flat at the panel's edge); what shrinks waits for the animation.
        let grown = CGSize(width: max(wanted.width, current.width),
                           height: max(wanted.height, current.height))
        if grown != current {
            setPanelSize(grown)
        }
        // Open, the panel only grows: shrinking it under the notch after an answer cut the
        // shadow for a moment. Its transparent rest lets clicks through; it shrinks once closed.
        if state.isExpanded { return }
        if grown != wanted {
            shrinkTask = Task { [weak self] in
                try? await Task.sleep(for: .milliseconds(450))
                guard !Task.isCancelled else { return }
                self?.setPanelSize(wanted)
            }
        }
    }

    private func updateGeometry() {
        let screen = NotchController.notchScreen()
        state.geometry = NotchController.geometry(of: screen)
        state.availableHeight = NotchController.availableHeight(on: screen)
        setPanelSize(panel.frame.size == .zero ? CGSize(width: 300, height: 40) : panel.frame.size)
    }

    /// Keeps the panel top-centered on its screen.
    private func setPanelSize(_ size: CGSize) {
        let screen = NotchController.notchScreen().frame
        let frame = NSRect(x: screen.midX - size.width / 2, y: screen.maxY - size.height,
                           width: size.width, height: size.height)
        panel.setFrame(frame.integral, display: true)
    }

    /// The built-in screen when it has a notch, else the main screen.
    static func notchScreen() -> NSScreen {
        NSScreen.screens.first { $0.safeAreaInsets.top > 0 } ?? NSScreen.main ?? NSScreen.screens[0]
    }

    /// The most the open notch may measure: from the top of its screen down to the Dock (the
    /// bottom of `visibleFrame`), less a margin. Past it, the requests become a queue.
    static func availableHeight(on screen: NSScreen) -> CGFloat {
        screen.frame.maxY - screen.visibleFrame.minY - availableMargin
    }

    private static let availableMargin: CGFloat = 8

    static func geometry(of screen: NSScreen) -> NotchGeometry {
        if let left = screen.auxiliaryTopLeftArea, let right = screen.auxiliaryTopRightArea {
            let width = screen.frame.width - left.width - right.width
            return NotchGeometry(hardwareNotchWidth: width, notchHeight: screen.safeAreaInsets.top)
        }
        return NotchGeometry(hardwareNotchWidth: 0, notchHeight: NSStatusBar.system.thickness)
    }
}

/// What the notch shows besides the core's state.
@MainActor
@Observable
final class NotchState {
    var isExpanded = false
    var geometry = NotchGeometry(hardwareNotchWidth: 0, notchHeight: 24)
    /// The most the open notch may measure on its screen (`NotchController.availableHeight`).
    var availableHeight: CGFloat = NotchState.maxHeight

    /// The open notch's largest size (charter: 560 wide at most).
    static let maxWidth: CGFloat = 560
    static let maxHeight: CGFloat = 640
}

/// Hosts the notch view, feeds it the model, and reports hover and size to the controller.
struct NotchRoot: View {
    let model: AppModel
    let state: NotchState
    let onAction: (NotchAction) -> Void
    let onHover: (Bool) -> Void
    let onSize: (CGSize) -> Void

    /// Those of the conversation open in the chat are answered there.
    private var requests: [RequestView] { model.notchRequests }

    var body: some View {
        NotchView(
            pendingLabel: requests.count == model.snapshot.pending.count
                ? model.snapshot.pendingLabel : pendingCountLabel(count: UInt32(requests.count)),
            requests: requests,
            runningCount: model.snapshot.runningCount,
            geometry: state.geometry,
            isExpanded: state.isExpanded,
            sessions: model.snapshot.sessions,
            availableHeight: state.availableHeight,
            onAction: onAction
        )
        .fixedSize()
        .environment(\.requestContext, model.requestContextLoader)
        .onHover(perform: onHover)
        .onGeometryChange(for: CGSize.self) { $0.size } action: { onSize($0) }
        .contextMenu {
            Button(tr("Quitter Mirador")) { NSApp.terminate(nil) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }
}

/// Borderless, non-activating: clicking a button in the notch leaves the current app in front.
final class NotchPanel: NSPanel {
    init() {
        super.init(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel],
                   backing: .buffered, defer: false)
        isFloatingPanel = true
        level = .statusBar
        backgroundColor = .clear
        isOpaque = false
        hasShadow = false
        isMovable = false
        hidesOnDeactivate = false
        becomesKeyOnlyIfNeeded = true
        // The « Toujours » button explains its rule in a tooltip, while another app is active.
        allowsToolTipsWhenApplicationIsInactive = true
        collectionBehavior = [.canJoinAllSpaces, .stationary, .fullScreenAuxiliary, .ignoresCycle]
    }

    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { false }
}

/// The notch answers the first click: no click is lost to activating a window first.
final class FirstClickHostingView<Content: View>: NSHostingView<Content> {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}
