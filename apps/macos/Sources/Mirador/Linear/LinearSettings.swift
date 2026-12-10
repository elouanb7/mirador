import MiradorCore
import SwiftUI

// MARK: - Réglages › Intégrations

/// « Linear » in Réglages › Intégrations: the connection in the core's words (« Connecté à
/// Atelier Nord. »), the last readings' failure, and a button to the keys, which live in
/// Réglages › Clés API with the others.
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
                Label(hasKey ? tr("Gérer les clés") : tr("Enregistrer une clé"), systemImage: "key")
            }
            .buttonStyle(.window(.secondary, size: .sm))
            .fixedSize()
        }
    }
}

// MARK: - A workspace's page

/// « Linear » on a workspace's page, once a key is saved: the Linear workspace or the team it is
/// linked to, a project, and its label. The issues go there, and « Lancer avec Claude » opens its
/// folders.
struct WorkspaceLinearSection: View {
    let workspaceId: Int64
    @Environment(\.linearModel) private var model

    var body: some View {
        // Read again at each answer of the core: a link just made, teams just read.
        let _ = model?.linear.revision
        if let model, model.linear.keyStatus?.state == .present,
           let settings = model.linearWorkspaceSettings(workspaceId)
        {
            LinearWorkspaceFields(settings: settings) { model.setLinearWorkspaceSettings($0) }
                .id(workspaceId)
        }
    }
}

/// The choices and the label, from plain values (the previews draw them too). A choice is saved
/// at once, the label when its field is left or ↩ is pressed.
struct LinearWorkspaceFields: View {
    let settings: LinearWorkspaceSettings
    var onSave: (LinearWorkspaceSettings) -> Void = { _ in }

    @State private var label = ""
    @State private var loaded = false
    @FocusState private var isLabelFocused: Bool

    /// The previews draw the fields as text (AppKit fields do not draw offscreen).
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    var body: some View {
        ControlSection(title: "Linear") {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    row(tr("Relié à")) { linkMenu }
                    if !settings.projects.isEmpty || !settings.project.isEmpty {
                        row(tr("Projet")) { projectMenu }
                    }
                    row(tr("Label")) { labelField }
                }
                HelpText(tr("Les issues de ce workspace Linear, de cette équipe ou de ce projet arrivent dans ce workspace : « Lancer avec Claude » y ouvre les bons dossiers. Sans lien, Mirador s’appuie sur les mots-clés du titre."))
            }
        }
        .onAppear {
            guard !loaded else { return }
            label = settings.label
            loaded = true
        }
        .onChange(of: isLabelFocused) { old, new in
            if old, !new { saveLabel() }
        }
        .onDisappear(perform: saveLabel)
    }

    private func row(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        SettingsRow {
            Text(title)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink2)
                .frame(width: 140, alignment: .leading)
            content()
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// Each Linear workspace: all of it, or one of its teams.
    private var linkMenu: some View {
        Menu {
            ForEach(Array(sections(of: settings.links, by: \.section).enumerated()), id: \.offset) { _, section in
                Section(section.title) {
                    ForEach(Array(section.options.enumerated()), id: \.offset) { _, link in
                        choice(link.title, isOn: link.selected) {
                            save { next in
                                next.organization = link.organization
                                next.team = link.team
                                // A project belongs to one Linear workspace.
                                if link.organization != settings.organization { next.project = "" }
                            }
                        }
                    }
                }
            }
            if settings.linked {
                Divider()
                Button(tr("Délier")) {
                    save { next in
                        next.organization = ""
                        next.team = ""
                        next.project = ""
                    }
                }
            }
        } label: {
            menuLabel(settings.linkLabel, isSet: settings.linked)
        }
        .menuStyle(.button)
        .buttonStyle(.window(.secondary, size: .sm))
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel(tr("Relié à"))
        .accessibilityValue(settings.linkLabel)
    }

    private var projectMenu: some View {
        Menu {
            choice(tr("Tous les projets"), isOn: settings.project.isEmpty) { save { $0.project = "" } }
            ForEach(Array(sections(of: settings.projects, by: \.section).enumerated()), id: \.offset) { _, section in
                Section(section.title) {
                    ForEach(Array(section.options.enumerated()), id: \.offset) { _, project in
                        choice(project.name, isOn: project.selected) {
                            save { next in
                                next.organization = project.organization
                                next.project = project.name
                            }
                        }
                    }
                }
            }
        } label: {
            menuLabel(settings.projectLabel, isSet: !settings.project.isEmpty)
        }
        .menuStyle(.button)
        .buttonStyle(.window(.secondary, size: .sm))
        .menuIndicator(.hidden)
        .fixedSize()
        .accessibilityLabel(tr("Projet"))
        .accessibilityValue(settings.projectLabel)
    }

    private func menuLabel(_ text: String, isSet: Bool) -> some View {
        HStack(spacing: 6) {
            Text(text)
                .foregroundStyle(isSet ? Palette.ink : Palette.ink2)
                .lineLimit(1)
                .truncationMode(.middle)
            Image(systemName: "chevron.down")
                .font(.system(size: 9, weight: .semibold))
                .foregroundStyle(Palette.ink2)
        }
    }

    private func choice(_ title: String, isOn: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            if isOn {
                Label(title, systemImage: "checkmark")
            } else {
                Text(title)
            }
        }
    }

    @ViewBuilder
    private var labelField: some View {
        if drawsFieldsAsText {
            Text(label.isEmpty ? settings.labelPlaceholder : label)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(label.isEmpty ? Palette.ink3 : Palette.ink)
        } else {
            TextField(tr("Label"), text: $label, prompt: Text(settings.labelPlaceholder).foregroundStyle(Palette.ink3))
                .textFieldStyle(.plain)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink)
                .labelsHidden()
                .focused($isLabelFocused)
                .onSubmit(saveLabel)
        }
    }

    /// The options under their Linear workspace, in the core's order.
    private func sections<Option>(
        of options: [Option], by title: (Option) -> String
    ) -> [(title: String, options: [Option])] {
        var sections: [(title: String, options: [Option])] = []
        for option in options {
            if sections.last?.title == title(option) {
                sections[sections.count - 1].options.append(option)
            } else {
                sections.append((title(option), [option]))
            }
        }
        return sections
    }

    private func save(_ change: (inout LinearWorkspaceSettings) -> Void) {
        var next = settings
        change(&next)
        onSave(next)
    }

    private func saveLabel() {
        let trimmed = label.trimmingCharacters(in: .whitespaces)
        guard loaded, trimmed != settings.label else { return }
        save { $0.label = trimmed }
    }
}
