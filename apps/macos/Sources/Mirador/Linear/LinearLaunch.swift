import MiradorCore
import SwiftUI

// An issue launched from Mirador becomes a new task: its request in the composer, the issue
// beside it. The user reads it, changes it and sends it, in Mirador or in an editor; a copy made
// for it takes the branch Linear suggests, so that Linear follows the pull request by itself.

enum LinearLaunch {
    static var help: String {
        tr("La demande s’ouvre dans une nouvelle tâche, à relire et à envoyer. L’issue passe ensuite en In Progress.")
    }
}

/// The issue a new conversation is about, over the composer's field, like a joined file. Taken
/// off, the request goes alone: nothing changes in Linear.
struct LinearIssueChip: View {
    let task: LinearIssueTask
    let onRemove: () -> Void

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "checklist")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .frame(width: 16)
                .padding(.leading, 4)
                .accessibilityHidden(true)
            Text(task.identifier)
                .font(.system(size: 12, weight: .medium, design: .monospaced))
                .foregroundStyle(Palette.ink)
                .fixedSize()
            Text(task.title)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
                .truncationMode(.tail)
                .frame(maxWidth: 260, alignment: .leading)
                .fixedSize(horizontal: true, vertical: false)
            ToolbarIconButton(label: tr("Détacher \(task.identifier)"), size: 20, radius: 5, action: onRemove) {
                Image(systemName: "xmark")
                    .font(.system(size: 9, weight: .bold))
                    .foregroundStyle(Palette.ink3)
            }
        }
        .padding(.leading, 4)
        .padding(.trailing, 6)
        .frame(height: 32)
        .background(RoundedRectangle(cornerRadius: 8, style: .continuous).fill(Palette.controlFill))
        .help(help)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Issue Linear : \(task.identifier) \(task.title)"))
    }

    private var help: String {
        guard let branch = task.branch else { return task.title }
        return "\(task.title)\n\(tr("Dans une copie : branche \(branch), que Linear reconnaît."))"
    }
}

/// Under the composer: Claude Code does not have Linear's tools, and the command that adds them.
/// Mirador never runs it.
struct LinearToolsLine: View {
    let tools: LinearAgentTools

    var body: some View {
        HStack(alignment: .top, spacing: Theme.Space.s2) {
            Image(systemName: "info.circle")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .padding(.top, 1)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 6) {
                Text(tools.label)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
                HStack(spacing: 4) {
                    Text(tools.command)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(Palette.ink)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                    ChatCopyButton(label: tr("Copier la commande"), text: { tools.command }, size: 22)
                }
                .padding(.leading, 8)
                .padding(.trailing, 4)
                .padding(.vertical, 3)
                .background(RoundedRectangle(cornerRadius: 6, style: .continuous).fill(Palette.controlFill))
            }
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .contain)
    }
}

// MARK: - In a workspace's queue

/// The issues assigned to the user that go to a workspace, under its queued tasks: each launches
/// on a click, never by itself.
struct LinearToLaunchRows: View {
    let issues: [LinearIssueView]
    let onLaunch: (LinearIssueView) -> Void
    var onOpen: (LinearIssueView) -> Void = { _ in }

    /// Past this, the Linear page shows them better.
    private static let shownCount = 5

    @State private var showsAll = false

    var body: some View {
        // One more alone shows rather than a button for it.
        let shown = showsAll || issues.count <= Self.shownCount + 1 ? issues : Array(issues.prefix(Self.shownCount))
        VStack(spacing: 0) {
            ForEach(shown, id: \.id) { issue in
                Rectangle().fill(Palette.line).frame(height: 1)
                LinearToLaunchRow(issue: issue, onLaunch: { onLaunch(issue) }, onOpen: { onOpen(issue) })
            }
            if issues.count > shown.count {
                Rectangle().fill(Palette.line).frame(height: 1)
                Button(tr("Voir les \(issues.count - shown.count) autres")) { showsAll = true }
                    .buttonStyle(.window(.quiet, size: .sm))
                    .frame(maxWidth: .infinity, minHeight: 36)
            }
        }
    }
}

private struct LinearToLaunchRow: View {
    let issue: LinearIssueView
    let onLaunch: () -> Void
    let onOpen: () -> Void

    @State private var isHovered = false

    var body: some View {
        HStack(spacing: Theme.Space.s3) {
            LinearPriorityIcon(priority: issue.priority, label: issue.priorityLabel)
                .frame(width: 20, alignment: .trailing)
            Button(action: onOpen) {
                HStack(spacing: Theme.Space.s2) {
                    Text(issue.identifier)
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Palette.ink3)
                        .fixedSize()
                    Text(issue.title)
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    if let due = issue.dueLabel {
                        LinearDueChip(label: due, isOverdue: issue.overdue)
                            .font(.system(size: 12))
                            .fixedSize()
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(tr("Voir l’issue dans la page Linear"))
            Button(tr("Lancer"), action: onLaunch)
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
                .help(LinearLaunch.help)
        }
        .padding(.horizontal, Theme.Space.s3)
        .padding(.vertical, Theme.Space.s2)
        .frame(minHeight: 44)
        .background(isHovered ? Palette.hover : .clear)
        .onHover { isHovered = $0 }
        .accessibilityElement(children: .contain)
    }
}

/// The issues to launch and what their rows do, handed down by the main window.
struct LinearToLaunch {
    var issues: [LinearIssueView] = []
    var launch: (LinearIssueView) -> Void = { _ in }
    var open: (LinearIssueView) -> Void = { _ in }

    func issues(in workspaceId: Int64) -> [LinearIssueView] { issues.filter { $0.workspaceId == workspaceId } }
}

extension EnvironmentValues {
    /// Set by the main window; empty elsewhere.
    @Entry var linearToLaunch = LinearToLaunch()
    /// « Créer une issue », prefilled; nil without a Linear key: nothing offers it.
    @Entry var writeLinearIssue: ((LinearNewIssueSeed) -> Void)? = nil
}
