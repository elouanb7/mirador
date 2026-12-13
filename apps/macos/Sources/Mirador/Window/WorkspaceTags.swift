import MiradorCore
import SwiftUI

/// The tags of a workspace in its menus: the user's own categories (« Freelance », « Perso »),
/// ticked when in use, then « Gérer les tags… », which opens the tag picker (TagPicker.swift).
struct WorkspaceTagItems: View {
    let workspace: WorkspaceView
    let actions: WorkspaceActions
    /// « Gérer les tags… » : the picker, where the menu came from.
    let onManage: () -> Void

    var body: some View {
        let offered = WorkspaceTags.merged(actions.tags.map(\.name), workspace.tags)
        let isFull = WorkspaceTags.isFull(workspace.tags)
        ForEach(offered, id: \.self) { tag in
            let isOn = WorkspaceTags.contains(workspace.tags, tag)
            Toggle(tag, isOn: Binding(
                get: { isOn },
                set: { isOn in
                    actions.setTags(workspace.id, isOn
                        ? workspace.tags + [tag]
                        : workspace.tags.filter { !WorkspaceTags.same($0, tag) })
                }
            ))
            .disabled(isFull && !isOn)
        }
        if !offered.isEmpty {
            Divider()
        }
        Button(tr("Gérer les tags…")) {
            // After the menu has closed: a bubble shown from inside it would not stay.
            DispatchQueue.main.async { onManage() }
        }
    }
}

/// One of the workspace's tags in a small capsule (its page), with its « × » when it can be taken
/// off.
struct TagChip: View {
    let tag: String
    var onRemove: (() -> Void)?

    var body: some View {
        HStack(spacing: 3) {
            Text(tag)
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
            if let onRemove {
                Button(action: onRemove) {
                    Image(systemName: "xmark")
                        .font(.system(size: 8, weight: .bold))
                        .foregroundStyle(Palette.ink3)
                }
                .buttonStyle(.plain)
                .help(tr("Retirer le tag"))
                .accessibilityLabel(tr("Retirer \(tag)"))
            }
        }
        .padding(.horizontal, 7)
        .frame(height: 18)
        .background(Capsule().strokeBorder(Palette.line, lineWidth: 1))
        .fixedSize()
    }
}

/// Comparing tags. The core keeps one spelling per tag; here only what the menus need.
@MainActor
enum WorkspaceTags {
    /// Case and accents aside, as the core compares them.
    static func same(_ a: String, _ b: String) -> Bool {
        fold(a) == fold(b)
    }

    static func contains(_ tags: [String], _ tag: String) -> Bool {
        tags.contains { same($0, tag) }
    }

    /// Every tag offered, by name, one spelling each.
    static func merged(_ lists: [String]...) -> [String] {
        var kept: [String] = []
        for tag in lists.joined() where !contains(kept, tag) {
            kept.append(tag)
        }
        return kept.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    private static func fold(_ text: String) -> String {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
            .trimmingCharacters(in: .whitespaces)
    }

    /// The workspace has as many tags as the core keeps: no other can be added.
    static func isFull(_ tags: [String]) -> Bool {
        tagQuery(query: "", all: [], chosen: tags).full
    }
}

/// The tag the lists are filtered by, shared by the overview and the sidebar and kept between
/// launches: "" for every workspace, `none` for those without a tag. What waits for an answer
/// is never filtered out.
enum WorkspaceTagFilter {
    static let key = "workspaces.filter.tag"
    static let none = "\u{0}none"

    @MainActor
    static func matches(_ workspace: WorkspaceView, _ filter: String) -> Bool {
        switch filter {
        case "": true
        case none: workspace.tags.isEmpty
        default: WorkspaceTags.contains(workspace.tags, filter)
        }
    }

    static func label(_ filter: String) -> String {
        switch filter {
        case "": tr("Tous les tags")
        case none: tr("Sans tag")
        default: filter
        }
    }
}

/// « Tous les tags », each tag in use, « Sans tag ».
struct TagFilterMenuItems: View {
    let tags: [String]
    @Binding var filter: String

    var body: some View {
        Button(tr("Tous les tags")) { filter = "" }
        Divider()
        ForEach(tags, id: \.self) { tag in
            Button {
                filter = tag
            } label: {
                if WorkspaceTags.same(filter, tag) {
                    Label(tag, systemImage: "checkmark")
                } else {
                    Text(tag)
                }
            }
        }
        Divider()
        Button(tr("Sans tag")) { filter = WorkspaceTagFilter.none }
    }
}

