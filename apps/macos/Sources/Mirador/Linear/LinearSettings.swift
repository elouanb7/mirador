import MiradorCore
import SwiftUI

// MARK: - Réglages › Intégrations

/// « Linear » in Réglages › Intégrations: the connection in the core's words (« Clé enregistrée
/// pour Elouan. »), the last reading's failure, and a button to the key, which lives in
/// Réglages › Clés API with the other keys.
struct LinearConnectionRow: View {
    let status: LinearKeyStatus?
    let onOpenKey: () -> Void

    private var hasKey: Bool { status?.state == .present }

    var body: some View {
        SettingsRow {
            SettingText(
                title: "Linear",
                subtitle: status?.label ?? tr("Aucune clé enregistrée."),
                error: hasKey ? status?.error : nil
            )
            Button(action: onOpenKey) {
                Label(hasKey ? tr("Gérer la clé") : tr("Enregistrer une clé"), systemImage: "key")
            }
            .buttonStyle(.window(.secondary, size: .sm))
            .fixedSize()
        }
    }
}

// MARK: - A workspace's page

/// « Linear » on a workspace's page, once a key is saved: the Linear team, project and label
/// whose issues go to this workspace. Saved when a field is left or ↩ is pressed.
struct WorkspaceLinearSection: View {
    let workspaceId: Int64
    @Environment(\.linearModel) private var model

    var body: some View {
        if let model, model.linear.keyStatus?.state == .present,
           let settings = model.linearWorkspaceSettings(workspaceId)
        {
            LinearWorkspaceFields(settings: settings) { model.setLinearWorkspaceSettings($0) }
                .id(workspaceId)
        }
    }
}

/// The fields themselves, from plain values (the previews draw them too).
struct LinearWorkspaceFields: View {
    let settings: LinearWorkspaceSettings
    var onSave: (LinearWorkspaceSettings) -> Void = { _ in }

    @State private var team = ""
    @State private var project = ""
    @State private var label = ""
    @State private var loaded = false
    @FocusState private var focused: Field?

    private enum Field {
        case team, project, label
    }

    /// The previews draw the fields as text (AppKit fields do not draw offscreen).
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    var body: some View {
        ControlSection(title: "Linear") {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    row(tr("Équipe"), text: $team, placeholder: settings.teamPlaceholder, field: .team)
                    row(tr("Projet"), text: $project, placeholder: settings.projectPlaceholder, field: .project)
                    row(tr("Label"), text: $label, placeholder: settings.labelPlaceholder, field: .label)
                }
                HelpText(tr("Les issues portant ce label, dans ce projet ou cette équipe, arrivent dans ce workspace. Sans réglage, Mirador s’appuie sur les mots-clés du titre."))
            }
        }
        .onAppear {
            guard !loaded else { return }
            team = settings.team
            project = settings.project
            label = settings.label
            loaded = true
        }
        .onChange(of: focused) { old, new in
            if old != nil, new != old { save() }
        }
        .onDisappear(perform: save)
    }

    private func row(_ title: String, text: Binding<String>, placeholder: String, field: Field) -> some View {
        SettingsRow {
            Text(title)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink2)
                .frame(width: 140, alignment: .leading)
            if drawsFieldsAsText {
                Text(text.wrappedValue.isEmpty ? placeholder : text.wrappedValue)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(text.wrappedValue.isEmpty ? Palette.ink3 : Palette.ink)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(title, text: text, prompt: Text(placeholder).foregroundStyle(Palette.ink3))
                    .textFieldStyle(.plain)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink)
                    .labelsHidden()
                    .focused($focused, equals: field)
                    .onSubmit(save)
            }
        }
    }

    private func save() {
        let next = LinearWorkspaceSettings(
            workspaceId: settings.workspaceId,
            team: team.trimmingCharacters(in: .whitespaces),
            project: project.trimmingCharacters(in: .whitespaces),
            label: label.trimmingCharacters(in: .whitespaces),
            teamPlaceholder: settings.teamPlaceholder,
            projectPlaceholder: settings.projectPlaceholder,
            labelPlaceholder: settings.labelPlaceholder
        )
        guard next.team != settings.team || next.project != settings.project || next.label != settings.label
        else { return }
        onSave(next)
    }
}
