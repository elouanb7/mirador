import MiradorCore
import SwiftUI

/// The versions of the AI tools' command lines, as the core last read them (`tool_updates`):
/// Réglages › Outils d’IA shows them, « Réglages » has a dot while one waits.
@MainActor
@Observable
final class ToolVersionsState {
    static let shared = ToolVersionsState()

    fileprivate(set) var versions: [ToolVersionView] = []

    /// A newer version is known and only a click is missing.
    var isWaiting: Bool {
        versions.contains { $0.canUpdate && ($0.state == .available || $0.state == .failed) }
    }
}

extension AppModel {
    var toolVersions: [ToolVersionView] { ToolVersionsState.shared.versions }

    func reloadToolVersions() {
        guard let versions = core?.toolVersions() else { return }
        if ToolVersionsState.shared.versions != versions { ToolVersionsState.shared.versions = versions }
    }

    /// Starts each tool with `--version` and may ask where it is published: off the main thread.
    func checkToolUpdates() async {
        guard let core else { return }
        await Task.detached { core.checkToolUpdates() }.value
        reloadToolVersions()
    }

    /// The core tells when the update starts and when it ends.
    func updateTool(_ id: String) {
        do {
            try core?.updateTool(id: id)
        } catch {
            NSLog("Mirador: cannot update %@: %@", id, coreErrorMessage(error))
        }
    }
}

/// « Mises à jour des outils » : alone, or on a click in each tool's row.
struct ToolUpdatesSection: View {
    let settings: SettingsView
    let onChange: (SettingsView) -> Void

    var body: some View {
        ControlSection(title: tr("Mises à jour des outils")) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    SettingsRow {
                        SettingText(SettingsIndex.updateTools)
                        SettingsSwitch(
                            label: SettingsIndex.updateTools.title,
                            isOn: settings.updateTools,
                            onChange: { isOn in
                                var next = settings
                                next.updateTools = isOn
                                onChange(next)
                            })
                    }
                    .settingsAnchor(.updateTools)
                }
                HelpText(tr("Mirador regarde toutes les 6 h si une nouvelle version est sortie, puis lance la commande de l’outil, comme « claude update ». Désactivé, il attend un clic sur « Mettre à jour ». Une session en cours garde sa version jusqu’à sa reprise, et l’extension de l’éditeur se met à jour avec lui."))
            }
        }
    }
}

/// A tool's version in its row, what its last update said, and the wheel while one runs.
struct ToolVersionLines: View {
    let version: ToolVersionView

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Text(version.label)
                    .font(.system(size: 12))
                    .foregroundStyle(version.state == .available ? Palette.ink2 : Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
                if version.state == .updating {
                    StateGlyph(state: .running, size: 11)
                }
            }
            if let error = version.error {
                InlineError(text: error)
            }
            if let note = version.note {
                Text(note)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
