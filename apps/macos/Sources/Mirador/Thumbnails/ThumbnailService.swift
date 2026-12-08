import AppKit
import MiradorCore
import Observation
import ScreenCaptureKit

/// Live thumbnails of the editor's windows (Réglages › « Vignettes en direct », cahier des
/// charges V2): a small picture of each Cursor window next to its workspace, taken with
/// ScreenCaptureKit every 2 s while Mirador's main window is on screen, never otherwise.
///
/// - Which window shows which workspace: the core decides (`matchEditorWindows`), from the
///   window titles (and, with the Accessibility permission, the file each window shows).
/// - Only what the page shows is captured: every matched window on « Vue d'ensemble », one on a
///   workspace's page, none elsewhere.
/// - The window list comes from CoreGraphics (about 20 ms); ScreenCaptureKit's own list (about
///   300 ms with many windows open) is read only when a new editor window shows up.
@MainActor
@Observable
final class ThumbnailService {
    static let shared = ThumbnailService()

    /// One picture of an editor window.
    struct Thumbnail {
        let image: CGImage
        let capturedAt: Date
        /// The window it shows.
        var windowId: CGWindowID = 0
        /// The editor showing it (« Cursor », « Windsurf »).
        var editorName: String = "Cursor"
        /// The folder the window shows when it is one folder of the workspace opened alone
        /// (« nord-connect » of « Infra »).
        var folderAloneName: String?

        /// Width over height, kept between a tall and a very wide window.
        var aspectRatio: CGFloat {
            guard image.height > 0 else { return 16 / 10 }
            return min(max(CGFloat(image.width) / CGFloat(image.height), 1.2), 2.4)
        }
    }

    /// Latest picture of each workspace's window, by workspace id.
    private(set) var thumbnails: [Int64: Thumbnail] = [:]
    /// The folder opened alone of a workspace whose window shows only that folder (its path):
    /// « Ouvrir dans Cursor » opens it, which brings that window back instead of opening the
    /// whole `.code-workspace` in a new one.
    private(set) var foldersAlone: [Int64: String] = [:]
    /// The workspaces an editor window shows now, pictured or not (« ouvert » in the overview,
    /// and first in its list). Known while the thumbnails run.
    private(set) var openWorkspaces: Set<Int64> = []

    /// Refresh period (cahier des charges: 2 s).
    static let interval: Duration = .seconds(2)
    /// Width of a captured picture, in pixels: enough for a card or the top of a page on a
    /// Retina screen, small enough to stay cheap.
    static let maxPixelWidth: CGFloat = 720
    /// Smaller windows are the editor's panels and bars, not its main windows.
    nonisolated static let minimumWindowSize = CGSize(width: 320, height: 200)
    /// A picture more see-through than this shows a window mid-animation (shrinking into the
    /// Dock, growing back out of it). An editor window at rest is opaque but for its rounded
    /// corners: 0.3 to 2 % of the picture on this Mac, against 18 to 79 % mid-animation.
    nonisolated static let maxClearShare = 0.08

    @ObservationIgnored private weak var model: AppModel?
    @ObservationIgnored private weak var window: NSWindow?
    /// The page the main window shows.
    @ObservationIgnored private var destination: () -> WindowDestination? = { nil }
    @ObservationIgnored private var observers: [NSObjectProtocol] = []
    @ObservationIgnored private var loop: Task<Void, Never>?
    /// ScreenCaptureKit's windows of the editor, by window number.
    @ObservationIgnored private var captureWindows: [CGWindowID: SCWindow] = [:]
    @ObservationIgnored private var isPreview = false

    private init() {}

    // MARK: Wiring

    /// Called once with the main window: thumbnails follow its visibility, the page it shows and
    /// the setting.
    func attach(window: NSWindow, model: AppModel, destination: @escaping () -> WindowDestination?) {
        self.window = window
        self.model = model
        self.destination = destination
        let center = NotificationCenter.default
        for observer in observers { center.removeObserver(observer) }
        let names: [(Notification.Name, AnyObject?)] = [
            (NSWindow.didChangeOcclusionStateNotification, window),
            (NSWindow.willCloseNotification, window),
            (NSWindow.didMiniaturizeNotification, window),
            (NSWindow.didDeminiaturizeNotification, window),
            // Back from System Settings: the permission may have changed. And only while Mirador
            // is the active app (see `isWindowOnScreen`).
            (NSApplication.didBecomeActiveNotification, nil),
            (NSApplication.didResignActiveNotification, nil),
        ]
        observers = names.map { name, object in
            center.addObserver(forName: name, object: object, queue: .main) { [weak self] _ in
                // After the change: at `willClose` the window is still visible.
                Task { @MainActor in self?.update() }
            }
        }
        observeModel()
        update()
    }

    /// Re-runs `update` whenever the setting, the editor or the page changes.
    private func observeModel() {
        withObservationTracking {
            _ = model?.settings?.liveThumbnails
            _ = model?.settings?.editor
            _ = destination()
        } onChange: { [weak self] in
            Task { @MainActor in
                self?.update()
                self?.observeModel()
            }
        }
    }

    // MARK: State

    /// The setting is on: thumbnails may show.
    var isEnabled: Bool {
        isPreview || (model?.settings?.liveThumbnails ?? false)
    }

    /// Mirador's main window is on screen: shown, not minimized, not hidden behind others.
    /// Only while Mirador is the active app too: Mission Control (F3) shows every window, and
    /// capturing the editor's windows during its animation made it stutter.
    private var isWindowOnScreen: Bool {
        guard let window, window.isVisible, !window.isMiniaturized, !NSApp.isHidden,
              NSApp.isActive else { return false }
        return window.occlusionState.contains(.visible)
    }

    /// The workspaces whose thumbnail the page shows; nil: every workspace (the overview).
    private enum Wanted {
        case all
        case only(Int64)
        case none
    }

    private var wanted: Wanted {
        switch destination() ?? .overview {
        case .overview: .all
        case .workspace(let id): .only(id)
        default: .none
        }
    }

    /// Starts or stops the 2 s loop.
    private func update() {
        guard !isPreview else { return }
        guard isEnabled, ScreenRecording.isAllowed else {
            stop()
            if !thumbnails.isEmpty { thumbnails = [:] }
            if !openWorkspaces.isEmpty { openWorkspaces = [] }
            captureWindows = [:]
            return
        }
        let needed: Bool = switch wanted {
        case .none: false
        default: true
        }
        if needed, isWindowOnScreen {
            start()
        } else {
            stop()
        }
    }

    private func start() {
        guard loop == nil else { return }
        loop = Task { [weak self] in
            while !Task.isCancelled {
                await self?.refresh()
                try? await Task.sleep(for: Self.interval)
            }
        }
    }

    private func stop() {
        loop?.cancel()
        loop = nil
    }

    /// The workspaces shown in an editor window now. Those that opened or closed are seen open
    /// now by the core: one just closed stays among the recent ones in the lists instead of
    /// going back to its old place.
    private func setOpenWorkspaces(_ open: Set<Int64>, core: MiradorCore) {
        guard open != openWorkspaces else { return }
        let changed = Array(open.symmetricDifference(openWorkspaces))
        openWorkspaces = open
        Task.detached { try? core.markWorkspacesSeenOpen(ids: changed) }
    }

    // MARK: Capture

    /// One editor window from CoreGraphics' list.
    private struct ListedWindow: Sendable {
        let id: CGWindowID
        let title: String
        let frame: CGRect
        let pid: pid_t
    }

    /// A running editor whose windows are watched.
    private struct RunningEditor: Sendable {
        let pid: pid_t
        let id: String
        let name: String
    }

    private func refresh() async {
        guard let model, let core = model.core else { return }
        // Every editor chosen at setup (Cursor, Windsurf, Kiro…) that runs now.
        let running: [RunningEditor] = core.watchedEditors().compactMap { editor in
            guard let bundle = editor.bundleIdentifier,
                  let app = WindowRaiser.runningEditor(bundle) else { return nil }
            return RunningEditor(pid: app.processIdentifier, id: editor.id, name: editor.name)
        }
        guard !running.isEmpty else {
            thumbnails = [:]
            setOpenWorkspaces([], core: core)
            return
        }
        let readsDocuments = WindowRaiser.isTrusted
        // The window lists, the Accessibility calls into the editors (up to 1 s when one is
        // busy) and the core's matching stay off the main thread.
        let (listed, existing, matches) = await Task.detached {
            let pids = Set(running.map(\.pid))
            let (listed, existing) = Self.listWindows(of: pids)
            var documents: [CGWindowID: String] = [:]
            if readsDocuments {
                for editor in running {
                    let own = listed.filter { $0.pid == editor.pid }
                    documents.merge(Self.documents(pid: editor.pid, for: own)) { first, _ in first }
                }
            }
            let infos = listed.map { window in
                EditorWindowInfo(
                    title: window.title, document: documents[window.id],
                    editorId: running.first { $0.pid == window.pid }?.id)
            }
            return (listed, existing, core.matchEditorWindowsDetailed(windows: infos))
        }.value
        guard !Task.isCancelled else { return }

        var windowOf: [Int64: ListedWindow] = [:]
        var aloneNames: [Int64: String] = [:]
        var alonePaths: [Int64: String] = [:]
        for (window, match) in zip(listed, matches) {
            guard let workspace = match.workspaceId else { continue }
            windowOf[workspace] = window
            aloneNames[workspace] = match.folderAloneName
            alonePaths[workspace] = match.folderAlone
        }
        if foldersAlone != alonePaths { foldersAlone = alonePaths }
        for (workspace, thumbnail) in thumbnails where thumbnail.folderAloneName != aloneNames[workspace] {
            thumbnails[workspace]?.folderAloneName = aloneNames[workspace]
        }
        setOpenWorkspaces(Set(windowOf.keys), core: core)
        // A workspace whose window closed or now shows another folder loses its picture. One
        // whose window is too small to be listed for a moment (shrinking into the Dock) keeps it.
        let listedIds = Set(listed.map(\.id))
        thumbnails = thumbnails.filter { workspace, thumbnail in
            windowOf[workspace] != nil
                || (existing.contains(thumbnail.windowId) && !listedIds.contains(thumbnail.windowId))
        }

        let targets: [(Int64, ListedWindow)] = switch wanted {
        case .all: windowOf.sorted { $0.key < $1.key }.map { ($0.key, $0.value) }
        case .only(let id): windowOf[id].map { [(id, $0)] } ?? []
        case .none: []
        }
        guard !targets.isEmpty else { return }

        if targets.contains(where: { captureWindows[$0.1.id] == nil }) {
            await reloadCaptureWindows(pids: Set(running.map(\.pid)))
        }
        for (workspace, listedWindow) in targets {
            guard !Task.isCancelled, isEnabled else { return }
            guard let captureWindow = captureWindows[listedWindow.id] else { continue }
            if let image = await Self.captureAtRest(captureWindow) {
                thumbnails[workspace] = Thumbnail(
                    image: image, capturedAt: .now, windowId: listedWindow.id,
                    editorName: running.first { $0.pid == listedWindow.pid }?.name ?? "Cursor",
                    folderAloneName: aloneNames[workspace])
            }
            // A failed capture, or one taken mid-animation, keeps the last picture.
        }
    }

    /// The editors' main windows, front to back, with their titles (the titles need the screen
    /// recording permission), and the numbers of all their windows, whatever their size.
    private nonisolated static func listWindows(
        of pids: Set<pid_t>
    ) -> (main: [ListedWindow], all: Set<CGWindowID>) {
        let options: CGWindowListOption = [.optionAll, .excludeDesktopElements]
        guard let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] else {
            return ([], [])
        }
        let owned = list.filter { ($0[kCGWindowOwnerPID as String] as? pid_t).map(pids.contains) ?? false }
        let all = Set(owned.compactMap { $0[kCGWindowNumber as String] as? CGWindowID })
        let main: [ListedWindow] = owned.compactMap { info in
            guard (info[kCGWindowLayer as String] as? Int) == 0,
                  let number = info[kCGWindowNumber as String] as? CGWindowID,
                  let title = info[kCGWindowName as String] as? String, !title.isEmpty,
                  let bounds = info[kCGWindowBounds as String] as? NSDictionary,
                  let frame = CGRect(dictionaryRepresentation: bounds),
                  frame.width >= minimumWindowSize.width, frame.height >= minimumWindowSize.height
            else { return nil }
            let pid = info[kCGWindowOwnerPID as String] as? pid_t ?? 0
            return ListedWindow(id: number, title: title, frame: frame, pid: pid)
        }
        return (main, all)
    }

    /// The file each window shows (`AXDocument`), when Mirador has the Accessibility
    /// permission: it tells apart two windows titled alike. Matched by title, then by frame.
    private nonisolated static func documents(
        pid: pid_t, for listed: [ListedWindow]
    ) -> [CGWindowID: String] {
        let accessible = WindowRaiser.editorWindows(pid: pid)
        var found: [CGWindowID: String] = [:]
        for window in listed {
            let sameTitle = accessible.filter { $0.title == window.title }
            let match = sameTitle.count == 1
                ? sameTitle.first
                : sameTitle.first { $0.frame.map { Self.close($0, window.frame) } ?? false }
            if let document = match?.document { found[window.id] = document }
        }
        return found
    }

    private nonisolated static func close(_ a: CGRect, _ b: CGRect) -> Bool {
        abs(a.minX - b.minX) < 2 && abs(a.minY - b.minY) < 2
            && abs(a.width - b.width) < 2 && abs(a.height - b.height) < 2
    }

    /// ScreenCaptureKit's list of the editors' windows (slow: only when a window is new).
    private func reloadCaptureWindows(pids: Set<pid_t>) async {
        guard let content = try? await SCShareableContent.excludingDesktopWindows(
            true, onScreenWindowsOnly: false)
        else { return }
        captureWindows = Dictionary(
            content.windows
                .filter { $0.owningApplication.map { pids.contains($0.processID) } ?? false }
                .map { ($0.windowID, $0) },
            uniquingKeysWith: { first, _ in first })
    }

    /// A picture of one window at rest; nil when the capture fails or catches it mid-animation.
    ///
    /// While a window shrinks into the Dock or grows back out of it (about 0.5 s), its frame
    /// changes at every step and the capture shows it warped, mostly see-through. Such a
    /// picture is dropped: the window must keep its place during the capture, and the picture
    /// must be opaque. A minimized window, at rest, is captured whole.
    private static func captureAtRest(_ window: SCWindow) async -> CGImage? {
        guard let before = placement(of: window.windowID),
              let image = await capture(window, size: before.frame.size),
              placement(of: window.windowID) == before,
              clearShare(of: image) <= maxClearShare
        else { return nil }
        return image
    }

    /// Where a window is, from CoreGraphics.
    private struct Placement: Equatable {
        let frame: CGRect
        let isOnScreen: Bool
    }

    /// One window's frame and visibility, read in about 1 ms.
    private nonisolated static func placement(of id: CGWindowID) -> Placement? {
        // An array of raw window numbers, as CoreGraphics expects them.
        var numbers: [UnsafeRawPointer?] = [UnsafeRawPointer(bitPattern: UInt(id))]
        guard let array = CFArrayCreate(kCFAllocatorDefault, &numbers, 1, nil),
              let info = (CGWindowListCreateDescriptionFromArray(array) as? [[String: Any]])?.first,
              let bounds = info[kCGWindowBounds as String] as? NSDictionary,
              let frame = CGRect(dictionaryRepresentation: bounds)
        else { return nil }
        return Placement(frame: frame, isOnScreen: info[kCGWindowIsOnscreen as String] as? Bool ?? false)
    }

    /// The share of a picture that is see-through, measured on a 48 × 30 copy.
    private nonisolated static func clearShare(of image: CGImage) -> Double {
        let width = 48, height = 30
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        let drawn: Bool = pixels.withUnsafeMutableBytes { buffer in
            guard let context = CGContext(
                data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8,
                bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            else { return false }
            context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
            return true
        }
        guard drawn else { return 0 }
        let clear = stride(from: 3, to: pixels.count, by: 4).count { pixels[$0] < 128 }
        return Double(clear) / Double(width * height)
    }

    /// A small picture of one window, without its shadow or the pointer, at the window's current
    /// size (the one ScreenCaptureKit listed may be older).
    private static func capture(_ window: SCWindow, size frame: CGSize) async -> CGImage? {
        guard frame.width > 0, frame.height > 0 else { return nil }
        let scale = min(1, maxPixelWidth / frame.width)
        let configuration = SCStreamConfiguration()
        configuration.width = max(1, Int(frame.width * scale))
        configuration.height = max(1, Int(frame.height * scale))
        configuration.showsCursor = false
        configuration.ignoreShadowsSingleWindow = true
        configuration.scalesToFit = true
        let filter = SCContentFilter(desktopIndependentWindow: window)
        return try? await SCScreenshotManager.captureImage(
            contentFilter: filter, configuration: configuration)
    }

    // MARK: Actions

    /// « Ouvrir dans Cursor » from a thumbnail: that window in front (Accessibility); without
    /// the permission, the editor opens the workspace, which brings its window back too.
    func open(workspaceId: Int64) {
        guard let model else { return }
        Task { await model.openWorkspace(workspaceId) }
    }

    // MARK: Previews

    /// Shows these pictures as if the setting were on, without capturing anything.
    func showForPreview(_ images: [Int64: CGImage]) {
        stop()
        isPreview = !images.isEmpty
        thumbnails = images.mapValues { Thumbnail(image: $0, capturedAt: .now) }
        openWorkspaces = Set(images.keys)
    }
}
