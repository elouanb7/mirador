import AppKit
import MiradorCore
import SwiftUI

/// Réglages › Outils d’IA: the updates of those with a command line here, Claude Code (its hooks,
/// written only after a confirmation, the quotas, then Mirador's rules in CLAUDE.md), Codex (its
/// sessions, read only, shown or not), then the tools Mirador does not follow yet. The core says which are on this Mac (`ai_tools`).
struct AiToolsTab: View {
    /// nil while the core looks for them.
    let tools: [AiToolView]?
    /// The tools with a command line on this Mac (ToolUpdates.swift).
    var versions: [ToolVersionView] = []
    /// Their versions are being read for the first time.
    var isReadingVersions = false
    var onUpdateTool: (String) -> Void = { _ in }
    let status: IntegrationStatus?
    /// Where the plan's usage comes from, in the core's words.
    var usageLabel: String?
    @Binding var removeOtherApps: Bool
    @Binding var replaceNotifications: Bool
    let onConnect: (SettingsConfirmation) -> Void
    let onDisconnect: (SettingsConfirmation) -> Void
    /// For « Quotas demandés à Claude Code » and « Afficher les sessions Codex ».
    let settings: SettingsView
    let onChange: (SettingsView) -> Void
    /// « Suivi des tâches dans STATUS.md » (StatusRuleViews.swift).
    var statusRule: StatusRuleView?
    var statusRuleError: String?
    var showsRuleText = false
    var onStatusRule: (SettingsConfirmation) -> Void = { _ in }

    var body: some View {
        ToolUpdatesSection(
            tools: tools, versions: versions, isReading: isReadingVersions, settings: settings,
            onUpdate: onUpdateTool, onChange: onChange)
        claudeCodeSection
        StatusRuleSection(rule: statusRule, error: statusRuleError, showsText: showsRuleText, onAction: onStatusRule)
        codexSection
        upcomingSection
    }

    private func tool(_ id: String) -> AiToolView? {
        tools?.first { $0.id == id }
    }

    private func row(_ tool: AiToolView) -> AiToolRow {
        AiToolRow(tool: tool, isHere: tool.installed || hasVersion(tool))
    }

    private func hasVersion(_ tool: AiToolView) -> Bool {
        versions.contains { $0.id == tool.id }
    }

    // MARK: Claude Code

    private var claudeCodeSection: some View {
        ControlSection(
            title: "Claude Code",
            hint: tr("Mirador ne modifie les réglages de Claude Code qu’après un clic, et toujours après une copie settings.json.bak.")
        ) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let claude = tool("claude-code") {
                        row(claude)
                            .settingsAnchor(.aiTool(claude.id))
                    }
                    if let status {
                        hooksRow(status)
                            .settingsAnchor(.claudeCode)
                        if canConnect(status), !status.otherApps.isEmpty {
                            CheckboxRow(
                                title: tr("Retirer les hooks de : \(status.otherApps.joined(separator: ", "))"),
                                subtitle: tr("Ces apps reçoivent aussi les demandes de Claude Code"),
                                isOn: $removeOtherApps
                            )
                        }
                        if canConnect(status), !status.foreignNotifications.isEmpty {
                            CheckboxRow(
                                title: tr("Remplacer le hook de notification actuel"),
                                subtitle: tr("Mirador prévient déjà quand Claude attend une réponse"),
                                commands: status.foreignNotifications,
                                isOn: $replaceNotifications
                            )
                        }
                        SettingsRow {
                            SettingText(SettingsIndex.usageFromClaudeCode)
                            SettingsSwitch(
                                label: SettingsIndex.usageFromClaudeCode.title,
                                isOn: settings.usageFromClaudeCode,
                                onChange: { isOn in
                                    var next = settings
                                    next.usageFromClaudeCode = isOn
                                    onChange(next)
                                })
                        }
                        .settingsAnchor(.usageFromClaudeCode)
                    } else {
                        SettingsRow {
                            SettingText(title: tr("Hooks"), subtitle: tr("Mirador ne peut pas lire les réglages de Claude Code pour l’instant"))
                        }
                        .settingsAnchor(.claudeCode)
                    }
                }
            }
        }
    }

    /// The hooks: whether they are in place, where the plan's usage comes from, the file, and
    /// « Connecter » / « Déconnecter ».
    private func hooksRow(_ status: IntegrationStatus) -> some View {
        SettingsRow(alignment: .top) {
            VStack(alignment: .leading, spacing: 6) {
                Text(tr("Hooks"))
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink)
                if status.readable {
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        StateGlyph(state: connectionState(status), size: 11)
                            .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 4 }
                        Text(status.label)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink2)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    if let usageLabel, !usageLabel.isEmpty {
                        Text(usageLabel)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink3)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                } else {
                    InlineError(text: status.label)
                }
                PathChip(path: status.settingsPath)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: Theme.Space.s2) {
                if status.installed {
                    Button(tr("Déconnecter")) { onDisconnect(.disconnect(settingsPath: status.settingsPath)) }
                        .buttonStyle(.window(.secondary, size: .sm))
                        .disabled(!status.readable)
                }
                if canConnect(status) {
                    Button(status.installed ? tr("Mettre à jour") : tr("Connecter Claude Code")) {
                        onConnect(.connect(options(status)))
                    }
                    .buttonStyle(.window(.ink, size: .sm))
                    .disabled(!connectChangesSomething(status))
                }
            }
            .fixedSize()
        }
    }

    /// Connected and up to date: done; to connect or to update: waits (the user's move).
    private func connectionState(_ status: IntegrationStatus) -> SessionState {
        if status.installed && status.upToDate { return .review }
        return status.installed ? .error : .idle
    }

    /// Not plugged, plugged with old hooks, or other hooks the user may want gone.
    private func canConnect(_ status: IntegrationStatus) -> Bool {
        status.readable
            && (!status.installed || !status.upToDate
                || !status.otherApps.isEmpty || !status.foreignNotifications.isEmpty)
    }

    /// Up to date already: only the checked removals would change the file.
    private func connectChangesSomething(_ status: IntegrationStatus) -> Bool {
        if !status.installed || !status.upToDate { return true }
        return (removeOtherApps && !status.otherApps.isEmpty)
            || (replaceNotifications && !status.foreignNotifications.isEmpty)
    }

    private func options(_ status: IntegrationStatus) -> SettingsConfirmation.ConnectOptions {
        let removeOthers = removeOtherApps && !status.otherApps.isEmpty
        return SettingsConfirmation.ConnectOptions(
            isUpdate: status.installed,
            settingsPath: status.settingsPath,
            removing: removeOthers ? status.otherApps : [],
            replaceNotifications: replaceNotifications && !status.foreignNotifications.isEmpty,
            removeOtherApps: removeOthers
        )
    }

    // MARK: Codex

    private var codexSection: some View {
        ControlSection(title: "Codex") {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if let codex = tool("codex") {
                        row(codex)
                            .settingsAnchor(.aiTool(codex.id))
                    }
                    SettingsRow {
                        SettingText(SettingsIndex.codexSessions)
                        SettingsSwitch(
                            label: SettingsIndex.codexSessions.title,
                            isOn: settings.showCodexSessions,
                            onChange: { isOn in
                                var next = settings
                                next.showCodexSessions = isOn
                                onChange(next)
                            })
                    }
                    .settingsAnchor(.codexSessions)
                }
            }
        }
    }

    // MARK: To come

    @ViewBuilder
    private var upcomingSection: some View {
        let upcoming = (tools ?? []).filter(\.upcoming)
        // Those of this Mac first.
        let ordered = upcoming.filter(hasVersion) + upcoming.filter { !hasVersion($0) }
        ControlSection(
            title: tr("Autres outils"),
            hint: tr("Mirador suivra leurs sessions dans une prochaine version. Il met déjà à jour ceux qui sont installés ici, sauf Muse Code et fx.")
        ) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if tools == nil {
                        SettingsPanelNote(text: tr("Recherche des outils…"), isBusy: true)
                    } else {
                        ForEach(ordered, id: \.id) { tool in
                            row(tool)
                        }
                    }
                }
                .settingsAnchor(.upcomingTools, isList: true)
            }
        }
    }
}

/// One AI tool: its app's icon (its initials without the app), its name, whether it is on this
/// Mac, its folder, what Mirador does with it under a « ? ». Greyed when it is missing.
struct AiToolRow: View {
    let tool: AiToolView
    let isHere: Bool

    var body: some View {
        SettingsRow {
            HStack(spacing: Theme.Space.s3) {
                AppIconTile(
                    name: tool.name,
                    bundleIdentifier: tool.upcoming ? nil : tool.bundleIdentifier,
                    appPath: tool.appPath)
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: 5) {
                        Text(tool.name)
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink)
                        if let role = tool.role {
                            Hint(role)
                        }
                    }
                    Text(tool.state)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .accessibilityElement(children: .contain)
            if let folder = tool.folder {
                PathChip(path: folder)
                    .fixedSize()
            }
        }
        .opacity(isHere ? 1 : 0.6)
    }
}

/// A file or folder path in mono on a sunken chip, its middle cut when too long.
struct PathChip: View {
    let path: String

    var body: some View {
        Text(path)
            .font(.system(size: 11, design: .monospaced))
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .truncationMode(.middle)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: 4, style: .continuous)))
    }
}
