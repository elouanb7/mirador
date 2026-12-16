import AppKit
import MiradorCore
import Observation
import SwiftUI

/// « Encoche détachée »: whether the notch's content also shows in a small window, to put
/// anywhere and on any screen. Opened from the notch (« Détacher », or pulled down), the foot of
/// the sidebar, the menu bar item, the Fenêtre menu or Réglages › Encoche, and kept across
/// launches. About this Mac's screens: UserDefaults, not the core's settings.
@MainActor
@Observable
final class NotchWindowSetting {
    static let shared = NotchWindowSetting()

    var isOpen: Bool = UserDefaults.standard.bool(forKey: NotchWindowSetting.key) {
        didSet {
            guard isOpen != oldValue else { return }
            UserDefaults.standard.set(isOpen, forKey: Self.key)
            onChange?(isOpen)
        }
    }

    /// Set by the app: shows or hides the window.
    @ObservationIgnored var onChange: ((Bool) -> Void)?
    /// Set by the app: puts the window under the pointer, then leaves it there.
    @ObservationIgnored var onPull: ((CGPoint) -> Void)?
    @ObservationIgnored var onDrop: (() -> Void)?

    /// The notch pulled by its head: the window, opened if it was not, follows the pointer.
    func pull(to pointer: CGPoint) {
        if !isOpen { isOpen = true }
        onPull?(pointer)
    }

    private static let key = "notch.floatingWindow"
}

/// The notch's content in a small window over the others, on every desktop and over full-screen
/// apps, without ever taking the focus. The user drops it where they want; it opens by itself
/// when a request arrives, folds to a capsule once there is nothing left to answer, and never
/// answers anything without a click, as the notch.
@MainActor
final class NotchWindowController: NSObject, NSWindowDelegate {
    private let model: AppModel
    private let state = NotchWindowState()
    private let panel = FloatingNotchPanel()
    private var place: NotchWindowPlace
    private var contentSize: CGSize = .zero
    /// The window is moved by the app, not by the user's drag.
    private var isPlacing = false
    private var foldTask: Task<Void, Never>?
    private var screenObserver: NSObjectProtocol?
    private let defaults: UserDefaults
    /// What the menu bar and the Dock leave of each screen; made up in the checks.
    private let screens: () -> [CGRect]

    /// « Refermer après une réponse », as the notch; nil: it stays open.
    var closeDelay: Duration? = .seconds(1)
    /// « Ouvrir Mirador », at the bottom of the open window.
    var onOpenWindow: (() -> Void)?

    init(
        model: AppModel, defaults: UserDefaults = .standard,
        screens: @escaping () -> [CGRect] = { NSScreen.screens.map(\.visibleFrame) }
    ) {
        self.model = model
        self.defaults = defaults
        self.screens = screens
        place = NotchWindowPlace.saved(in: defaults)
            ?? .initial(on: screens(), notchScreen: NotchController.notchScreen().visibleFrame)
        super.init()
        let root = NotchWindowRoot(model: model, state: state) { [weak self] action in
            self?.handle(action)
        } onSize: { [weak self] size in
            self?.contentSizeChanged(size)
        } onArrival: { [weak self] in
            self?.setExpanded(true)
        } onAnswerable: { [weak self] isAnswerable in
            self?.answerableChanged(isAnswerable)
        }
        let host = FirstClickHostingView(rootView: root)
        host.sizingOptions = []
        panel.contentView = host
        panel.delegate = self
        screenObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.layOut() }
        }
    }

    var window: NSWindow { panel }
    var isExpanded: Bool { state.isExpanded }

    /// `byUser`: just asked for. It opens whole, to be seen, then folds if nothing waits; at
    /// launch only what waits opens it.
    func show(byUser: Bool) {
        state.isExpanded = byUser || isAnswerable
        layOut()
        panel.orderFrontRegardless()
        if byUser { foldSoon() }
    }

    private var isAnswerable: Bool { model.notchRequests.contains { $0.kind != .notice } }

    /// How long the window stays open once shown by the user, with nothing to answer.
    private static let introduction: Duration = .seconds(4)

    private func foldSoon() {
        foldTask?.cancel()
        guard !isAnswerable else { return }
        foldTask = Task { [weak self] in
            try? await Task.sleep(for: Self.introduction)
            guard !Task.isCancelled, let self, !self.isAnswerable else { return }
            self.state.isExpanded = false
        }
    }

    /// Pulled out of the notch: its head under the pointer, until `drop`.
    func follow(_ pointer: CGPoint) {
        foldTask?.cancel()
        let width = contentSize.width > 0 ? contentSize.width : Theme.Size.notchWidthMax
        place = NotchWindowPlace(
            corner: CGPoint(x: pointer.x - width / 2, y: pointer.y + Self.grip), isRight: false, isBottom: false)
        layOut()
    }

    /// The pointer from the window's top edge while it is pulled: in the middle of its head.
    private static let grip: CGFloat = 24

    func drop() {
        settle()
        foldSoon()
    }

    func hide() {
        foldTask?.cancel()
        panel.orderOut(nil)
    }

    private func handle(_ action: NotchAction) {
        switch action {
        case .expand: setExpanded(true)
        case .collapse: setExpanded(false)
        case .allow(let id): model.allow(id)
        case .always(let id, let rule): model.allowAlways(id, rule: rule)
        case .deny(let id): model.deny(id)
        case .answer(let id, let answers): model.answer(id, answers)
        case .open(let id): model.openInEditor(id)
        case .terminal(let id, let action): model.answerTerminal(id, action: action)
        case .openWindow: onOpenWindow?()
        case .toggleFloatingWindow: NotchWindowSetting.shared.isOpen = false
        // The window is moved by the system's own drag.
        case .pullOut, .dropOut: break
        }
    }

    private func setExpanded(_ isExpanded: Bool) {
        foldTask?.cancel()
        state.isExpanded = isExpanded
    }

    /// Nothing left to answer: folded after the notch's delay. A request that comes meanwhile
    /// keeps it open.
    private func answerableChanged(_ isAnswerable: Bool) {
        foldTask?.cancel()
        guard !isAnswerable, state.isExpanded, let closeDelay else { return }
        foldTask = Task { [weak self] in
            try? await Task.sleep(for: closeDelay)
            guard !Task.isCancelled else { return }
            self?.state.isExpanded = false
        }
    }

    // MARK: Size and place

    private func contentSizeChanged(_ size: CGSize) {
        contentSize = size
        layOut()
    }

    /// The window around its content, held by its corner, whole on its screen.
    private func layOut() {
        let screen = place.screen(among: screens())
        state.availableHeight = screen.height - 2 * NotchWindowPlace.margin
        guard contentSize.width > 0, contentSize.height > 0 else { return }
        let frame = place.frame(for: contentSize, in: screen)
        guard frame != panel.frame else { return }
        isPlacing = true
        panel.setFrame(frame, display: true)
        isPlacing = false
        // The system draws it from the content's shape, which just changed.
        panel.invalidateShadow()
    }

    /// Dropped elsewhere: held by the corner nearest to the screen's, from where it opens.
    func windowDidMove(_ notification: Notification) {
        guard !isPlacing, panel.isVisible else { return }
        settle()
    }

    private func settle() {
        let center = CGPoint(x: panel.frame.midX, y: panel.frame.midY)
        let screen = NotchWindowPlace.nearest(to: center, among: screens())
        place = NotchWindowPlace(frame: panel.frame, in: screen)
        place.save(in: defaults)
        state.availableHeight = screen.height - 2 * NotchWindowPlace.margin
    }
}

/// What the floating window shows besides the core's state.
@MainActor
@Observable
final class NotchWindowState {
    var isExpanded = false
    /// The most the open window may measure on its screen.
    var availableHeight: CGFloat = NotchState.maxHeight
}

/// The corner the floating window is held by, in the screens' points: the window grows and
/// folds away from it, so a capsule left at the bottom right opens upwards and to the left.
struct NotchWindowPlace: Codable, Equatable {
    var corner: CGPoint
    var isRight: Bool
    var isBottom: Bool

    /// Between the window and the edges of its screen.
    static let margin: CGFloat = 8
    private static let key = "notch.floatingWindowPlace"

    init(corner: CGPoint, isRight: Bool, isBottom: Bool) {
        self.corner = corner
        self.isRight = isRight
        self.isBottom = isBottom
    }

    /// A window dropped at `frame`: its corner nearest to one of the screen's.
    init(frame: CGRect, in screen: CGRect) {
        isRight = frame.midX > screen.midX
        isBottom = frame.midY < screen.midY
        corner = CGPoint(x: isRight ? frame.maxX : frame.minX, y: isBottom ? frame.minY : frame.maxY)
    }

    /// The first time: the top right of a screen without the notch, which is in sight on its
    /// own; of the only one otherwise.
    static func initial(on screens: [CGRect], notchScreen: CGRect) -> NotchWindowPlace {
        let screen = screens.first { $0 != notchScreen } ?? notchScreen
        return NotchWindowPlace(
            corner: CGPoint(x: screen.maxX - 2 * margin, y: screen.maxY - 2 * margin), isRight: true, isBottom: false)
    }

    /// The screen the corner is on, else the nearest one: the window of an unplugged screen
    /// comes back to it once it is there again.
    func screen(among screens: [CGRect]) -> CGRect { Self.nearest(to: corner, among: screens) }

    static func nearest(to point: CGPoint, among screens: [CGRect]) -> CGRect {
        func distance(_ screen: CGRect) -> CGFloat {
            let x = min(max(point.x, screen.minX), screen.maxX), y = min(max(point.y, screen.minY), screen.maxY)
            return hypot(point.x - x, point.y - y)
        }
        return screens.min { distance($0) < distance($1) } ?? CGRect(x: 0, y: 0, width: 1440, height: 900)
    }

    /// The window's frame for a content of this size, whole on its screen.
    func frame(for size: CGSize, in screen: CGRect) -> CGRect {
        var origin = CGPoint(x: isRight ? corner.x - size.width : corner.x, y: isBottom ? corner.y : corner.y - size.height)
        origin.x = max(screen.minX, min(origin.x, screen.maxX - size.width))
        origin.y = max(screen.minY, min(origin.y, screen.maxY - size.height))
        return CGRect(x: origin.x.rounded(), y: origin.y.rounded(), width: size.width.rounded(.up), height: size.height.rounded(.up))
    }

    static func saved(in defaults: UserDefaults) -> NotchWindowPlace? {
        defaults.data(forKey: key).flatMap { try? JSONDecoder().decode(NotchWindowPlace.self, from: $0) }
    }

    func save(in defaults: UserDefaults) {
        if let data = try? JSONEncoder().encode(self) { defaults.set(data, forKey: Self.key) }
    }
}

/// Feeds the floating window from the model, and tells its controller its size, the requests
/// that arrive and when none is left to answer.
private struct NotchWindowRoot: View {
    let model: AppModel
    let state: NotchWindowState
    let onAction: (NotchAction) -> Void
    let onSize: (CGSize) -> Void
    let onArrival: () -> Void
    let onAnswerable: (Bool) -> Void

    /// Those of the conversation open in the chat are answered there.
    private var requests: [RequestView] { model.notchRequests }
    private var isAnswerable: Bool { requests.contains { $0.kind != .notice } }

    var body: some View {
        NotchView(
            pendingLabel: requests.count == model.snapshot.pending.count
                ? model.snapshot.pendingLabel : pendingCountLabel(count: UInt32(requests.count)),
            requests: requests,
            runningCount: model.snapshot.runningCount,
            geometry: NotchGeometry(hardwareNotchWidth: 0, notchHeight: 0),
            isExpanded: state.isExpanded,
            sessions: model.snapshot.sessions,
            availableHeight: state.availableHeight,
            isFloating: true,
            onAction: onAction
        )
        .fixedSize()
        .environment(\.requestContext, model.requestContextLoader)
        .onGeometryChange(for: CGSize.self) { $0.size } action: { onSize($0) }
        .onChange(of: requests.map(\.id)) { before, after in
            if after.contains(where: { !before.contains($0) }) { onArrival() }
        }
        .onChange(of: isAnswerable) { _, isAnswerable in onAnswerable(isAnswerable) }
        .contextMenu {
            Button(tr("Ouvrir Mirador")) { onAction(.openWindow) }
            Divider()
            Button(tr("Rattacher l’encoche")) { onAction(.toggleFloatingWindow) }
            Button(tr("Quitter Mirador")) { NSApp.terminate(nil) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

/// The notch's panel, freed from the screen's edge: moved by the user, under the menus, with the
/// system's shadow.
private final class FloatingNotchPanel: NotchPanel {
    override init() {
        super.init()
        level = .floating
        isMovable = true
        hasShadow = true
        title = tr("Mirador · demandes")
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
    }
}
