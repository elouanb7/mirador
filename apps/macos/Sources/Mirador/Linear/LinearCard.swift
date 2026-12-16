import AppKit
import MiradorCore
import SwiftUI

// An issue on the board: one size for every card of a state, whatever its title, in Linear's
// colors. Its click opens its detail.

/// A column an issue can go to, for « Passer en ».
struct LinearMove: Hashable {
    let key: String
    let title: String
    let kind: LinearStateKind
    let color: String
}

extension LinearIssueView {
    /// Done or canceled: nothing to launch.
    var isClosed: Bool { stateKind == .completed || stateKind == .canceled }
}

extension LinearBoardView {
    /// The states `issue` can go to, in the board's order, its own left out; those of the
    /// columns not shown too.
    func moves(for issue: LinearIssueView) -> [LinearMove] {
        columnOptions
            .filter { $0.key != issue.column && issue.columns.contains($0.key) }
            .map { LinearMove(key: $0.key, title: $0.title, kind: $0.kind, color: $0.color) }
    }

    func issue(id: String) -> LinearIssueView? {
        for column in columns {
            if let issue = column.issues.first(where: { $0.id == id }) { return issue }
        }
        return nil
    }
}

// MARK: - Marks

/// Linear's mark for a kind of state, in the state's color: dashed for the backlog, empty to do,
/// half full under way, a check once done, a cross when canceled.
struct LinearStateIcon: View {
    let kind: LinearStateKind
    /// Linear's, `#rrggbb`.
    let color: String
    var size: CGFloat = 12

    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        let tint = Color(tint: color)
        Image(systemName: symbol)
            .font(.system(size: size, weight: .semibold))
            // Linear's pale grays and yellows barely show on white.
            .foregroundStyle(colorScheme == .light && tint.isPale ? tint.mix(with: .black, by: 0.28) : tint)
            .frame(width: size + 2, height: size + 2)
            .accessibilityHidden(true)
    }

    private var symbol: String {
        switch kind {
        case .triage: "arrow.left.arrow.right.circle"
        case .backlog: "circle.dashed"
        case .unstarted: "circle"
        case .started: "circle.lefthalf.filled"
        case .completed: "checkmark.circle.fill"
        case .canceled: "xmark.circle.fill"
        case .other: "circle"
        }
    }
}

/// An issue's priority, as Linear draws it: bars, « ! » when urgent, dots without one.
struct LinearPriorityIcon: View {
    let priority: LinearPriority
    /// « Haute », for the pointer and VoiceOver.
    let label: String?

    var body: some View {
        Group {
            switch priority {
            case .urgent:
                RoundedRectangle(cornerRadius: 3.5, style: .continuous)
                    .fill(color)
                    .overlay {
                        Image(systemName: "exclamationmark")
                            .font(.system(size: 9, weight: .heavy))
                            .foregroundStyle(.white)
                    }
            case .none:
                HStack(spacing: 2) {
                    ForEach(0..<3, id: \.self) { _ in
                        Capsule().fill(Palette.ink3.opacity(0.6)).frame(width: 3, height: 1.5)
                    }
                }
            case .high, .medium, .low:
                HStack(alignment: .bottom, spacing: 1.5) {
                    ForEach(0..<3, id: \.self) { index in
                        RoundedRectangle(cornerRadius: 1, style: .continuous)
                            .fill(index < level ? color : Palette.ink3.opacity(0.3))
                            .frame(width: 3, height: CGFloat(5 + index * 3))
                    }
                }
            }
        }
        .frame(width: 14, height: 14)
        .help(help)
        .accessibilityElement()
        .accessibilityLabel(help)
    }

    private var help: String { label.map { tr("Priorité \($0)") } ?? tr("Sans priorité") }

    private var level: Int {
        switch priority {
        case .high: 3
        case .medium: 2
        case .low: 1
        case .urgent, .none: 0
        }
    }

    /// Never the signal's orange: nothing here waits for the user.
    private var color: Color {
        switch priority {
        case .urgent: Color(tint: "#e5484d")
        case .high: Color(tint: "#d6a100")
        case .medium: Color(tint: "#3e8ed0")
        case .low, .none: Palette.ink3
        }
    }
}

/// Who an issue is assigned to: their initials, an empty ring for nobody.
struct LinearAssigneeBadge: View {
    let person: LinearPerson?
    var size: CGFloat = 20

    var body: some View {
        Group {
            if let person {
                InitialsBadge(initials: person.initials, size: size)
            } else {
                Circle()
                    .strokeBorder(Palette.ink3.opacity(0.6), style: StrokeStyle(lineWidth: 1, dash: [2.5, 2]))
                    .overlay {
                        Image(systemName: "person.fill")
                            .font(.system(size: size * 0.42))
                            .foregroundStyle(Palette.ink3.opacity(0.7))
                    }
                    .frame(width: size, height: size)
            }
        }
        .help(person.map { tr("Assignée à \($0.name)") } ?? tr("Sans assignation"))
        .accessibilityElement()
        .accessibilityLabel(person.map { tr("Assignée à \($0.name)") } ?? tr("Sans assignation"))
    }
}

/// When an issue is due; late, in red.
struct LinearDueChip: View {
    let label: String
    let isOverdue: Bool

    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: isOverdue ? "calendar.badge.exclamationmark" : "calendar")
                .font(.system(size: 10, weight: .medium))
            Text(label)
                .font(.system(size: 11, weight: isOverdue ? .medium : .regular))
                .lineLimit(1)
        }
        .foregroundStyle(isOverdue ? Palette.danger : Palette.ink2)
        .accessibilityElement(children: .combine)
    }
}

/// An issue's labels on one line, in their Linear colors: as many as fit, then « +2 ».
struct LinearLabelLine: View {
    let labels: [LinearLabel]
    var most = 3
    /// In a row: `most` of them, whatever the room (the title gives way).
    var isFixed = false

    var body: some View {
        let most = min(most, labels.count)
        Group {
            if isFixed {
                line(most, cuts: false)
            } else {
                ViewThatFits(in: .horizontal) {
                    if most > 2 { line(most, cuts: false) }
                    if most > 1 { line(2, cuts: false) }
                    line(1, cuts: false)
                    line(1, cuts: true)
                }
            }
        }
        .help(labels.map(\.name).joined(separator: ", "))
    }

    private func line(_ count: Int, cuts: Bool) -> some View {
        HStack(spacing: 4) {
            ForEach(labels.prefix(count), id: \.name) { label in
                TintChip(title: label.name, color: Color(tint: label.color))
                    .fixedSize(horizontal: !cuts, vertical: false)
            }
            if labels.count > count {
                Text("+\(labels.count - count)")
                    .font(.system(size: 11, weight: .medium))
                    .monospacedDigit()
                    .foregroundStyle(Palette.ink3)
                    .fixedSize()
            }
        }
    }
}

// MARK: - Card

/// An issue on the board. Its identifier between its priority and who has it; its title on two
/// lines at most (whole on hover); its labels, or its project; then its workspace and
/// « Lancer ». Closed, it has no last line.
struct LinearIssueCard: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    var picked: Int64?
    var isLaunching = false
    /// Its detail is open.
    var isOpened = false
    /// « Passer en »: the states it can go to.
    var moves: [LinearMove] = []
    var actions = LinearActions()

    @State private var isHovered = false

    /// Every card of a state has the same height.
    static func height(isClosed: Bool) -> CGFloat { isClosed ? 106 : 144 }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 7) {
                LinearPriorityIcon(priority: issue.priority, label: issue.priorityLabel)
                Text(issue.identifier)
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .fixedSize()
                if let due = issue.dueLabel {
                    LinearDueChip(label: due, isOverdue: issue.overdue)
                        .padding(.leading, 3)
                }
                Spacer(minLength: 0)
                LinearAssigneeBadge(person: issue.assignee)
            }
            .frame(height: 20)

            Text(issue.title)
                .font(.system(size: 13, weight: .medium))
                .lineSpacing(1)
                .foregroundStyle(issue.isClosed ? Palette.ink2 : Palette.ink)
                .lineLimit(2)
                .truncationMode(.tail)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, minHeight: 35, maxHeight: 35, alignment: .topLeading)
                .padding(.top, 7)

            LinearCardMarks(issue: issue)
                .frame(height: 18)
                .padding(.top, 7)

            if !issue.isClosed {
                Spacer(minLength: 0)
                HStack(spacing: 6) {
                    LinearWorkspaceChip(
                        issue: issue, workspaces: workspaces, picked: picked, isSmall: true,
                        onPick: { actions.pick(issue.id, $0) }
                    )
                    Spacer(minLength: 0)
                    LinearCardAction(
                        issue: issue, picked: picked, isLaunching: isLaunching, isHovered: isHovered, actions: actions)
                }
                .frame(height: 24)
            }
        }
        .padding(.horizontal, Theme.Space.s3)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, alignment: .topLeading)
        .frame(height: Self.height(isClosed: issue.isClosed), alignment: .top)
        .controlPanel(isFlat: true)
        .overlay {
            let shape = RoundedRectangle(cornerRadius: Surfaces.panelRadius, style: .continuous)
            if isOpened {
                shape.strokeBorder(Palette.run, lineWidth: 1.5)
            } else if isHovered {
                shape.strokeBorder(Palette.ink3.opacity(0.45), lineWidth: 1)
            }
        }
        .contentShape(Rectangle())
        .onHover { isHovered = $0 }
        .onTapGesture { actions.open(issue.id) }
        .contextMenu {
            LinearIssueMenu(issue: issue, picked: picked, isLaunching: isLaunching, moves: moves, actions: actions)
        }
        .help(issue.title)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(issue.identifier), \(issue.title)")
        .accessibilityAction(named: tr("Voir le détail")) { actions.open(issue.id) }
    }
}

/// The labels of an issue, then its project (its team without one) in what is left.
private struct LinearCardMarks: View {
    let issue: LinearIssueView

    var body: some View {
        HStack(spacing: 6) {
            if !issue.labels.isEmpty {
                LinearLabelLine(labels: issue.labels)
                    .layoutPriority(1)
            }
            HStack(spacing: 4) {
                TintDot(color: Color(tint: place.color ?? ""), size: 6)
                Text(place.name)
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            .frame(minWidth: issue.labels.isEmpty ? nil : 0, alignment: .leading)
            Spacer(minLength: 0)
        }
        .clipped()
    }

    private var place: (name: String, color: String?) {
        if let project = issue.projectName { return (project, issue.projectColor) }
        return (issue.teamName, issue.teamColor)
    }
}

/// At the bottom right of a card: « Lancer » (in ink under the pointer), or the way to its
/// session or its pull request.
struct LinearCardAction: View {
    let issue: LinearIssueView
    let picked: Int64?
    let isLaunching: Bool
    let isHovered: Bool
    let actions: LinearActions

    /// The user's choice wins over the core's route.
    private var target: Int64? { picked ?? issue.workspaceId }

    var body: some View {
        if let sessionId = issue.sessionId {
            Button { actions.openSession(sessionId) } label: {
                HStack(spacing: 5) {
                    StateGlyph(state: issue.sessionState ?? .idle, size: 10)
                    Text(issue.statusLabel ?? tr("Ouvrir la session"))
                }
            }
            .buttonStyle(.window(.secondary, size: .sm))
            .fixedSize()
            .help(tr("Ouvrir la session"))
        } else if let url = issue.pullRequestUrl {
            Button { actions.openInBrowser(url) } label: {
                HStack(spacing: 5) {
                    StateGlyph(state: .review, size: 10)
                    Text(issue.statusLabel ?? tr("Voir la PR"))
                }
            }
            .buttonStyle(.window(.secondary, size: .sm))
            .fixedSize()
            .help(tr("Voir la PR"))
        } else if issue.canLaunch {
            Button {
                if let target { actions.launch(issue, target) }
            } label: {
                if isLaunching {
                    Label { Text(tr("Lancement…")) } icon: { BusyIndicator(size: 11) }
                } else {
                    Label(tr("Lancer"), systemImage: "play.fill")
                }
            }
            .buttonStyle(.window(isHovered && target != nil ? .ink : .secondary, size: .sm))
            .disabled(target == nil || isLaunching)
            .fixedSize()
            .help(target == nil
                  ? tr("Un workspace est à choisir d’abord.")
                  : tr("Lancer avec Claude : ouvre le workspace dans son éditeur, la demande pré-remplie, et passe l’issue en In Progress."))
        }
    }
}

// MARK: - Workspace, status, launch

/// The workspace an issue goes to, as a chip: its callsign, and the list to send it elsewhere
/// (« Choisir un workspace » when none took it). Why this one shows on hover.
struct LinearWorkspaceChip: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    let picked: Int64?
    /// On a card.
    var isSmall = false
    let onPick: (Int64) -> Void

    /// The user's choice wins over the core's route.
    private var chosen: WorkspaceView? {
        guard let id = picked ?? issue.workspaceId else { return nil }
        return workspaces.first { $0.id == id }
    }

    @State private var isOpen = false
    @State private var isHovered = false

    var body: some View {
        if issue.canLaunch {
            Button { isOpen.toggle() } label: { chip }
                .buttonStyle(.plain)
                .onHover { isHovered = $0 }
                .keepsFocusOut(whenClosed: isOpen)
                .popover(isPresented: $isOpen, arrowEdge: .bottom) {
                    LinearWorkspaceList(issue: issue, workspaces: workspaces, chosen: chosen?.id) { id in
                        isOpen = false
                        onPick(id)
                    }
                }
                .help(chosen == nil ? tr("Un workspace est à choisir d’abord.") : issue.routeLabel)
                .accessibilityLabel(tr("Workspace de \(issue.identifier)"))
        } else if chosen != nil || issue.workspaceName != nil {
            chip
                .help(issue.routeLabel)
        }
    }

    private var chip: some View {
        let shape = RoundedRectangle(cornerRadius: 6, style: .continuous)
        return HStack(spacing: 5) {
            if let chosen {
                CallsignText(chosen.callsign, size: isSmall ? 11 : 12)
                    .foregroundStyle(Palette.ink2)
            } else if let name = issue.workspaceName {
                Text(name)
                    .foregroundStyle(Palette.ink2)
            } else {
                Image(systemName: "folder")
                    .font(.system(size: isSmall ? 10 : 11))
                    .foregroundStyle(Palette.ink2)
                Text(tr("Choisir un workspace"))
                    .foregroundStyle(Palette.ink)
            }
            if issue.canLaunch {
                Image(systemName: "chevron.down")
                    .font(.system(size: 8, weight: .semibold))
                    .foregroundStyle(Palette.ink3)
            }
        }
        .font(.system(size: isSmall ? 11 : 12))
        .lineLimit(1)
        .padding(.horizontal, isSmall ? 7 : Theme.Space.s2)
        .frame(height: isSmall ? 22 : 26)
        .background {
            shape.fill(isOpen || isHovered ? Palette.controlFillHover : Palette.controlFill)
        }
        .contentShape(shape)
    }
}

/// Where an issue stands, after its workspace: its session's state and its words (« En cours »,
/// « Session attendue », « PR #12 »). Nothing before Claude.
struct LinearIssueStatus: View {
    let issue: LinearIssueView

    var body: some View {
        if let label = issue.statusLabel {
            HStack(spacing: 6) {
                StateGlyph(state: state, size: 11)
                Text(label)
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(1)
            }
            .font(.system(size: 12))
            .frame(height: 26)
            .fixedSize()
            .accessibilityElement(children: .combine)
        }
    }

    /// The session's state; a pull request without a session is a review (check); « Session
    /// attendue » at rest.
    private var state: SessionState {
        if let state = issue.sessionState { return state }
        return issue.pullRequestUrl != nil ? .review : .idle
    }
}

/// What an issue offers, in its detail and over the embedded Linear: its workspace, then
/// « Lancer avec Claude » in ink (blocked until a workspace is chosen), or the way to its session
/// or its pull request.
struct LinearIssueAction: View {
    let issue: LinearIssueView
    let workspaces: [WorkspaceView]
    var picked: Int64?
    var isLaunching = false
    var actions = LinearActions()

    /// The user's choice wins over the core's route.
    private var target: Int64? { picked ?? issue.workspaceId }

    var body: some View {
        if issue.canLaunch {
            HStack(spacing: Theme.Space.s2) {
                LinearWorkspaceChip(
                    issue: issue,
                    workspaces: workspaces,
                    picked: picked,
                    onPick: { actions.pick(issue.id, $0) }
                )
                Button {
                    if let target { actions.launch(issue, target) }
                } label: {
                    if isLaunching {
                        Label { Text(tr("Lancement…")) } icon: { BusyIndicator(size: 11) }
                    } else {
                        Text(tr("Lancer avec Claude"))
                    }
                }
                .buttonStyle(.window(target == nil ? .secondary : .ink, size: .sm))
                .disabled(target == nil || isLaunching)
                .help(target == nil
                      ? tr("Un workspace est à choisir d’abord.")
                      : tr("Ouvre le workspace dans son éditeur, la demande pré-remplie, et passe l’issue en In Progress."))
                .fixedSize()
            }
        } else if let sessionId = issue.sessionId {
            Button(tr("Ouvrir la session")) { actions.openSession(sessionId) }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
        } else if let url = issue.pullRequestUrl {
            Button(tr("Voir la PR")) { actions.openInBrowser(url) }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
        }
    }
}

/// Right click on an issue: its detail, « Lancer avec Claude », « Passer en » another state, then
/// Linear, the session, the pull request.
struct LinearIssueMenu: View {
    let issue: LinearIssueView
    var picked: Int64?
    var isLaunching = false
    let moves: [LinearMove]
    let actions: LinearActions

    private var target: Int64? { picked ?? issue.workspaceId }

    var body: some View {
        Button(tr("Voir le détail"), systemImage: "sidebar.right") { actions.open(issue.id) }
        if issue.canLaunch {
            Button(tr("Lancer avec Claude"), systemImage: "play") {
                if let target { actions.launch(issue, target) }
            }
            .disabled(target == nil || isLaunching)
        }
        if !moves.isEmpty {
            Menu(tr("Passer en"), systemImage: "arrow.right.circle") {
                ForEach(moves, id: \.self) { move in
                    Button(move.title) { actions.move(issue, move.key) }
                }
            }
        }
        Divider()
        Button(tr("Ouvrir dans Linear"), systemImage: "arrow.up.forward.app") { actions.showInLinear(issue.url) }
        Button(tr("Ouvrir dans le navigateur"), systemImage: "safari") { actions.openInBrowser(issue.url) }
        if let sessionId = issue.sessionId {
            Button(tr("Ouvrir la session"), systemImage: "bubble.left") { actions.openSession(sessionId) }
        }
        if let url = issue.pullRequestUrl {
            Button(tr("Voir la PR"), systemImage: "arrow.triangle.pull") { actions.openInBrowser(url) }
        }
        Divider()
        Button(tr("Copier l’identifiant"), systemImage: "doc.on.doc") { ChatPasteboard.copy(issue.identifier) }
        Button(tr("Copier le lien"), systemImage: "link") { ChatPasteboard.copy(issue.url) }
    }
}
