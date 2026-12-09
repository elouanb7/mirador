import MiradorCore
import SwiftUI

/// A workspace's editor window on « Vue d’ensemble »: its live picture, then its callsign, the
/// last line of its latest session and the shape of its state. A click on the picture brings
/// the window to the front; a click on the line opens the workspace's page.
struct WorkspaceTile: View {
    let workspace: WorkspaceView
    /// Right click: pin, open in the editor, hide.
    var actions = WorkspaceActions()
    let onOpen: () -> Void

    @State private var isHovered = false

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            CursorThumbnail(workspaceId: workspace.id)
            Button(action: onOpen) {
                HStack(spacing: Theme.Space.s2) {
                    CallsignChip(text: workspace.callsign, isWaiting: workspace.state == .waiting)
                    Text(workspace.lastLine)
                        .font(.system(size: 12))
                        .foregroundStyle(isHovered ? Palette.ink : Palette.ink2)
                        .lineLimit(1)
                        .truncationMode(.tail)
                    Spacer(minLength: 0)
                    StateGlyph(state: workspace.state, size: 11)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { isHovered = $0 }
            .help(tr("Voir le workspace \(workspace.name)"))
        }
        .contextMenu { WorkspaceContextMenu(workspace: workspace, actions: actions) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(workspace.name), \(workspace.stateLabel)")
    }
}

extension WorkspaceView {
    /// « 2 demandes », « 2 en cours » (the core's counters), or the core's word alone.
    var badgeLabel: String {
        switch state {
        case .waiting where waitingCount > 0:
            stateCountLabel(state: .waiting, count: waitingCount)
        case .running where runningCount > 0:
            stateCountLabel(state: .running, count: runningCount)
        default:
            stateLabel
        }
    }
}
