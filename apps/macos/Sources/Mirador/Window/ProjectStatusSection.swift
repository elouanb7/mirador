import MiradorCore
import SwiftUI

/// « État du projet » on a workspace's page, read from the `STATUS.md` of its folders (the core
/// reads each one, the most recently written first). One file: its « En cours » sections at its
/// head (one per task, each with the session that writes it), then its four lists two by two.
/// Several (a `.code-workspace` with one repository per folder): a block per folder titled with
/// its name, the newest open, the others folded to one line (its name, when it was written,
/// « 2 à valider · 1 bloquant », the gauge of its first task and « +1 »).
struct ProjectStatusSection: View {
    let workspace: WorkspaceView
    /// Milliseconds since 1970, for « il y a 5 min ».
    let now: Int64
    /// A task's session name: its conversation in the chat.
    var onOpenSession: (String) -> Void = { _ in }

    /// Folders opened or folded by hand, by path; otherwise only the first one is open.
    @State private var unfolded: [String: Bool] = [:]

    private var folders: [FolderStatusView] { workspace.statusFolders }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                Text(tr("État du projet"))
                    .font(.system(size: 15, weight: .medium))
                    .foregroundStyle(Palette.ink)
                    .accessibilityAddTraits(.isHeader)
                Text("STATUS.md")
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                Spacer(minLength: Theme.Space.s2)
                if folders.count > 1 {
                    Text(tr(folders.count, one: "\(folders.count) dossier", other: "\(folders.count) dossiers"))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                } else if let updatedAt = folders.first?.status.updatedAt {
                    Text(tr("Mis à jour \(timeAgo(nowMs: now, atMs: updatedAt))"))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                }
            }
            switch folders.count {
            case 0:
                VStack(alignment: .leading, spacing: 2) {
                    Text(tr("Pas de STATUS.md"))
                        .font(.system(size: 13, weight: .medium))
                        .foregroundStyle(Palette.ink)
                    Text(tr("Mirador le lit à la racine de chaque dossier du workspace."))
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink2)
                }
                .padding(Theme.Space.s4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .controlPanel()
            case 1:
                StatusFileContent(status: folders[0].status, onOpenSession: onOpenSession)
                    .controlPanel()
            default:
                VStack(spacing: 0) {
                    ForEach(Array(folders.enumerated()), id: \.element.folder) { index, folder in
                        if index > 0 {
                            StatusRule(horizontal: true)
                        }
                        folderBlock(folder, isOpen: isOpen(folder, index: index))
                    }
                }
                .controlPanel()
            }
        }
    }

    private func isOpen(_ folder: FolderStatusView, index: Int) -> Bool {
        unfolded[folder.folder] ?? (index == 0)
    }

    @ViewBuilder
    private func folderBlock(_ folder: FolderStatusView, isOpen: Bool) -> some View {
        VStack(spacing: 0) {
            Button {
                unfolded[folder.folder] = !isOpen
            } label: {
                FolderStatusLine(folder: folder, now: now, isOpen: isOpen)
            }
            .buttonStyle(.plain)
            .help(isOpen ? tr("Replier \(folder.folder)") : tr("Déplier \(folder.folder)"))
            .accessibilityValue(isOpen ? tr("Déplié") : tr("Replié"))
            if isOpen {
                StatusRule(horizontal: true)
                StatusFileContent(status: folder.status, onOpenSession: onOpenSession)
            }
        }
    }
}

/// A folder's line: its name and when its file was written; folded, what asks for the user and
/// the gauge of its task.
private struct FolderStatusLine: View {
    let folder: FolderStatusView
    let now: Int64
    let isOpen: Bool

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            Image(systemName: "chevron.right")
                .font(.system(size: 10, weight: .semibold))
                .foregroundStyle(Palette.ink3)
                .rotationEffect(.degrees(isOpen ? 90 : 0))
                .frame(width: 12)
                .accessibilityHidden(true)
            Text(folder.name)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
            if let updatedAt = folder.status.updatedAt {
                Text(tr("modifié \(timeAgo(nowMs: now, atMs: updatedAt))"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
            }
            Spacer(minLength: Theme.Space.s3)
            if !isOpen {
                if !folder.countsLabel.isEmpty {
                    Text(folder.countsLabel)
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink2)
                        .lineLimit(1)
                }
                if let task = folder.status.tasks.first(where: { $0.totalCount > 0 }) {
                    TaskProgressBadge(
                        progress: task,
                        note: folder.tasksLabel,
                        others: folder.status.tasks.count - 1)
                }
            }
        }
        .padding(.horizontal, Theme.Space.s4)
        .frame(height: 44)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(isHovered ? Palette.hover : .clear)
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .accessibilityElement(children: .combine)
    }
}

/// One `STATUS.md`: each « En cours » section first, in the file's order (TaskProgress.swift),
/// then its four lists two by two.
private struct StatusFileContent: View {
    let status: ProjectStatusView
    let onOpenSession: (String) -> Void

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(status.tasks.enumerated()), id: \.offset) { _, task in
                TaskProgressBlock(progress: task, onOpenSession: onOpenSession)
                StatusRule(horizontal: true)
            }
            HStack(alignment: .top, spacing: 0) {
                StatusCell(title: tr("Fait récemment"), items: status.done)
                StatusRule(horizontal: false)
                StatusCell(title: tr("À valider"), items: status.toValidate, isSignal: true)
            }
            .fixedSize(horizontal: false, vertical: true)
            StatusRule(horizontal: true)
            HStack(alignment: .top, spacing: 0) {
                StatusCell(title: tr("Prochaine étape"), items: status.next)
                StatusRule(horizontal: false)
                StatusCell(title: tr("Bloquants"), items: status.blockers)
            }
            .fixedSize(horizontal: false, vertical: true)
        }
    }
}

private struct StatusCell: View {
    let title: String
    let items: [String]
    var isSignal = false

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            Text(title)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(isSignal && !items.isEmpty ? Palette.signalText : Palette.ink2)
            if items.isEmpty {
                Text(tr("Aucun élément."))
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink3)
            } else {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array(items.enumerated()), id: \.offset) { _, item in
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Text("•")
                                .foregroundStyle(Palette.ink3)
                            Text(item)
                                .foregroundStyle(Palette.ink)
                                .fixedSize(horizontal: false, vertical: true)
                                .textSelection(.enabled)
                        }
                        .font(.system(size: 13))
                        .lineSpacing(2)
                    }
                }
            }
        }
        .padding(.vertical, Theme.Space.s4)
        .padding(.horizontal, 20)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

private struct StatusRule: View {
    let horizontal: Bool

    var body: some View {
        Rectangle()
            .fill(Palette.line)
            .frame(width: horizontal ? nil : 1, height: horizontal ? 1 : nil)
    }
}

extension WorkspaceView {
    /// Its folders' `STATUS.md`, the newest first; the first folder's alone when the view came
    /// without them (sample data).
    var statusFolders: [FolderStatusView] {
        if !folderStatuses.isEmpty { return folderStatuses }
        guard let projectStatus else { return [] }
        let folder = folders.first ?? ""
        return [FolderStatusView(
            name: URL(fileURLWithPath: folder).lastPathComponent, folder: folder,
            status: projectStatus, countsLabel: "", tasksLabel: nil)]
    }
}
