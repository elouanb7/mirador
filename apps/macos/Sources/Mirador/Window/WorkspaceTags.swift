import AppKit
import MiradorCore
import SwiftUI

/// The tags of a workspace: the user's own categories (« Freelance », « Perso »). The menus
/// tick the tags in use; « Nouveau tag… » asks for a name.
struct WorkspaceTagItems: View {
    let workspace: WorkspaceView
    let actions: WorkspaceActions

    var body: some View {
        let offered = WorkspaceTags.merged(actions.allTags, workspace.tags)
        ForEach(offered, id: \.self) { tag in
            Toggle(tag, isOn: Binding(
                get: { WorkspaceTags.contains(workspace.tags, tag) },
                set: { isOn in
                    actions.setTags(workspace.id, isOn
                        ? workspace.tags + [tag]
                        : workspace.tags.filter { !WorkspaceTags.same($0, tag) })
                }
            ))
        }
        if !offered.isEmpty {
            Divider()
        }
        Button(tr("Nouveau tag…")) {
            // After the menu has closed: a modal from inside it would block its tracking.
            DispatchQueue.main.async {
                if let tag = WorkspaceTags.ask(for: workspace.name) {
                    actions.setTags(workspace.id, workspace.tags + [tag])
                }
            }
        }
    }
}

/// Small capsules with the workspace's tags (cards, page header).
struct TagChips: View {
    let tags: [String]
    /// « × » on each chip, on the workspace page.
    var onRemove: ((String) -> Void)?

    var body: some View {
        HStack(spacing: 4) {
            ForEach(tags, id: \.self) { tag in
                HStack(spacing: 3) {
                    Text(tag)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Palette.ink2)
                        .lineLimit(1)
                    if let onRemove {
                        Button {
                            onRemove(tag)
                        } label: {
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
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Tags : \(tags.joined(separator: ", "))"))
    }
}

/// Comparing and asking for tags. The core keeps one spelling per tag; here only what the
/// menus need.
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

    /// « Nouveau tag » : a small dialog; nil when cancelled or empty.
    static func ask(for workspaceName: String) -> String? {
        let alert = NSAlert()
        alert.messageText = tr("Nouveau tag")
        alert.informativeText = tr("Pour « \(workspaceName) ». Par exemple « Freelance », « Perso », « Maison ».")
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 260, height: 24))
        field.placeholderString = tr("Nom du tag")
        alert.accessoryView = field
        alert.addButton(withTitle: tr("Ajouter"))
        alert.addButton(withTitle: tr("Annuler"))
        alert.window.initialFirstResponder = field
        guard alert.runModal() == .alertFirstButtonReturn else { return nil }
        let tag = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        return tag.isEmpty ? nil : tag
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

