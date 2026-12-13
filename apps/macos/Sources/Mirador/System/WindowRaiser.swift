import AppKit
import ApplicationServices
import MiradorCore

/// Brings an editor window to the front through the Accessibility API: list the editor's windows
/// (`kAXWindowsAttribute`), let the caller pick one (the core matches titles and documents to
/// workspaces, see `mirador_core::editor_windows`), then `AXRaise` it and activate the editor.
///
/// Needs the Accessibility permission (System Settings › Privacy & Security › Accessibility,
/// named « Device Control and Data Access » from macOS 27).
/// Without it, or when no window is picked, `raiseEditorWindow` returns false and the caller
/// falls back to `open -a`, which opens the folder (and reuses its window when the editor has
/// one).
@MainActor
enum WindowRaiser {
    /// Whether Mirador may use the Accessibility API. Never shows a prompt.
    static var isTrusted: Bool { AXIsProcessTrusted() }

    /// The permission's name in System Settings › Confidentialité et sécurité.
    nonisolated static var permissionName: String {
        ProcessInfo.processInfo.operatingSystemVersion.majorVersion >= 27
            ? tr("Contrôle de l’appareil et accès aux données")
            : tr("Accessibilité")
    }

    /// What Mirador shows when the permission is missing. A switch left on for an earlier build
    /// signed otherwise no longer applies: macOS ties it to that build, hence the − then +.
    nonisolated static var missingMessage: String {
        tr("Mirador n’a pas l’autorisation « \(permissionName) ». À donner dans Réglages Système › Confidentialité et sécurité ; si Mirador y est déjà activé, le retirer (−) puis le rajouter (+).")
    }

    /// Opens System Settings on the permission's list.
    static func openSystemSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }

    /// Asks macOS for the Accessibility permission: shows the system prompt that leads to
    /// System Settings when Mirador is not trusted yet, and does nothing otherwise.
    /// Call it only on the user's first « Ouvrir dans Cursor », never at launch.
    static func requestTrust() {
        // The literal value of kAXTrustedCheckOptionPrompt (a C global that Swift 6 sees as
        // mutable shared state).
        let options = ["AXTrustedCheckOptionPrompt": true] as CFDictionary
        _ = AXIsProcessTrustedWithOptions(options)
    }

    /// The running editor with this bundle identifier, if any.
    static func runningEditor(_ bundleIdentifier: String) -> NSRunningApplication? {
        NSRunningApplication.runningApplications(withBundleIdentifier: bundleIdentifier).first
    }

    /// Raises the window `choose` picks among the editor's windows (front to back), and
    /// activates the editor. Returns false, without side effect, when Mirador is not trusted,
    /// the editor is not running, or `choose` picks none.
    @discardableResult
    static func raiseEditorWindow(
        bundleIdentifier: String,
        choose: ([EditorWindow]) -> Int?
    ) -> Bool {
        guard isTrusted, let editor = runningEditor(bundleIdentifier) else { return false }
        let windows = editorWindows(of: editor)
        guard let index = choose(windows), windows.indices.contains(index) else { return false }
        return raise(windows[index], of: editor)
    }

    /// Un-minimizes `window`, makes it the editor's main window, raises it and activates the
    /// editor.
    @discardableResult
    static func raise(_ window: EditorWindow, of editor: NSRunningApplication) -> Bool {
        if window.isMinimized {
            AXUIElementSetAttributeValue(
                window.element, kAXMinimizedAttribute as CFString, kCFBooleanFalse)
        }
        AXUIElementSetAttributeValue(window.element, kAXMainAttribute as CFString, kCFBooleanTrue)
        let raised = AXUIElementPerformAction(window.element, kAXRaiseAction as CFString)
        guard raised == .success else { return false }
        activate(editor)
        return true
    }

    /// Brings the editor to the front. Since macOS 14 activation is cooperative: Mirador hands it
    /// over when it is active itself; from a background panel macOS may refuse, and then the
    /// Accessibility API (trusted, so allowed) makes the editor frontmost.
    static func activate(_ editor: NSRunningApplication) {
        NSApp.yieldActivation(to: editor)
        if !editor.activate() {
            let app = AXUIElementCreateApplication(editor.processIdentifier)
            AXUIElementSetAttributeValue(app, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
        }
    }

    // MARK: Windows

    /// What the Accessibility API tells about one editor window.
    struct EditorWindow {
        let element: AXUIElement
        let title: String
        /// The window's document (`AXDocument`): a `file://` URL or a path, when there is one.
        let document: String?
        let isMinimized: Bool
        /// Top-left corner and size, in screen points (top-left origin, like CoreGraphics).
        let frame: CGRect?

        /// What the core matches against workspaces.
        var info: EditorWindowInfo {
            EditorWindowInfo(title: title, document: document)
        }
    }

    /// The editor's windows, front to back (the order of `kAXWindowsAttribute`, so the most
    /// recently focused comes first).
    static func editorWindows(of editor: NSRunningApplication) -> [EditorWindow] {
        editorWindows(pid: editor.processIdentifier)
    }

    /// Same, by process; callable off the main thread (the Accessibility API is thread-safe).
    nonisolated static func editorWindows(pid: pid_t) -> [EditorWindow] {
        let app = AXUIElementCreateApplication(pid)
        // A busy editor must not freeze Mirador.
        AXUIElementSetMessagingTimeout(app, 1.0)
        guard let elements: [AXUIElement] = attribute(app, kAXWindowsAttribute) else { return [] }
        return elements.compactMap { element in
            let role: String? = attribute(element, kAXRoleAttribute)
            guard role == nil || role == kAXWindowRole else { return nil }
            return EditorWindow(
                element: element,
                title: attribute(element, kAXTitleAttribute) ?? "",
                document: attribute(element, kAXDocumentAttribute),
                isMinimized: attribute(element, kAXMinimizedAttribute) ?? false,
                frame: frame(of: element)
            )
        }
    }

    // MARK: Accessibility helpers

    /// A Swift value (String, Bool, arrays of them) of an attribute; nil when it is missing or of
    /// another type.
    nonisolated static func attribute<Value>(_ element: AXUIElement, _ name: String) -> Value? {
        rawAttribute(element, name) as? Value
    }

    /// An element attribute (`AXFocusedUIElement`, `AXWindow`…), checked to be one.
    nonisolated static func elementAttribute(_ element: AXUIElement, _ name: String) -> AXUIElement? {
        guard let value = rawAttribute(element, name),
              CFGetTypeID(value) == AXUIElementGetTypeID()
        else { return nil }
        return (value as! AXUIElement)
    }

    /// A geometry attribute (`AXPosition`, `AXSize`), checked to be an `AXValue`.
    nonisolated static func valueAttribute(_ element: AXUIElement, _ name: String) -> AXValue? {
        guard let value = rawAttribute(element, name), CFGetTypeID(value) == AXValueGetTypeID()
        else { return nil }
        return (value as! AXValue)
    }

    private nonisolated static func rawAttribute(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
        var value: CFTypeRef?
        guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success
        else { return nil }
        return value
    }

    nonisolated static func frame(of element: AXUIElement) -> CGRect? {
        guard let position = valueAttribute(element, kAXPositionAttribute),
              let size = valueAttribute(element, kAXSizeAttribute)
        else { return nil }
        var origin = CGPoint.zero
        var extent = CGSize.zero
        guard AXValueGetValue(position, .cgPoint, &origin), AXValueGetValue(size, .cgSize, &extent)
        else { return nil }
        return CGRect(origin: origin, size: extent)
    }
}
