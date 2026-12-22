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

/// « Mises à jour des outils » : the tools with a command line on this Mac, each with its version,
/// « Mettre à jour » and its own « Automatique ».
struct ToolUpdatesSection: View {
    /// nil while the core looks for them.
    let tools: [AiToolView]?
    let versions: [ToolVersionView]
    /// The versions are being read for the first time.
    var isReading = false
    let settings: SettingsView
    let onUpdate: (String) -> Void
    let onChange: (SettingsView) -> Void

    var body: some View {
        ControlSection(title: SettingsIndex.updateTools.title, hint: SettingsIndex.updateTools.hint) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let tools, !versions.isEmpty {
                        ForEach(versions, id: \.id) { version in
                            if let tool = tools.first(where: { $0.id == version.id }) {
                                ToolUpdateRow(
                                    tool: tool,
                                    version: version,
                                    isAutomatic: settings.autoUpdatedTools.contains(version.id),
                                    onUpdate: { onUpdate(version.id) },
                                    onAutomatic: { setAutomatic(version.id, $0) })
                            }
                        }
                    } else if tools == nil || isReading {
                        SettingsPanelNote(text: tr("Recherche des outils…"), isBusy: true)
                    } else {
                        SettingsPanelNote(text: tr("Aucun outil d’IA en ligne de commande sur ce Mac"))
                    }
                }
                .settingsAnchor(.updateTools, isList: true)
            }
        }
    }

    private func setAutomatic(_ id: String, _ isOn: Bool) {
        var next = settings
        next.autoUpdatedTools.removeAll { $0 == id }
        if isOn { next.autoUpdatedTools.append(id) }
        onChange(next)
    }
}

/// One tool to keep up to date. No « Automatique » for a copy Mirador cannot update: its note
/// says why.
private struct ToolUpdateRow: View {
    let tool: AiToolView
    let version: ToolVersionView
    let isAutomatic: Bool
    let onUpdate: () -> Void
    let onAutomatic: (Bool) -> Void

    var body: some View {
        SettingsRow {
            HStack(spacing: Theme.Space.s3) {
                AppIconTile(
                    name: tool.name,
                    bundleIdentifier: tool.upcoming ? nil : tool.bundleIdentifier,
                    appPath: tool.appPath)
                VStack(alignment: .leading, spacing: 2) {
                    Text(tool.name)
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                    ToolVersionLines(version: version)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .accessibilityElement(children: .combine)
            HStack(spacing: Theme.Space.s4) {
                if version.canUpdate {
                    Button(tr("Mettre à jour"), action: onUpdate)
                        .buttonStyle(.window(version.state == .available ? .ink : .secondary, size: .sm))
                        .accessibilityLabel(tr("Mettre à jour \(tool.name)"))
                }
                if version.updatable {
                    HStack(spacing: Theme.Space.s2) {
                        Text(tr("Automatique"))
                            .font(.system(size: 12))
                            .foregroundStyle(isAutomatic ? Palette.ink2 : Palette.ink3)
                            .accessibilityHidden(true)
                        SettingsSwitch(
                            label: tr("Mettre à jour \(tool.name) automatiquement"),
                            isOn: isAutomatic,
                            onChange: onAutomatic)
                    }
                }
            }
            .fixedSize()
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
