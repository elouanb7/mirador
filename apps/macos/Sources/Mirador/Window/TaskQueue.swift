import MiradorCore
import Observation
import SwiftUI

// « File de tâches » (core `task_queue`): the tasks written ahead for a workspace. On its page
// they are added, ordered, edited and removed; in « Vue d’ensemble » the next one is proposed
// under the session that just finished. Nothing starts without « Lancer ».

/// Owned by `AppModel`: every queue, what is proposed, and the launches under way.
@MainActor
@Observable
final class TaskQueueState {
    /// Each workspace's in order.
    var tasks: [QueuedTaskView] = []
    var proposals: [TaskProposalView] = []
    /// The tasks whose editor is opening, by id.
    var launching: Set<Int64> = []
}

/// What the queue reads and calls. `AppModel` provides it; the previews show samples. Every
/// call follows a click or ↩ of the user's.
@MainActor
protocol TaskQueueModel: AnyObject {
    var taskQueue: TaskQueueState { get }
    /// « Mettre en file ». False when it was not kept (why goes to `lastError`).
    func queueTask(_ text: String, in workspaceId: Int64) -> Bool
    func editQueuedTask(_ id: Int64, text: String) -> Bool
    func moveQueuedTask(_ id: Int64, to index: Int)
    func removeQueuedTask(_ id: Int64)
    /// « Lancer »: the editor opens with the task filled in, or a session starts in Mirador with
    /// it; then it leaves the queue. The new session's id when Mirador runs it. A failure goes
    /// to `lastError` and the task stays.
    func launchQueuedTask(_ task: QueuedTaskView, inMirador: Bool) async -> String?
}

extension AppModel: TaskQueueModel {
    func queueTask(_ text: String, in workspaceId: Int64) -> Bool {
        send { try $0.queueTask(workspaceId: workspaceId, text: text) }
        return lastError == nil
    }

    func editQueuedTask(_ id: Int64, text: String) -> Bool {
        send { try $0.editQueuedTask(id: id, text: text) }
        return lastError == nil
    }

    func moveQueuedTask(_ id: Int64, to index: Int) {
        send { try $0.moveQueuedTask(id: id, index: UInt32(clamping: index)) }
    }

    func removeQueuedTask(_ id: Int64) {
        send { try $0.removeQueuedTask(id: id) }
    }

    func launchQueuedTask(_ task: QueuedTaskView, inMirador: Bool) async -> String? {
        guard taskQueue.launching.insert(task.id).inserted else { return nil }
        defer { taskQueue.launching.remove(task.id) }
        if !inMirador { raiseEditorWindow(ofWorkspace: task.workspaceId) }
        let started = StartedSession()
        await background { core in
            if inMirador {
                started.id = try core.launchQueuedTaskHosted(id: task.id)
            } else {
                try core.launchQueuedTask(id: task.id)
            }
        }
        return started.id
    }

    /// Called with every new state (the core reads its base only: quick).
    func reloadTaskQueue() {
        guard let core else { return }
        if let tasks = try? core.queuedTasks(), tasks != taskQueue.tasks { taskQueue.tasks = tasks }
        if let proposals = try? core.proposedTasks(), proposals != taskQueue.proposals {
            taskQueue.proposals = proposals
        }
    }
}

/// Carries the core's answer out of `background` (written there, read after the await).
private final class StartedSession: @unchecked Sendable {
    var id: String?
}

/// The queues and their calls, handed down by the main window to its pages.
struct TaskQueueActions {
    var tasks: [QueuedTaskView] = []
    var proposals: [TaskProposalView] = []
    var launching: Set<Int64> = []
    /// A queued task starts in Mirador, as « Lancer » does by default (the previews': in the
    /// editor). The editor is the composer's menu's, for a task launched at once.
    var launchesInMirador = false
    var add: (Int64, String) -> Bool = { _, _ in false }
    var edit: (Int64, String) -> Bool = { _, _ in false }
    var move: (Int64, Int) -> Void = { _, _ in }
    var remove: (Int64) -> Void = { _ in }
    var launch: (QueuedTaskView) -> Void = { _ in }

    func tasks(in workspaceId: Int64) -> [QueuedTaskView] { tasks.filter { $0.workspaceId == workspaceId } }
    func proposal(for sessionId: String) -> TaskProposalView? { proposals.first { $0.sessionId == sessionId } }
}

extension TaskQueueActions {
    /// `state`: where the launch shows (its toast, or the new session's conversation).
    @MainActor
    init(model: some WindowModel, state: WindowState) {
        guard let queue = model as? any TaskQueueModel else { return }
        tasks = queue.taskQueue.tasks
        proposals = queue.taskQueue.proposals
        launching = queue.taskQueue.launching
        let inMirador = model is any ChatModel
        launchesInMirador = inMirador
        add = { id, text in queue.queueTask(text, in: id) }
        edit = { id, text in queue.editQueuedTask(id, text: text) }
        move = { id, index in withAnimation(.easeOut(duration: 0.2)) { queue.moveQueuedTask(id, to: index) } }
        remove = { id in withAnimation(.easeOut(duration: 0.2)) { queue.removeQueuedTask(id) } }
        launch = { task in
            let editor = model.workspaces.first { $0.id == task.workspaceId }?.launchEditorName ?? tr("l’éditeur")
            Task {
                let session = await queue.launchQueuedTask(task, inMirador: inMirador)
                // What failed shows as a toast already (`lastError`).
                guard model.lastError == nil else { return }
                if let session {
                    state.chat.open(.session(session))
                } else if !inMirador {
                    state.show(WindowToast(message: tr("Tâche ouverte dans \(editor), prête à être envoyée.")), for: 6)
                }
            }
        }
    }
}

extension EnvironmentValues {
    /// Set by the main window; empty elsewhere.
    @Entry var taskQueue = TaskQueueActions()
}

// MARK: - On a workspace's page

/// « File de tâches »: the workspace's tasks in order, each with its launch, then a field to add
/// one.
struct TaskQueueSection: View {
    let workspace: WorkspaceView
    /// The previews' task being edited, and the one whose row is under the pointer.
    var previewEditing: Int64?
    var previewHovered: Int64?

    @Environment(\.taskQueue) private var queue
    @State private var newTask = ""
    @State private var editing: Int64?
    @State private var editedText = ""
    @State private var removing: QueuedTaskView?

    var body: some View {
        let tasks = queue.tasks(in: workspace.id)
        ControlSection(title: tr("File de tâches"), count: tasks.isEmpty ? nil : tasks.count) {
            if !tasks.isEmpty {
                Text(tr("Chaque tâche se lance d’un clic"))
            }
        } content: {
            VStack(spacing: 0) {
                ForEach(Array(tasks.enumerated()), id: \.element.id) { index, task in
                    if (editing ?? previewEditing) == task.id {
                        QueueField(
                            text: editing == nil ? .constant(task.text) : $editedText,
                            placeholder: tr("Tâche"),
                            action: tr("Enregistrer"),
                            onCommit: { text in if queue.edit(task.id, text) { editing = nil } },
                            onCancel: { editing = nil }
                        )
                    } else {
                        QueuedTaskRow(
                            task: task,
                            index: index,
                            count: tasks.count,
                            isLaunching: queue.launching.contains(task.id),
                            launchHelp: launchHelp,
                            isPreviewHovered: previewHovered == task.id,
                            onLaunch: { queue.launch(task) },
                            onMove: { queue.move(task.id, $0) },
                            onEdit: {
                                editedText = task.text
                                editing = task.id
                            },
                            onRemove: { removing = task }
                        )
                    }
                    Rectangle().fill(Palette.line).frame(height: 1)
                }
                QueueField(
                    text: $newTask,
                    placeholder: tasks.isEmpty
                        ? tr("Ajouter une tâche à faire ensuite dans ce projet")
                        : tr("Ajouter une tâche"),
                    action: tr("Ajouter"),
                    // Empty again once the task is kept, ready for the next one.
                    onCommit: { text in if queue.add(workspace.id, text) { newTask = "" } }
                )
            }
            .controlPanel()
        }
        .alert(
            tr("Retirer cette tâche de la file ?"),
            isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
            presenting: removing
        ) { task in
            Button(tr("Retirer"), role: .destructive) { queue.remove(task.id) }
            Button(tr("Annuler"), role: .cancel) {}
        } message: { task in
            Text(task.text)
        }
    }

    private var launchHelp: String {
        queue.launchesInMirador
            ? tr("Une session démarre dans Mirador, la tâche pour premier message")
            : tr("\(workspace.launchEditorName) s’ouvre avec la tâche pré-remplie")
    }
}

/// A queued task: its place, its text, « Lancer » and what orders or changes it.
private struct QueuedTaskRow: View {
    let task: QueuedTaskView
    let index: Int
    let count: Int
    let isLaunching: Bool
    let launchHelp: String
    let isPreviewHovered: Bool
    let onLaunch: () -> Void
    let onMove: (Int) -> Void
    let onEdit: () -> Void
    let onRemove: () -> Void

    @State private var isHovered = false

    private var showsOrder: Bool { isHovered || isPreviewHovered }

    var body: some View {
        HStack(spacing: Theme.Space.s3) {
            Text("\(index + 1)")
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(Palette.ink3)
                .frame(width: 20, alignment: .trailing)
                .accessibilityLabel(tr("Tâche \(index + 1) sur \(count)"))
            Text(task.text)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .lineLimit(2)
                .truncationMode(.tail)
                .help(task.text)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 2) {
                icon("chevron.up", tr("Monter"), isEnabled: index > 0) { onMove(index - 1) }
                icon("chevron.down", tr("Descendre"), isEnabled: index + 1 < count) { onMove(index + 1) }
                icon("pencil", tr("Modifier"), action: onEdit)
                icon("trash", tr("Retirer de la file"), action: onRemove)
            }
            // Always there for the keyboard and VoiceOver, drawn under the pointer.
            .opacity(showsOrder ? 1 : 0)
            Button(isLaunching ? tr("Ouverture…") : tr("Lancer"), action: onLaunch)
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
                .disabled(isLaunching)
                .help(launchHelp)
        }
        .padding(.leading, Theme.Space.s3)
        .padding(.trailing, Theme.Space.s3)
        .padding(.vertical, Theme.Space.s2)
        .frame(minHeight: 44)
        .background(showsOrder ? Palette.hover : .clear)
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .contextMenu {
            Button(tr("Lancer"), systemImage: "play", action: onLaunch).disabled(isLaunching)
            Divider()
            Button(tr("Placer en premier"), systemImage: "arrow.up.to.line") { onMove(0) }.disabled(index == 0)
            Button(tr("Monter"), systemImage: "chevron.up") { onMove(index - 1) }.disabled(index == 0)
            Button(tr("Descendre"), systemImage: "chevron.down") { onMove(index + 1) }.disabled(index + 1 == count)
            Divider()
            Button(tr("Modifier"), systemImage: "pencil", action: onEdit)
            Button(tr("Retirer de la file"), systemImage: "trash", action: onRemove)
        }
        .accessibilityElement(children: .contain)
    }

    private func icon(
        _ name: String, _ label: String, isEnabled: Bool = true, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: name)
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(Palette.ink2)
                .frame(width: 24, height: 24)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!isEnabled)
        .opacity(isEnabled ? 1 : 0.35)
        .help(label)
        .accessibilityLabel(label)
    }
}

/// A task being written, new or edited: ↩ keeps it, ⌥↩ goes to the next line, Échap leaves an
/// edit.
private struct QueueField: View {
    @Binding var text: String
    let placeholder: String
    let action: String
    let onCommit: (String) -> Void
    /// Nil: the field stays (a new task).
    var onCancel: (() -> Void)?

    @FocusState private var isFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    var body: some View {
        HStack(spacing: Theme.Space.s3) {
            Image(systemName: onCancel == nil ? "plus" : "pencil")
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(Palette.ink3)
                .frame(width: 20, alignment: .trailing)
                .accessibilityHidden(true)
            Group {
                if drawsFieldsAsText {
                    // The renderer cannot draw a text field.
                    Text(text.isEmpty ? placeholder : text)
                        .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                        .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    TextField(placeholder, text: $text, axis: .vertical)
                        .textFieldStyle(.plain)
                        .lineLimit(1...6)
                        .focused($isFocused)
                        .onSubmit(commit)
                        .onExitCommand { onCancel?() }
                }
            }
            .font(.system(size: 13))
            if let onCancel {
                Button(tr("Annuler"), action: onCancel)
                    .buttonStyle(.window(.quiet, size: .sm))
                    .fixedSize()
            }
            if onCancel != nil || !trimmed.isEmpty {
                Button(action, action: commit)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .fixedSize()
                    .disabled(trimmed.isEmpty)
            }
        }
        .padding(.horizontal, Theme.Space.s3)
        .padding(.vertical, Theme.Space.s2)
        .frame(minHeight: 44)
        .onAppear { if onCancel != nil { isFocused = true } }
    }

    private func commit() {
        guard !trimmed.isEmpty else { return }
        onCommit(trimmed)
        isFocused = true
    }
}

// MARK: - In « Vue d’ensemble »

/// Under the session that just finished: the workspace's next task, quiet, with « Lancer ».
struct NextTaskLine: View {
    let proposal: TaskProposalView
    let queue: TaskQueueActions

    var body: some View {
        let isLaunching = queue.launching.contains(proposal.task.id)
        HStack(spacing: Theme.Space.s2) {
            Image(systemName: "arrow.forward.circle")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .accessibilityHidden(true)
            Text(tr("Tâche suivante : \(oneLine)"))
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
                .help(proposal.task.text)
            if proposal.then > 0 {
                Text(tr(Int(proposal.then), one: "puis \(Int(proposal.then)) autre", other: "puis \(Int(proposal.then)) autres"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize()
            }
            Spacer(minLength: Theme.Space.s2)
            Button(isLaunching ? tr("Ouverture…") : tr("Lancer")) { queue.launch(proposal.task) }
                .buttonStyle(.window(.quiet, size: .sm))
                .fixedSize()
                .disabled(isLaunching)
        }
        .accessibilityElement(children: .contain)
    }

    private var oneLine: String {
        proposal.task.text.split(whereSeparator: \.isNewline).joined(separator: " ")
    }
}

// MARK: - In the new-task panel

/// « Mettre en file », beside the launch of a new conversation: the request waits on the
/// project's page.
struct ChatQueueButton: View {
    let isEnabled: Bool
    let action: () -> Void

    @State private var isHovered = false
    @Environment(\.queuesWithIcon) private var isIconOnly
    @Environment(\.offersQueue) private var isOffered

    var body: some View {
        if isOffered { button }
    }

    private var button: some View {
        Button(action: action) {
            Group {
                if isIconOnly {
                    Image(systemName: "text.badge.plus")
                        .font(.system(size: 13, weight: .medium))
                        .frame(width: 30)
                } else {
                    Text(tr("Mettre en file"))
                        .font(.system(size: 12, weight: .medium))
                        .lineLimit(1)
                        .padding(.horizontal, 10)
                }
            }
            .foregroundStyle(isEnabled ? Palette.ink : Palette.ink3)
            .frame(height: 30)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(isHovered && isEnabled ? Palette.controlFillHover : Palette.controlFill)
            )
            .contentShape(Rectangle())
            .fixedSize()
        }
        .buttonStyle(.plain)
        .disabled(!isEnabled)
        .onHover { isHovered = $0 }
        .help(tr("Garder la demande dans la file du projet, sans rien lancer"))
        .accessibilityLabel(tr("Mettre en file"))
    }
}
