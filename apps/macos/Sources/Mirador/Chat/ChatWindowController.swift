import AppKit
import MiradorCore
import SwiftUI

/// The sizes of the detached conversation.
enum ChatWindowSize {
    static let initial = NSSize(width: 420, height: 640)
    static let minimum = NSSize(width: 360, height: 420)
    /// From this width, the conversations show beside the thread instead of in a menu.
    static let withList: CGFloat = 820
    /// From this width left to the thread, « Images et liens » goes beside it; over it below.
    static let withSidePanel: CGFloat = 760
    /// Below this width left to the thread, the rows under the composer stack.
    static let narrow: CGFloat = 560
    /// The window's three buttons, at the left of the header.
    static let buttonsWidth: CGFloat = 80
    static let buttonsHeight: CGFloat = 36
}

/// A window of detached conversations: small, over the editor while the user works there
/// (« Toujours au premier plan », on by default), on every desktop and over full-screen apps.
/// Clicking or writing in it leaves the editor the active app. `ChatWindows` decides what it
/// shows.
@MainActor
final class ChatWindowController: NSObject, NSWindowDelegate {
    let model: ChatWindowModel
    private weak var windows: ChatWindows?
    private(set) var window: NSWindow?

    init(model: ChatWindowModel, windows: ChatWindows, content: NSViewController) {
        self.model = model
        self.windows = windows
        super.init()
        window = makeWindow(content)
        applyPin()
    }

    var isVisible: Bool { window?.isVisible ?? false }
    var isKey: Bool { window?.isKeyWindow ?? false }

    /// `takesKeyboard`: false for the windows that come back at launch.
    func show(takesKeyboard: Bool = true) {
        guard let window else { return }
        if window.isMiniaturized { window.deminiaturize(nil) }
        if takesKeyboard { window.makeKeyAndOrderFront(nil) }
        // Over the active app's windows, Mirador being in the background.
        window.orderFrontRegardless()
    }

    func setPinned(_ isPinned: Bool) {
        if model.isPinnedOnTop != isPinned { model.setPinned(isPinned) }
        applyPin()
    }

    private func applyPin() {
        window?.level = model.isPinnedOnTop ? .floating : .normal
        // Kept in sight wherever the user goes; unpinned, it stays on its desktop as any window.
        window?.collectionBehavior = model.isPinnedOnTop
            ? [.canJoinAllSpaces, .fullScreenAuxiliary] : [.managed, .fullScreenAuxiliary]
    }

    /// Off the screen, not to come back.
    func closeForGood() {
        window?.delegate = nil
        window?.orderOut(nil)
        window?.contentViewController = nil
        window = nil
    }

    private func makeWindow(_ content: NSViewController) -> NSWindow {
        let window = ChatPanelWindow(
            contentRect: NSRect(origin: .zero, size: ChatWindowSize.initial),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView, .nonactivatingPanel],
            backing: .buffered, defer: false)
        window.contentViewController = content
        window.setContentSize(ChatWindowSize.initial)
        window.contentMinSize = ChatWindowSize.minimum
        window.title = tr("Conversation avec Claude")
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.titlebarSeparatorStyle = .none
        window.isReleasedWhenClosed = false
        window.hidesOnDeactivate = false
        window.becomesKeyOnlyIfNeeded = false
        window.allowsToolTipsWhenApplicationIsInactive = true
        window.tabbingMode = .disallowed
        window.delegate = self
        window.isPlacedFreely = windows?.hasOwnScreens ?? false
        return window
    }

    // MARK: Place

    /// Where the last one was; the first time, at the right of the screen in use, where it hides
    /// the code the least. A place no screen shows any more is not used.
    func place(frame: NSRect?) {
        guard let window else { return }
        let screens = windows?.screens() ?? []
        if let frame, frame.width >= ChatWindowSize.minimum.width, Self.isReachable(frame, on: screens) {
            window.setFrame(frame, display: false)
        } else if !window.setFrameUsingName(Self.oldAutosaveName) {
            guard let screen = screens.first else { return }
            window.setFrameOrigin(NSPoint(
                x: screen.maxX - window.frame.width - 24, y: screen.midY - window.frame.height / 2))
        }
    }

    /// Where 0.2.2 kept the place of its only window.
    private static let oldAutosaveName = "MiradorChatWindow"

    /// The size of `other`, its title under the pointer (a tab dropped at `point`), or a step
    /// down to the right of it.
    func place(beside other: NSWindow, at point: NSPoint?) {
        guard let window else { return }
        var frame = other.frame
        if let point {
            frame.origin = NSPoint(x: point.x - 120, y: point.y - frame.height + 20)
        } else {
            frame.origin = NSPoint(x: frame.minX + 28, y: frame.minY - 28)
        }
        let aimed = point ?? NSPoint(x: other.frame.midX, y: other.frame.midY)
        if let visible = windows?.screens().min(by: { $0.distance(to: aimed) < $1.distance(to: aimed) }) {
            frame.size.height = min(frame.height, visible.height)
            frame.size.width = min(frame.width, visible.width)
            frame.origin.x = min(max(frame.minX, visible.minX), visible.maxX - frame.width)
            frame.origin.y = min(max(frame.minY, visible.minY), visible.maxY - frame.height)
        }
        window.setFrame(frame, display: false)
    }

    /// Enough of its title bar on a screen to take it.
    private static func isReachable(_ frame: NSRect, on screens: [NSRect]) -> Bool {
        let bar = NSRect(x: frame.minX, y: frame.maxY - 40, width: frame.width, height: 40)
        return screens.contains { screen in
            let shown = screen.intersection(bar)
            return shown.width >= 80 && shown.height >= 20
        }
    }

    // MARK: NSWindowDelegate

    /// ⌘W or the red button: its conversations close, their drafts kept.
    func windowWillClose(_ notification: Notification) { windows?.windowClosed(self) }
    func windowDidBecomeKey(_ notification: Notification) { windows?.windowBecameKey(self, true) }
    func windowDidResignKey(_ notification: Notification) { windows?.windowBecameKey(self, false) }
    func windowDidMove(_ notification: Notification) { windows?.windowMoved(self) }
    func windowDidEndLiveResize(_ notification: Notification) { windows?.windowMoved(self) }
}

private extension NSRect {
    /// From the rectangle's edge, squared; 0 inside.
    func distance(to point: NSPoint) -> CGFloat {
        let x = max(minX - point.x, 0, point.x - maxX)
        let y = max(minY - point.y, 0, point.y - maxY)
        return x * x + y * y
    }
}

/// Takes the keyboard without making Mirador the active app. Échap is the chat's (a panel
/// closes on it).
private final class ChatPanelWindow: NSPanel {
    /// The checks' screens are none of the Mac's: AppKit leaves the window where it is put.
    var isPlacedFreely = false
    override func constrainFrameRect(_ frameRect: NSRect, to screen: NSScreen?) -> NSRect {
        isPlacedFreely ? frameRect : super.constrainFrameRect(frameRect, to: screen)
    }

    override var canBecomeKey: Bool { true }
    override func cancelOperation(_ sender: Any?) {}
}

/// The tab shown by a detached window, with what the main window gives it otherwise: the toasts,
/// the accent, « Renommer… ».
struct ChatWindowRoot<Model: WindowModel>: View {
    let model: Model
    let window: ChatWindowModel

    private var state: WindowState { window.selected }

    var body: some View {
        ZStack {
            Palette.paper
            if window.isVisible {
                ChatHost(model: model, state: state, window: window)
                    .background(ChatKeys { key in
                        key == .terminal ? state.chat.toggleTerminal(of: model) : state.chat.handle(key, in: window)
                    })
            }
        }
        .overlay { dropRing }
        .overlay(alignment: .bottom) { toastLayer }
        .ignoresSafeArea()
        .tint(Palette.run)
        .environment(\.sessionNaming, SessionNamingActions(model: model))
        .environment(\.sessionAlerts, SessionAlertActions(model: model))
        .environment(\.terminalModel, model as? any TerminalModel)
        .onChange(of: model.lastError) { _, error in
            if let error, window.isFront { state.show(WindowToast(message: error, tone: .error), for: 6) }
        }
    }

    /// A tab dragged over it would join it.
    private var dropRing: some View {
        RoundedRectangle(cornerRadius: 12, style: .continuous)
            .strokeBorder(Palette.focusRing, lineWidth: 2)
            .opacity(window.isDropTarget ? 1 : 0)
            .animation(.easeOut(duration: 0.12), value: window.isDropTarget)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    private var toastLayer: some View {
        ZStack {
            if let toast = state.toast {
                ToastView(toast: toast)
                    .id(toast.id)
                    .transition(.opacity.combined(with: .move(edge: .bottom)))
            }
        }
        .padding(.bottom, Theme.Space.s4)
        .padding(.horizontal, Theme.Space.s4)
        .animation(.easeOut(duration: 0.2), value: state.toast)
    }
}

/// As high as its content while there is room; then the content scrolls.
struct FittingScroll<Content: View>: View {
    @ViewBuilder var content: Content
    @State private var height: CGFloat = 0
    @Environment(\.chatStaticRendering) private var isStatic

    var body: some View {
        if isStatic {
            // Previews: the renderer cannot draw a scroll view.
            content
        } else {
            ScrollView {
                content.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            }
            .scrollBounceBehavior(.basedOnSize)
            .frame(maxHeight: height)
            .layoutPriority(1)
        }
    }
}
