import AppKit
import CoreGraphics

/// The screen recording permission, needed by the live thumbnails (System Settings › Privacy &
/// Security › Screen & System Audio Recording). Asked only when « Vignettes en direct » is turned
/// on, never at launch: nothing else in Mirador captures the screen.
@MainActor
enum ScreenRecording {
    /// Previews only: pretends the permission is granted (true) or refused (false).
    static var previewOverride: Bool?

    /// Whether Mirador may capture windows. Never shows a prompt.
    static var isAllowed: Bool {
        previewOverride ?? CGPreflightScreenCaptureAccess()
    }

    /// Shows the system prompt the first time (later, macOS only answers), and returns whether
    /// the permission is granted now. macOS usually wants Mirador relaunched after the user
    /// allows it in System Settings.
    @discardableResult
    static func request() -> Bool {
        previewOverride ?? CGRequestScreenCaptureAccess()
    }

    /// Opens System Settings on the screen recording list.
    static func openSystemSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture") {
            NSWorkspace.shared.open(url)
        }
    }

    /// What the settings show when the permission is missing.
    static var missingMessage: String {
        tr("Enregistrement de l’écran non autorisé. À autoriser dans Réglages Système › Confidentialité et sécurité › Enregistrement de l’écran, puis relancer Mirador.")
    }
}
