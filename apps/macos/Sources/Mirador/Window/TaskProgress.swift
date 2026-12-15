import MiradorCore
import SwiftUI

// « En cours » of a project's `STATUS.md`, read by the core (`TaskProgressView`): the task
// Claude works on, a thin gauge in `run` (the accent: what runs; never orange), « 3/7 », and
// its checklist. Static: the gauge moves when Claude ticks a box (the core watches the file of
// a workspace at work), nothing loops.

extension TaskProgressView {
    /// Share of the steps ticked, 0 without steps.
    var fraction: Double {
        totalCount == 0 ? 0 : Double(doneCount) / Double(totalCount)
    }

    /// The first step not ticked: the one under way.
    var currentStepIndex: Int? {
        steps.firstIndex { !$0.done }
    }
}

extension WorkspaceView {
    /// The task under way most recently written to, when it has steps to count: the compact
    /// gauge of « Vue d’ensemble ».
    var compactTask: TaskProgressView? {
        guard let task = taskProgress ?? projectStatus?.tasks.first, task.totalCount > 0 else { return nil }
        return task
    }

    /// The bubble of that gauge: every task under way, the newest first (the core ranks them).
    var overviewTasks: [TaskProgressView] {
        guard let task = compactTask else { return [] }
        return tasksInProgress.isEmpty ? [task] : tasksInProgress
    }

    /// The tasks the chat's header shows for a session working in `cwd`: the sections it writes,
    /// else the only one nobody is known to write (the core chooses).
    func sessionTasks(sessionId: String, cwd: String) -> [TaskProgressView] {
        guard compactTask != nil else { return [] }
        return tasksForSession(workspace: self, sessionId: sessionId, cwd: cwd)
    }
}

/// A 4-point track and its share in `run` (`UsageBar`'s shape).
struct TaskProgressBar: View {
    let fraction: Double

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Capsule()
            .fill(Palette.grid)
            .frame(height: 4)
            .overlay(alignment: .leading) {
                GeometryReader { proxy in
                    Capsule()
                        .fill(Palette.run)
                        .frame(width: proxy.size.width * min(max(fraction, 0), 1))
                }
            }
            // Once, when a box is ticked.
            .animation(reduceMotion ? nil : .easeOut(duration: 0.25), value: fraction)
            .accessibilityHidden(true)
    }
}

/// The compact gauge and « 3/7 », the task on hover: a workspace's row and tile in « Vue
/// d’ensemble ».
struct TaskProgressBadge: View {
    let progress: TaskProgressView
    var gaugeWidth: CGFloat = 36
    /// « + 1 autre tâche en cours », after the task in the help.
    var note: String? = nil
    /// Other tasks under way in the workspace's other folders: « +1 » after the count.
    var others = 0

    var body: some View {
        HStack(spacing: 4) {
            TaskProgressFigure(progress: progress, gaugeWidth: gaugeWidth)
            if others > 0 {
                Text("+\(others)")
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .fixedSize()
            }
        }
        .help(words)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("Tâche en cours"))
        .accessibilityValue(words)
    }

    private var words: String {
        [progress.summaryLabel, note].compactMap { $0 }.joined(separator: "\n")
    }
}

/// The gauge and its count side by side.
private struct TaskProgressFigure: View {
    let progress: TaskProgressView
    let gaugeWidth: CGFloat

    var body: some View {
        HStack(spacing: 6) {
            TaskProgressBar(fraction: progress.fraction)
                .frame(width: gaugeWidth)
            Text(progress.progressLabel)
                .font(.system(size: 11, weight: .medium).monospacedDigit())
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
                .fixedSize()
        }
    }
}

/// The same in a ring, where the bar has no room.
private struct TaskProgressRingFigure: View {
    let progress: TaskProgressView

    var body: some View {
        HStack(spacing: 5) {
            ZStack {
                Circle()
                    .stroke(Palette.grid, lineWidth: 2.5)
                Circle()
                    .trim(from: 0, to: min(max(progress.fraction, 0), 1))
                    .stroke(Palette.run, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
            .frame(width: 12, height: 12)
            .accessibilityHidden(true)
            Text(progress.progressLabel)
                .font(.system(size: 11, weight: .medium).monospacedDigit())
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
                .fixedSize()
        }
    }
}

/// The compact gauge in a conversation's header and a workspace's row: a click shows the
/// checklist in a bubble. Several sections show the first one's gauge and « +1 »; the bubble
/// lists them all. In a row (`isInRow`) the gauge keeps the left edge it is given (the state's
/// word), its hover spills around it, and the click stays on it: the row behind does not open.
struct TaskProgressButton: View {
    let tasks: [TaskProgressView]
    var isInRow = false

    @State private var isShowingSteps = false
    @State private var isHovered = false

    var body: some View {
        if let progress = tasks.first {
            Button { isShowingSteps.toggle() } label: {
                HStack(spacing: 4) {
                    // The bar when there is room, else a ring: the title keeps its place.
                    ViewThatFits(in: .horizontal) {
                        TaskProgressFigure(progress: progress, gaugeWidth: isInRow ? 32 : 40)
                        TaskProgressRingFigure(progress: progress)
                    }
                    if tasks.count > 1 {
                        Text("+\(tasks.count - 1)")
                            .font(.system(size: 11).monospacedDigit())
                            .foregroundStyle(Palette.ink3)
                            .lineLimit(1)
                            .fixedSize()
                    }
                }
                .padding(.horizontal, isInRow ? 0 : Theme.Space.s2)
                .frame(height: isInRow ? nil : Theme.Size.controlSm)
                .background(
                    Capsule()
                        .fill(isHovered || isShowingSteps ? Palette.controlFill : .clear)
                        .padding(.horizontal, isInRow ? -6 : 0)
                        .padding(.vertical, isInRow ? -3 : 0)
                )
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { isHovered = $0 }
            .help(words)
            .accessibilityLabel(tr(tasks.count, one: "Tâche en cours", other: "Tâches en cours"))
            .accessibilityValue(words)
            .accessibilityHint(tr("Affiche les étapes"))
            .popover(isPresented: $isShowingSteps, arrowEdge: .bottom) {
                TaskProgressBubble(tasks: tasks)
            }
        }
    }

    private var words: String {
        tasks.map(\.summaryLabel).joined(separator: "\n")
    }
}

/// The bubble's content, scrolled past most of the screen's height: several long checklists
/// ran off the screen, the last steps out of reach.
private struct TaskProgressBubble: View {
    let tasks: [TaskProgressView]

    var body: some View {
        ScrollView(.vertical) {
            TaskProgressDetail(tasks: tasks)
        }
        .scrollBounceBehavior(.basedOnSize)
        // Its own height when shorter: a bubble is as tall as its ideal size.
        .frame(maxHeight: Self.maxHeight)
        .fixedSize(horizontal: false, vertical: true)
    }

    private static var maxHeight: CGFloat {
        min(600, ((NSScreen.main?.visibleFrame.height ?? 800) * 0.6).rounded())
    }
}

/// The bubble of the gauge (chat, « Vue d’ensemble »): each task, its gauge and its checklist.
struct TaskProgressDetail: View {
    let tasks: [TaskProgressView]

    init(tasks: [TaskProgressView]) {
        self.tasks = tasks
    }

    init(progress: TaskProgressView) {
        self.tasks = [progress]
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(tasks.enumerated()), id: \.offset) { index, task in
                if index > 0 {
                    Rectangle()
                        .fill(Palette.line)
                        .frame(height: 1)
                }
                TaskProgressContent(progress: task, titleSize: 13)
                    .padding(Theme.Space.s4)
            }
        }
        .frame(width: 340, alignment: .leading)
    }
}

/// « En cours » at the head of « État du projet », on a workspace's page: one per task, with
/// the name of the session that writes it, a click on which opens its conversation.
struct TaskProgressBlock: View {
    let progress: TaskProgressView
    var onOpenSession: ((String) -> Void)? = nil

    var body: some View {
        TaskProgressContent(progress: progress, titleSize: 15, onOpenSession: onOpenSession)
            .padding(.vertical, Theme.Space.s4)
            .padding(.horizontal, 20)
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .contain)
            .accessibilityLabel(tr("Tâche en cours"))
    }
}

/// « En cours » (and the session that writes the task), the task and « 3/7 », the gauge, then
/// each step: ticked ones quiet in `ink-3`, the one under way marked by the shape of « En cours ».
private struct TaskProgressContent: View {
    let progress: TaskProgressView
    let titleSize: CGFloat
    /// Set: the session's name opens its conversation in the chat.
    var onOpenSession: ((String) -> Void)? = nil

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(statusInProgressWord)
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(Palette.ink2)
                    if let sessionId = progress.sessionId, let name = progress.sessionName {
                        Text("·")
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink3)
                            .accessibilityHidden(true)
                        TaskSessionLink(sessionId: sessionId, name: name, onOpen: onOpenSession)
                    }
                }
                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                    if !progress.title.isEmpty {
                        Text(TaskMarkdown.inline(progress.title))
                            .font(.system(size: titleSize, weight: .medium))
                            .foregroundStyle(Palette.ink)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                    }
                    Spacer(minLength: 0)
                    if progress.totalCount > 0 {
                        Text(progress.progressLabel)
                            .font(.system(size: 12, weight: .medium).monospacedDigit())
                            .foregroundStyle(Palette.ink2)
                            .accessibilityLabel(progress.summaryLabel)
                    }
                }
            }
            if progress.totalCount > 0 {
                TaskProgressBar(fraction: progress.fraction)
                VStack(alignment: .leading, spacing: 5) {
                    let current = progress.currentStepIndex
                    ForEach(Array(progress.steps.enumerated()), id: \.offset) { index, step in
                        TaskStepRow(step: step, isCurrent: index == current)
                    }
                }
            } else {
                Text(tr("Aucune étape listée."))
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink3)
            }
        }
    }
}

/// The session that writes a task: its name (the one the lists show), in quiet ink; a click
/// opens its conversation in the chat.
private struct TaskSessionLink: View {
    let sessionId: String
    let name: String
    let onOpen: ((String) -> Void)?

    @State private var isHovered = false

    var body: some View {
        if let onOpen {
            Button { onOpen(sessionId) } label: { label }
                .buttonStyle(.plain)
                .onHover { isHovered = $0 }
                .help(tr("Ouvrir la conversation dans le chat"))
                .accessibilityLabel(tr("Session \(name)"))
                .accessibilityHint(tr("Ouvre la conversation dans le chat"))
        } else {
            label
                .accessibilityLabel(tr("Session \(name)"))
        }
    }

    private var label: some View {
        HStack(alignment: .firstTextBaseline, spacing: 4) {
            Image(systemName: "bubble.left")
                .font(.system(size: 10))
                .accessibilityHidden(true)
            Text(name)
                .font(.system(size: 12))
                .underline(isHovered)
                .lineLimit(1)
                .truncationMode(.tail)
        }
        .foregroundStyle(isHovered ? Palette.ink : Palette.ink2)
        .contentShape(Rectangle())
    }
}

/// A step: a ring, the dotted ring of « En cours » for the one under way, a tick once done.
private struct TaskStepRow: View {
    let step: TaskStepView
    let isCurrent: Bool

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Image(systemName: symbol)
                .font(.system(size: 12))
                .foregroundStyle(isCurrent ? Palette.run : Palette.ink3)
                .frame(width: 14)
                .accessibilityHidden(true)
            Text(TaskMarkdown.inline(step.text))
                .font(.system(size: 13))
                .foregroundStyle(step.done ? Palette.ink3 : Palette.ink)
                .lineSpacing(2)
                .fixedSize(horizontal: false, vertical: true)
                .textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
        .accessibilityValue(step.done ? tr("Fait") : (isCurrent ? statusInProgressWord : tr("À faire")))
    }

    private var symbol: String {
        if step.done { return "checkmark.circle.fill" }
        return isCurrent ? "circle.dotted" : "circle"
    }
}

/// « En cours », the list of a STATUS.md (« In progress », like the sessions at work).
private var statusInProgressWord: String {
    tr("En cours")
}

/// A step's inline Markdown, as Claude writes it: `code` in SF Mono on `sunken`, **bold**.
private enum TaskMarkdown {
    static func inline(_ source: String) -> AttributedString {
        var options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        options.failurePolicy = .returnPartiallyParsedIfPossible
        var result = (try? AttributedString(markdown: source, options: options)) ?? AttributedString(source)
        for run in result.runs where run.inlinePresentationIntent?.contains(.code) == true {
            result[run.range].font = Font.code
            result[run.range].backgroundColor = Palette.sunken
        }
        return result
    }
}
