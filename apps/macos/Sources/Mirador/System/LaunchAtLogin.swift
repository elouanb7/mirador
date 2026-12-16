import Foundation
import ServiceManagement

/// Opens Mirador at login, through `SMAppService.mainApp`.
///
/// Only meaningful from Mirador.app: macOS registers the bundle at its current path, so the app
/// must be in its final place (moving it afterwards breaks the login item). From `swift run`
/// (a bare executable) `set` throws `LaunchAtLoginError.notInAppBundle`.
/// No permission prompt: macOS shows a notification (« Élément d'ouverture ajouté ») and lists
/// Mirador in System Settings › General › Login Items, where the user can turn it off.
enum LaunchAtLogin {
    /// Whether Mirador opens at login.
    static var isEnabled: Bool { SMAppService.mainApp.status == .enabled }

    /// Whether the user must still allow it in System Settings › General › Login Items.
    static var needsApproval: Bool { SMAppService.mainApp.status == .requiresApproval }

    static func set(_ enabled: Bool) throws {
        guard Bundle.main.bundleURL.pathExtension == "app" else {
            throw LaunchAtLoginError.notInAppBundle
        }
        let service = SMAppService.mainApp
        if enabled {
            // The released app is the one to open at login; Mirador Dev takes its place by hand.
            guard !DevBuild.isRunning else { throw LaunchAtLoginError.devBuild }
            guard service.status != .enabled else { return }
            try service.register()
        } else {
            guard service.status != .notRegistered, service.status != .notFound else { return }
            try service.unregister()
        }
    }

    /// Opens System Settings at Login Items (when `needsApproval`).
    static func openSettings() {
        SMAppService.openSystemSettingsLoginItems()
    }
}

enum LaunchAtLoginError: LocalizedError {
    case notInAppBundle
    case devBuild

    var errorDescription: String? {
        switch self {
        case .notInAppBundle:
            tr("L'ouverture à la connexion ne fonctionne que depuis Mirador.app.")
        case .devBuild:
            tr("Mirador Dev ne s’ouvre pas à la connexion : c’est Mirador qui s’ouvre.")
        }
    }
}
