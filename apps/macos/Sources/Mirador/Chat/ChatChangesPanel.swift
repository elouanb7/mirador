import AppKit
import MiradorCore
import SwiftUI

/// « Modifications », at the right of the thread: the files Claude changed in the conversation,
/// the latest changed first, each with the lines added and removed. A click goes to its latest
/// change in the thread and opens it.
struct ChatChangesPanel: View {
    let changes: ConversationChangesView
    let onSelect: (ChangedFileView) -> Void
    let onClose: () -> Void

    @Environment(\.chatStaticRendering) private var isStatic
    @Environment(\.chatSpeaker) private var speaker

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    Text(tr("Modifications"))
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(Palette.ink)
                        .accessibilityAddTraits(.isHeader)
                    Spacer(minLength: 0)
                    ChatIconButton(label: tr("Fermer les modifications"), systemImage: "xmark", size: 24, action: onClose)
                }
                HStack(spacing: 8) {
                    Text(tr(changes.files.count, one: "\(changes.files.count) fichier", other: "\(changes.files.count) fichiers"))
                        .foregroundStyle(Palette.ink2)
                    ChangeCounts(added: changes.addedLabel, removed: changes.removedLabel)
                }
                .font(.system(size: 12))
                .help(tr("Lignes ajoutées et supprimées par les modifications de \(speaker) dans cette conversation, sans celles de ses commandes"))
            }
            .padding(.horizontal, 16)
            .padding(.top, 14)
            .padding(.bottom, 10)

            list
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }
        .frame(width: ChatPanelSize.linksWidth)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Modifications"))
    }

    @ViewBuilder
    private var list: some View {
        if isStatic {
            Color.clear
                .overlay(alignment: .top) { rows.fixedSize(horizontal: false, vertical: true) }
                .clipped()
        } else {
            ScrollView { rows }
        }
    }

    private var rows: some View {
        LazyVStack(alignment: .leading, spacing: 0) {
            ForEach(changes.files, id: \.path) { file in
                ChangedFileRow(file: file) { onSelect(file) }
            }
        }
        .padding(.horizontal, 8)
        .padding(.bottom, 12)
    }
}

/// « +2,8 k −217 », in the core's words.
struct ChangeCounts: View {
    let added: String
    let removed: String

    var body: some View {
        HStack(spacing: 6) {
            if !added.isEmpty { Text(added).foregroundStyle(Palette.done) }
            if !removed.isEmpty { Text(removed).foregroundStyle(Palette.danger) }
        }
        .font(.system(size: 12, design: .monospaced))
        .lineLimit(1)
        .fixedSize()
    }
}

/// A changed file: its name then its folder, what happened and when, the lines at the right.
private struct ChangedFileRow: View {
    let file: ChangedFileView
    let onSelect: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: onSelect) {
            HStack(alignment: .top, spacing: 8) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(name)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Text(folder.isEmpty ? file.label : "\(file.label) · \(folder)")
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Spacer(minLength: 4)
                VStack(alignment: .trailing, spacing: 1) {
                    ChangeCounts(
                        added: file.added > 0 ? "+\(file.added)" : "",
                        removed: file.removed > 0 ? "−\(file.removed)" : ""
                    )
                    Text(file.time)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(Palette.ink3)
                }
            }
            .padding(8)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(isHovered ? Palette.hover : .clear)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(file.path)
        .contextMenu {
            Button(tr("Afficher dans la conversation"), action: onSelect)
            if FileManager.default.fileExists(atPath: file.path) {
                let url = URL(fileURLWithPath: file.path)
                Button(tr("Ouvrir")) { NSWorkspace.shared.open(url) }
                Button(tr("Afficher dans le Finder")) { NSWorkspace.shared.activateFileViewerSelecting([url]) }
            }
            Button(tr("Copier le chemin")) { ChatPasteboard.copy(file.path) }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(file.name), \(file.label), \(tr("\(file.added) lignes ajoutées, \(file.removed) supprimées")), \(file.time)")
        .accessibilityHint(tr("Afficher le message"))
        .accessibilityAddTraits(.isButton)
    }

    private var name: String { (file.name as NSString).lastPathComponent }
    private var folder: String { (file.name as NSString).deletingLastPathComponent }
}
