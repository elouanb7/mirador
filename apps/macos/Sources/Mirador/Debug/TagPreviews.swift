import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// The tags (Window/TagPicker.swift, Settings/WorkspaceTagsSection.swift): the picker's bubble
    /// with « pro » typed (two tags found, « Créer « pro » » offered), the bubble of a workspace
    /// that has all its tags, « Tags » in Réglages › Workspaces with three tags, while renaming
    /// one, and without any; the workspace's page with « Ajouter un tag » and with its chips.
    @MainActor
    static func renderTagPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        try write("tags-picker-query-\(suffix).png", scheme: scheme, to: directory) {
            TagPicker(chosen: ["Freelance", "Pro bono"], tags: TagSamples.pickerTags, query: "pro", onChange: { _ in })
                .tagBubble()
        }

        try write("tags-picker-full-\(suffix).png", scheme: scheme, to: directory) {
            TagPicker(chosen: TagSamples.fullChosen, tags: TagSamples.manyTags, onChange: { _ in })
                .tagBubble()
        }

        try write("tags-picker-empty-\(suffix).png", scheme: scheme, to: directory) {
            TagPicker(chosen: [], tags: [], onChange: { _ in })
                .tagBubble()
        }

        let workspaces = TagSamples.workspaces(data.workspaces)
        let settings = TagSettingsActions(tags: TagSamples.tags(of: workspaces))
        try write("tags-settings-\(suffix).png", scheme: scheme, to: directory) {
            WorkspaceTagsSection(workspaces: workspaces)
                .tagSettingsSheet(settings)
        }

        try write("tags-settings-rename-\(suffix).png", scheme: scheme, to: directory) {
            WorkspaceTagsSection(
                workspaces: workspaces,
                previewRenaming: TagRenaming(tag: "Perso", text: "", error: "Le nom ne peut pas être vide.")
            )
            .tagSettingsSheet(settings)
        }

        try write("tags-settings-empty-\(suffix).png", scheme: scheme, to: directory) {
            WorkspaceTagsSection(workspaces: workspaces.map { workspace in
                var copy = workspace
                copy.tags = []
                return copy
            })
            .tagSettingsSheet(TagSettingsActions())
        }

        // The section in its tab, under « Affichés » and « Masqués ».
        try write("tags-settings-page-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, workspaces: workspaces, selection: .settings, title: "Réglages", height: 1560) {
                SettingsPage(
                    model: nil,
                    workspaces: workspaces,
                    setAside: WindowSample.setAside,
                    onValidate: { _ in },
                    onIgnore: { _ in },
                    onRestore: { _ in },
                    onDetect: {},
                    preview: SettingsPreviewState(tab: .workspaces)
                )
                .pageBody
            }
            .environment(\.tagSettings, settings)
        }

        // The page's fiche: « Ajouter un tag » alone, then the chips and « + ».
        for (name, workspace) in [("tags-workspace-none", TagSamples.untagged(workspaces[5])), ("tags-workspace-some", workspaces[0])] {
            try write("\(name)-\(suffix).png", scheme: scheme, to: directory) {
                WindowReplica(data: data, workspaces: workspaces, selection: .workspace(workspace.id), title: workspace.name, height: 620) {
                    WorkspacePage(
                        workspace: workspace,
                        requests: [],
                        sessions: [],
                        workspaces: workspaces,
                        now: WindowSample.now,
                        onRequest: { _, _ in },
                        onOpenSession: { _ in },
                        onNewSession: {},
                        actions: WorkspaceActions(tags: TagSamples.tags(of: workspaces))
                    )
                    .pageBody
                }
            }
        }

        if scheme == .light {
            let entries = SettingsIndex.entries(keys: [], steps: [], workspaces: workspaces)
            for query in ["tag", "étiquette", "renommer"] {
                let titles = SettingsIndex.search(query, in: entries).map { "\($0.tab.title) › \($0.title)" }
                print("Search « \(query) » → \(titles.isEmpty ? "nothing" : titles.joined(separator: ", "))")
            }
        }
    }
}

private extension View {
    /// The bubble as the popover draws it: on `overlay`, rounded, on the desktop.
    func tagBubble() -> some View {
        self
            .background(Palette.overlay)
            .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: Theme.Radius.lg, style: .continuous)
                    .strokeBorder(Palette.line, lineWidth: 1)
            )
            .padding(Theme.Space.s6)
            .background(Palette.paper)
    }

    /// A settings section alone, at the width of the settings' content.
    func tagSettingsSheet(_ settings: TagSettingsActions) -> some View {
        self
            .environment(\.tagSettings, settings)
            .padding(Theme.Space.s6)
            .frame(width: 780, alignment: .topLeading)
            .background(Palette.paper)
    }
}

/// Tags of the samples.
@MainActor
private enum TagSamples {
    static let pickerTags: [TagView] = [
        tag("Freelance", 4), tag("Maison", 1), tag("Perso", 2), tag("Pro bono", 1), tag("Prospection", 2),
    ]

    static let manyTags: [TagView] = [
        tag("Client", 3), tag("Design", 2), tag("Freelance", 4), tag("Interne", 1), tag("Maison", 1),
        tag("Mobile", 2), tag("Perso", 2), tag("Pro bono", 1), tag("Prospection", 2), tag("Web", 5),
    ]

    /// Eight: as many as a workspace can have.
    static let fullChosen = ["Client", "Design", "Freelance", "Interne", "Mobile", "Pro bono", "Prospection", "Web"]

    private static func tag(_ name: String, _ count: UInt32) -> TagView {
        TagView(
            name: name, count: count,
            countLabel: tr(Int(count), one: "\(count) workspace", other: "\(count) workspaces"),
            workspaces: [])
    }

    /// Freelance on four of Atelier Nord's and Studio Bleu's, Perso on the two of their own,
    /// Prospection on one; « Référencement » has none.
    static func workspaces(_ list: [WorkspaceView]) -> [WorkspaceView] {
        let tags: [Int64: [String]] = [
            1: ["Freelance"], 2: ["Freelance"], 3: ["Freelance", "Prospection"], 4: ["Freelance"],
            5: ["Prospection"], 6: [], 7: ["Perso"], 8: ["Perso"],
        ]
        return list.map { workspace in
            var copy = workspace
            copy.tags = tags[workspace.id] ?? []
            return copy
        }
    }

    static func untagged(_ workspace: WorkspaceView) -> WorkspaceView {
        var copy = workspace
        copy.tags = []
        return copy
    }

    /// As the core sends them: by name, each with its workspaces by name.
    static func tags(of workspaces: [WorkspaceView]) -> [TagView] {
        WorkspaceTags.merged(workspaces.flatMap(\.tags)).map { name in
            let carriers = workspaces
                .filter { WorkspaceTags.contains($0.tags, name) }
                .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
            return TagView(
                name: name,
                count: UInt32(carriers.count),
                countLabel: tr(carriers.count, one: "\(carriers.count) workspace", other: "\(carriers.count) workspaces"),
                workspaces: carriers.map { TagWorkspaceView(id: $0.id, name: $0.name, callsign: $0.callsign) })
        }
    }
}
