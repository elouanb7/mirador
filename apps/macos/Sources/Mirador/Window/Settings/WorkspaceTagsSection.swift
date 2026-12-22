import MiradorCore
import SwiftUI

// « Tags » in Réglages › Workspaces: every tag in use, with the workspaces carrying it. The core
// renames a tag everywhere (into a tag in use, the two become one) and deletes it everywhere,
// hidden workspaces included.

/// What renames and deletes a tag. `AppModel` provides it for real; the previews have none.
@MainActor
protocol TagModel: AnyObject {
    /// « Renommer » : nil when done, else the core's sentence (an empty name is refused).
    func renameTag(_ name: String, to newName: String) -> String?
    /// « Supprimer » : off every workspace.
    func deleteTag(_ name: String)
}

extension AppModel: TagModel {
    func renameTag(_ name: String, to newName: String) -> String? {
        guard let core else { return tr("Le cœur de Mirador n’a pas démarré.") }
        do {
            try core.renameTag(from: name, to: newName)
            refresh()
            return nil
        } catch {
            return coreErrorMessage(error)
        }
    }

    func deleteTag(_ name: String) {
        send { try $0.deleteTag(name: name) }
    }
}

/// What « Tags » in Réglages reads and calls, handed down by the main window.
struct TagSettingsActions {
    /// Every tag on a shown workspace, by name, each with its workspaces.
    var tags: [TagView] = []
    /// Replaces a workspace's tags.
    var setTags: (Int64, [String]) -> Void = { _, _ in }
    /// The tag, its new name: nil when renamed, else why not.
    var rename: (String, String) -> String? = { _, _ in nil }
    var delete: (String) -> Void = { _ in }
}

extension EnvironmentValues {
    /// Set by the main window; the previews set their own.
    @Entry var tagSettings = TagSettingsActions()
}

/// A tag whose name is being edited: the text typed, and the core's refusal.
struct TagRenaming: Equatable {
    var tag: String
    var text: String
    var error: String?
}

/// « Tags » : one row per tag, its name and how many workspaces carry it, those workspaces as
/// callsign chips (« × » takes the tag off one, « + » puts it on another), « ··· » to rename or
/// delete it.
struct WorkspaceTagsSection: View {
    /// The shown workspaces: « + » offers those without the tag.
    let workspaces: [WorkspaceView]

    @Environment(\.tagSettings) private var actions
    /// The tag the lists are filtered by follows a renamed tag, and goes with a deleted one.
    @AppStorage(WorkspaceTagFilter.key) private var tagFilter = ""
    @State private var renaming: TagRenaming?
    @State private var deleting: TagView?

    init(workspaces: [WorkspaceView], previewRenaming: TagRenaming? = nil) {
        self.workspaces = workspaces
        _renaming = State(initialValue: previewRenaming)
    }

    var body: some View {
        ControlSection(
            title: tr("Tags"),
            hint: tr("Les tags rangent les workspaces par usage (Freelance, Perso…) et filtrent la vue d’ensemble et la barre latérale."),
            count: actions.tags.isEmpty ? nil : actions.tags.count) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                SettingsPanel {
                    if actions.tags.isEmpty {
                        SettingsPanelNote(text: tr("Aucun tag. Un tag se crée depuis un workspace : clic droit › « Gérer les tags… », ou « Ajouter un tag » sur sa page."))
                    } else {
                        let shared = SidebarView.sharedNames(workspaces)
                        ForEach(actions.tags, id: \.name) { tag in
                            row(tag, sharedNames: shared)
                        }
                    }
                }
                .settingsAnchor(.workspaceTags, isList: true)
            }
        }
        .alert(
            deleting.map { tr("Supprimer le tag « \($0.name) » ?") } ?? "",
            isPresented: Binding(
                get: { deleting != nil },
                set: { if !$0 { deleting = nil } }
            ),
            presenting: deleting
        ) { tag in
            Button(tr("Supprimer"), role: .destructive) { delete(tag) }
            Button(tr("Annuler"), role: .cancel) {}
        } message: { tag in
            Text(tr(Int(tag.count), one: "Il est retiré de \(tag.count) workspace.", other: "Il est retiré de \(tag.count) workspaces."))
        }
    }

    private func row(_ tag: TagView, sharedNames: Set<String>) -> some View {
        let isRenaming = renaming?.tag == tag.name
        return TagSettingsRow(
            tag: tag,
            candidates: candidates(for: tag),
            sharedNames: sharedNames,
            renaming: isRenaming ? Binding(
                get: { renaming ?? TagRenaming(tag: tag.name, text: tag.name) },
                set: { renaming = $0 }
            ) : nil,
            onRemove: { workspace in remove(tag, from: workspace) },
            onAdd: { workspace in add(tag, to: workspace) },
            onRename: { renaming = TagRenaming(tag: tag.name, text: tag.name) },
            onSave: { save(tag) },
            onCancel: { renaming = nil },
            onDelete: { deleting = tag }
        )
    }

    // MARK: Doing

    /// The shown workspaces without the tag, by name.
    private func candidates(for tag: TagView) -> [WorkspaceView] {
        workspaces
            .filter { !WorkspaceTags.contains($0.tags, tag.name) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }

    private func tags(of id: Int64) -> [String] {
        workspaces.first { $0.id == id }?.tags ?? []
    }

    private func remove(_ tag: TagView, from workspace: TagWorkspaceView) {
        withAnimation(.easeOut(duration: 0.2)) {
            actions.setTags(workspace.id, tags(of: workspace.id).filter { !WorkspaceTags.same($0, tag.name) })
        }
    }

    private func add(_ tag: TagView, to workspace: WorkspaceView) {
        withAnimation(.easeOut(duration: 0.2)) {
            actions.setTags(workspace.id, workspace.tags + [tag.name])
        }
    }

    /// ↩ : the core renames it, or says why not under the field.
    private func save(_ tag: TagView) {
        guard let current = renaming else { return }
        let name = current.text.trimmingCharacters(in: .whitespacesAndNewlines)
        if name == tag.name {
            renaming = nil
            return
        }
        if let error = actions.rename(tag.name, name) {
            renaming?.error = error
            return
        }
        if WorkspaceTags.same(tagFilter, tag.name) { tagFilter = name }
        renaming = nil
    }

    private func delete(_ tag: TagView) {
        withAnimation(.easeOut(duration: 0.2)) {
            actions.delete(tag.name)
        }
        if WorkspaceTags.same(tagFilter, tag.name) { tagFilter = "" }
    }
}

/// A tag in Réglages: its name and count (or the field that renames it), its workspaces, « ··· ».
private struct TagSettingsRow: View {
    let tag: TagView
    /// The shown workspaces without the tag (« + »).
    let candidates: [WorkspaceView]
    /// Names worn by more than one workspace: the « + » menu adds their client.
    let sharedNames: Set<String>
    /// Set while « Renommer… » is open on this row.
    let renaming: Binding<TagRenaming>?
    let onRemove: (TagWorkspaceView) -> Void
    let onAdd: (WorkspaceView) -> Void
    let onRename: () -> Void
    let onSave: () -> Void
    let onCancel: () -> Void
    let onDelete: () -> Void

    /// The name column: the chips start where the names of « Affichés » do.
    private static let nameWidth: CGFloat = 152

    var body: some View {
        SettingsRow(alignment: .top) {
            Group {
                if let renaming {
                    TagNameField(renaming: renaming, onSave: onSave, onCancel: onCancel)
                } else {
                    SettingsRowText(title: tag.name, subtitle: tag.countLabel, subtitleLines: 1)
                }
            }
            .frame(width: Self.nameWidth, alignment: .leading)
            FlowLayout(spacing: 6, lineSpacing: 6) {
                ForEach(tag.workspaces, id: \.id) { workspace in
                    TagWorkspaceChip(workspace: workspace, tag: tag.name) { onRemove(workspace) }
                }
                addMenu
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, 1)
            trailing
        }
    }

    /// « + » : the shown workspaces without the tag; one already full of tags cannot take it.
    private var addMenu: some View {
        Menu {
            ForEach(candidates, id: \.id) { workspace in
                Button(menuTitle(workspace)) { onAdd(workspace) }
                    .disabled(WorkspaceTags.isFull(workspace.tags))
            }
        } label: {
            Image(systemName: "plus")
                .font(.system(size: 9, weight: .bold))
                .foregroundStyle(Palette.ink3)
                .frame(width: 22, height: 20)
                .background(
                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                        .strokeBorder(Palette.line, lineWidth: 1)
                )
                .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .menuIndicator(.hidden)
        .buttonStyle(.plain)
        .fixedSize()
        .disabled(candidates.isEmpty)
        .help(candidates.isEmpty
            ? tr("Tous les workspaces ont ce tag")
            : tr("Ajouter « \(tag.name) » à un workspace"))
        .accessibilityLabel(tr("Ajouter « \(tag.name) » à un workspace"))
    }

    private func menuTitle(_ workspace: WorkspaceView) -> String {
        guard sharedNames.contains(workspace.name), let client = workspace.client, !client.isEmpty else {
            return workspace.name
        }
        return "\(workspace.name) · \(client)"
    }

    /// « ··· » at rest; « Annuler » and « Enregistrer » while renaming.
    @ViewBuilder
    private var trailing: some View {
        if let renaming {
            HStack(spacing: Theme.Space.s2) {
                Button(tr("Annuler"), action: onCancel)
                    .buttonStyle(.window(.quiet, size: .sm))
                Button(tr("Enregistrer"), action: onSave)
                    .buttonStyle(.window(.accent, size: .sm))
                    .disabled(renaming.wrappedValue.text.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            .fixedSize()
        } else {
            Menu {
                Button(tr("Renommer…"), systemImage: "pencil", action: onRename)
                Button(tr("Supprimer…"), systemImage: "trash", role: .destructive, action: onDelete)
            } label: {
                Image(systemName: "ellipsis")
                    .font(.system(size: 12, weight: .semibold))
                    .frame(width: 14)
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.window(.secondary, size: .sm))
            .fixedSize()
            .help(tr("Renommer ou supprimer le tag"))
            .accessibilityLabel(tr("Plus d’actions"))
        }
    }
}

/// The tag's name in a field, in the look of the window's fields. Return saves, Escape
/// cancels; the core's refusal under it.
private struct TagNameField: View {
    @Binding var renaming: TagRenaming
    let onSave: () -> Void
    let onCancel: () -> Void

    @FocusState private var isFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    private var prompt: String { tr("Nom du tag") }

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Group {
                if drawsFieldsAsText {
                    Text(renaming.text.isEmpty ? prompt : renaming.text)
                        .foregroundStyle(renaming.text.isEmpty ? Palette.ink3 : Palette.ink)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    TextField(prompt, text: $renaming.text, prompt: Text(prompt).foregroundStyle(Palette.ink3))
                        .textFieldStyle(.plain)
                        .foregroundStyle(Palette.ink)
                        .focused($isFocused)
                        .onSubmit(onSave)
                        .onExitCommand(perform: onCancel)
                        .accessibilityLabel(prompt)
                }
            }
            .font(.system(size: 13))
            .padding(.horizontal, 10)
            .frame(height: Theme.Size.controlMd)
            // The previews draw it as it opens: focused.
            .fieldChrome(isFocused: isFocused || drawsFieldsAsText)
            .onTapGesture { isFocused = true }
            if let error = renaming.error {
                InlineError(text: error)
            }
        }
        // Once the field exists, the menu that opened it closed.
        .task {
            try? await Task.sleep(for: .milliseconds(50))
            isFocused = true
        }
        .onChange(of: renaming.text) { renaming.error = nil }
    }
}

/// A workspace carrying the tag: its callsign on `sunken`, its name in the help, « × » to take
/// the tag off it.
private struct TagWorkspaceChip: View {
    let workspace: TagWorkspaceView
    let tag: String
    let onRemove: () -> Void

    var body: some View {
        HStack(spacing: 2) {
            CallsignText(workspace.callsign, size: 11)
                .foregroundStyle(Palette.ink2)
                .help(workspace.name)
            Button(action: onRemove) {
                Image(systemName: "xmark")
                    .font(.system(size: 8, weight: .bold))
                    .foregroundStyle(Palette.ink3)
                    .frame(width: 14, height: 14)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(tr("Retirer « \(tag) » de \(workspace.name)"))
            .accessibilityLabel(tr("Retirer « \(tag) » de \(workspace.name)"))
        }
        .padding(.leading, 6)
        .padding(.trailing, 2)
        .frame(height: 20)
        .background(
            RoundedRectangle(cornerRadius: 4, style: .continuous)
                .fill(Palette.sunken)
        )
        .fixedSize()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(workspace.name)
    }
}
