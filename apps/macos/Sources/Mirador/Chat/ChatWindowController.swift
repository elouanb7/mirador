import AppKit
import MiradorCore
import SwiftUI

/// What the chat asks of the app to live in a window of its own.
@MainActor
protocol ChatWindowPresenter: AnyObject {
    /// The detached conversation in front, with the keyboard.
    func showChatWindow()
    func hideChatWindow()
    /// « Toujours au premier plan » changed.
    func applyChatWindowPin()
    /// The main window in front (« Réintégrer », the pages of Réglages the chat points at).
    func showMainWindow()
    /// Whether the detached window has the keyboard.
    var isChatWindowKey: Bool { get }
}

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

/// The conversation detached from the main window: a small window that stays over the editor
/// while the user works there (« Toujours au premier plan », on by default), on every desktop
/// and over full-screen apps. Clicking or writing in it leaves the editor the active app. It
/// shows the same chat as the main window, whose state it shares: never two at once.
@MainActor
final class ChatWindowController: NSObject, NSWindowDelegate {
    private let chat: ChatState
    private let makeContent: () -> NSViewController
    /// The window was closed (⌘W, its red button), or the chat went back to the main window.
    private let onHide: () -> Void
    /// Its place and size come back the next time; not in the checks.
    private let remembersFrame: Bool
    private(set) var window: NSWindow?
    private var isClosing = false

    private static let autosaveName = "MiradorChatWindow"

    init(
        chat: ChatState, remembersFrame: Bool = true, onHide: @escaping () -> Void = {},
        content: @escaping () -> NSViewController
    ) {
        self.chat = chat
        self.remembersFrame = remembersFrame
        self.onHide = onHide
        makeContent = content
        super.init()
    }

    var isVisible: Bool { window?.isVisible ?? false }
    var isKey: Bool { window?.isKeyWindow ?? false }

    func show() {
        let window = self.window ?? makeWindow()
        self.window = window
        applyPin()
        if window.isMiniaturized { window.deminiaturize(nil) }
        window.makeKeyAndOrderFront(nil)
        // Over the active app's windows, Mirador being in the background.
        window.orderFrontRegardless()
    }

    func hide() {
        guard isVisible, !isClosing else { return }
        window?.orderOut(nil)
        chat.isWindowKey = false
        onHide()
    }

    func applyPin() {
        guard let window else { return }
        window.level = chat.isPinnedOnTop ? .floating : .normal
        // Kept in sight wherever the user goes; unpinned, it stays on its desktop as any window.
        window.collectionBehavior = chat.isPinnedOnTop
            ? [.canJoinAllSpaces, .fullScreenAuxiliary] : [.managed, .fullScreenAuxiliary]
    }

    private func makeWindow() -> NSWindow {
        let window = ChatPanelWindow(
            contentRect: NSRect(origin: .zero, size: ChatWindowSize.initial),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView, .nonactivatingPanel],
            backing: .buffered, defer: false)
        window.contentViewController = makeContent()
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
        if remembersFrame {
            if !window.setFrameUsingName(Self.autosaveName) { Self.placeAtRight(window) }
            window.setFrameAutosaveName(Self.autosaveName)
        }
        return window
    }

    /// The first time: at the right of the screen in use, where it hides the code the least.
    private static func placeAtRight(_ window: NSWindow) {
        guard let screen = (NSScreen.main ?? NSScreen.screens.first)?.visibleFrame else { return }
        window.setFrameOrigin(NSPoint(
            x: screen.maxX - window.frame.width - 24, y: screen.midY - window.frame.height / 2))
    }

    // MARK: NSWindowDelegate

    /// ⌘W or the red button: the chat closes, its drafts kept; ⌘K opens it again in this window.
    func windowWillClose(_ notification: Notification) {
        chat.isWindowKey = false
        isClosing = true
        chat.close()
        isClosing = false
        // Once it is off the screen.
        DispatchQueue.main.async { [onHide] in onHide() }
    }

    func windowDidBecomeKey(_ notification: Notification) { chat.isWindowKey = true }
    func windowDidResignKey(_ notification: Notification) { chat.isWindowKey = false }
}

/// Takes the keyboard without making Mirador the active app. Échap is the chat's (a panel
/// closes on it).
private final class ChatPanelWindow: NSPanel {
    override var canBecomeKey: Bool { true }
    override func cancelOperation(_ sender: Any?) {}
}

/// The chat in its own window, with what the main window gives it otherwise: the toasts, the
/// accent, « Renommer… ».
struct ChatWindowRoot<Model: WindowModel>: View {
    let model: Model
    @Bindable var state: WindowState

    var body: some View {
        ZStack {
            Palette.paper
            if state.chat.isOpen, state.chat.isDetached {
                ChatHost(model: model, state: state)
                    .background(ChatKeys { state.chat.handle($0) })
            }
        }
        .overlay(alignment: .bottom) { toastLayer }
        .ignoresSafeArea()
        .tint(Palette.run)
        .environment(\.sessionNaming, SessionNamingActions(model: model))
        .onChange(of: state.chat.isOpen) { _, isOpen in
            if !isOpen { state.forgetPickWithoutDraft() }
        }
        .onChange(of: model.lastError) { _, error in
            if let error { state.show(WindowToast(message: error, tone: .error), for: 6, in: .both) }
        }
    }

    private var toastLayer: some View {
        ZStack {
            if let toast = state.toast, state.toastPlace != .main {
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
