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
    private var closeTask: Task<Void, Never>?
    /// Where the pointer rested when the notch closed by itself: until it moves, it does not
    /// open the notch again.
    private var pointerAtClosing: NSPoint?
    private var keyMonitor: Any?
    private var screenObserver: NSObjectProtocol?
    /// Around an island only: the pointer's moves and clicks outside Mirador's windows. macOS's
    /// island is above the notch and may receive them in its place.
    private var pointerMonitor: Any?
    private var isPointerInside = false
    /// Its window is being pulled out: the notch stays open until it is dropped, its head
    /// holding the gesture.
    private var isPulled = false
    /// What the notch shows, its shadow left out.
    private var contentSize: CGSize = .zero

    /// Réglages › Encoche: open on hover, and after how long.
    var openOnHover = true
    var hoverDelay: Duration = .milliseconds(400)
    /// « Refermer après une réponse » : how long after the last answer; nil: the notch stays
    /// open until the pointer leaves it.
    var closeDelay: Duration? = .seconds(1)
    /// « Ouvrir Mirador », at the bottom of the open notch.
    var onOpenWindow: (() -> Void)?
    /// Delay before leaving the open notch closes it.
    private static let leaveDelay: Duration = .milliseconds(300)
    /// Room for the open notch's shadow (drawn outside the view's size).
    private static let shadow = NotchView.shadowInsets

    /// The checks: a made-up screen, far from the real ones, instead of the notch's, and a
    /// made-up pointer.
    struct SampleScreen {
        var frame: NSRect
        var geometry = NotchGeometry(hardwareNotchWidth: 185, notchHeight: 32)
        var pointer: NSPoint
    }

    private(set) var sample: SampleScreen?

    init(model: AppModel, sample: SampleScreen? = nil) {
        self.model = model
        self.sample = sample
        let root = NotchRoot(model: model, state: state) { [weak self] action in
            self?.handle(action)
        } onHover: { [weak self] hovering in
            guard let self else { return }
            if self.state.geometry.isIsland { self.pointerMoved() } else { self.hoverChanged(hovering) }
        } onSize: { [weak self] size in
            self?.contentSizeChanged(size)
        } onAnswerable: { [weak self] isAnswerable in
            self?.answerableChanged(isAnswerable)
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

    var isExpanded: Bool { state.isExpanded }
    var window: NSWindow { panel }

    func handle(_ action: NotchAction) {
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
        case .toggleFloatingWindow:
            NotchWindowSetting.shared.isOpen.toggle()
            collapse()
        case .pullOut:
            isPulled = true
            NotchWindowSetting.shared.pull(to: pointer)
        case .dropOut:
            isPulled = false
            NotchWindowSetting.shared.onDrop?()
            collapse()
        }
    }

    private var pointer: NSPoint { sample?.pointer ?? NSEvent.mouseLocation }

    /// The checks move their pointer.
    func movePointer(to point: NSPoint, clicks: Bool = false) {
        sample?.pointer = point
        if clicks { pointerClicked() } else { pointerMoved() }
    }

    /// Around an island, the pointer's place says whether it is over the notch: going onto
    /// macOS's island, in the middle of it, does not leave it.
    private func pointerMoved() {
        guard state.geometry.isIsland else { return }
        let isInside = isOverNotch(pointer)
        guard isInside != isPointerInside else { return }
        isPointerInside = isInside
        // It did move: coming back to the same point opens the notch again.
        if !isInside { pointerAtClosing = nil }
        hoverChanged(isInside)
    }

    /// A click on macOS's island opens the notch, as one on a notch does.
    private func pointerClicked() {
        guard state.geometry.isIsland, !state.isExpanded, isOverNotch(pointer) else { return }
        expand()
    }

    private func isOverNotch(_ point: NSPoint) -> Bool {
        // One point more at the top: the pointer stops on the screen's very edge.
        NSRect(x: screenFrame.midX - contentSize.width / 2, y: screenFrame.maxY - contentSize.height,
               width: contentSize.width, height: contentSize.height + 1)
            .contains(point)
    }

    private func watchPointer(_ watches: Bool) {
        if watches, pointerMonitor == nil, sample == nil {
            pointerMonitor = NSEvent.addGlobalMonitorForEvents(matching: [.mouseMoved, .leftMouseDown]) { [weak self] event in
                let isClick = event.type == .leftMouseDown
                MainActor.assumeIsolated {
                    if isClick { self?.pointerClicked() } else { self?.pointerMoved() }
                }
            }
        } else if !watches, let monitor = pointerMonitor {
            NSEvent.removeMonitor(monitor)
            pointerMonitor = nil
            isPointerInside = false
        }
    }

    private func hoverChanged(_ hovering: Bool) {
        hoverTask?.cancel()
        if hovering, let pointerAtClosing {
            let pointer = pointer
            if hypot(pointer.x - pointerAtClosing.x, pointer.y - pointerAtClosing.y) < 3 { return }
            self.pointerAtClosing = nil
        }
        if hovering && !openOnHover { return }
        let delay = hovering ? hoverDelay : Self.leaveDelay
        hoverTask = Task { [weak self] in
            try? await Task.sleep(for: delay)
            guard !Task.isCancelled, let self else { return }
            if hovering { self.expand() } else { self.collapse() }
        }
    }

    /// The last request was answered (here, in the chat or in the editor) with the notch open:
    /// it goes back in after `closeDelay`, wherever the pointer is. A new request keeps it open.
    private func answerableChanged(_ isAnswerable: Bool) {
        closeTask?.cancel()
        guard !isAnswerable, state.isExpanded, let closeDelay else { return }
        closeTask = Task { [weak self] in
            try? await Task.sleep(for: closeDelay)
            guard !Task.isCancelled, let self else { return }
            self.hoverTask?.cancel()
            self.pointerAtClosing = self.pointer
            self.collapse()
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
        guard state.isExpanded, !isPulled else { return }
        // Opened again before the delay is over, the notch stays open.
        closeTask?.cancel()
        state.isExpanded = false
    }

    /// The view's size for the current state: grow at once, shrink once the animation is over.
    private func contentSizeChanged(_ size: CGSize) {
        contentSize = size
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
        if let sample {
            state.geometry = sample.geometry
            state.availableHeight = sample.frame.height - 90
            setPanelSize(CGSize(width: 300, height: 40))
            return
        }
        let screen = NotchController.notchScreen()
        state.geometry = NotchController.geometry(of: screen)
        watchPointer(state.geometry.isIsland)
        state.availableHeight = NotchController.availableHeight(on: screen)
        setPanelSize(panel.frame.size == .zero ? CGSize(width: 300, height: 40) : panel.frame.size)
    }

    /// Keeps the panel top-centered on its screen.
    private func setPanelSize(_ size: CGSize) {
        let screen = screenFrame
        let frame = NSRect(x: screen.midX - size.width / 2, y: screen.maxY - size.height,
                           width: size.width, height: size.height)
        panel.setFrame(frame.integral, display: true)
    }

    private var screenFrame: NSRect { sample?.frame ?? NotchController.notchScreen().frame }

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
    /// Whether something is left to answer from the notch, when it changes.
    let onAnswerable: (Bool) -> Void

    /// Those of the conversation open in the chat are answered there.
    private var requests: [RequestView] { model.notchRequests }
    /// A notice (« Claude attend un retour ») is answered in the editor: it does not count.
    private var isAnswerable: Bool { requests.contains { $0.kind != .notice } }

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
            hasFloatingWindow: NotchWindowSetting.shared.isOpen,
            onAction: onAction
        )
        .fixedSize()
        .environment(\.requestContext, model.requestContextLoader)
        .onHover(perform: onHover)
        .onGeometryChange(for: CGSize.self) { $0.size } action: { onSize($0) }
        .onChange(of: isAnswerable) { _, isAnswerable in onAnswerable(isAnswerable) }
        .contextMenu {
            Toggle(tr("Encoche détachée"), isOn: Bindable(NotchWindowSetting.shared).isOpen)
            Divider()
            Button(tr("Quitter Mirador")) { NSApp.terminate(nil) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }
}

/// Borderless, non-activating: clicking a button in the notch leaves the current app in front.
class NotchPanel: NSPanel {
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
