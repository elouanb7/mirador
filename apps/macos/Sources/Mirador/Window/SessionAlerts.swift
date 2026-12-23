import MiradorCore
import Observation
import SwiftUI

// The alerts (core `alerts`): an agent that seems stuck, a conversation or the plan close to its
// limit. One sentence each, with « Ignorer ». They inform only: nothing is interrupted or sent,
// no sound, nothing in the notch, and no signal color, which is for what waits for the user.

/// Owned by `AppModel`: what the core says now, without what was dismissed.
@MainActor
@Observable
final class SessionAlertState {
    var alerts: [AlertView] = []
}

/// What the rows and the conversation call. `AppModel` provides it; the previews show samples.
@MainActor
protocol SessionAlertModel: AnyObject {
    var sessionAlerts: SessionAlertState { get }
    /// « Ignorer »: this alert no longer shows, even if it goes on.
    func dismissAlert(_ alert: AlertView)
}

extension AppModel: SessionAlertModel {
    func dismissAlert(_ alert: AlertView) {
        send { try $0.dismissAlert(alert: alert) }
    }

    /// Called with every new state (the core reads no transcript for it: quick).
    func reloadAlerts() {
        guard let core, let alerts = try? core.alerts() else { return }
        if sessionAlerts.alerts != alerts { sessionAlerts.alerts = alerts }
    }
}

/// The alerts and « Ignorer », handed down by the windows to the rows and the conversation.
struct SessionAlertActions {
    var alerts: [AlertView] = []
    var dismiss: (AlertView) -> Void = { _ in }
    var session: (String) -> SessionView? = { _ in nil }

    func alerts(of sessionId: String) -> [AlertView] { alerts.filter { $0.sessionId == sessionId } }
    /// The plan's: no session causes it alone, it shows once.
    var plan: [AlertView] { alerts.filter { $0.sessionId == nil } }
}

extension SessionAlertActions {
    @MainActor
    init(model windowModel: some WindowModel) {
        guard let model = windowModel as? any SessionAlertModel else { return }
        alerts = model.sessionAlerts.alerts
        let sessions = windowModel.snapshot.sessions
        session = { id in sessions.first { $0.sessionId == id } }
        dismiss = { alert in withAnimation(.easeOut(duration: 0.2)) { model.dismissAlert(alert) } }
    }
}

extension EnvironmentValues {
    /// Set by the main window and the detached chat's; empty elsewhere.
    @Entry var sessionAlerts = SessionAlertActions()
}

/// An alert: its sentence, then « Ignorer ».
struct AlertLine: View {
    let alert: AlertView
    let onDismiss: () -> Void
    /// One line in a row of a table, the whole sentence in its tooltip.
    var isCompact = false
    /// The width of the table's last column, whose words « Ignorer » lines up with.
    var actionColumn: CGFloat?

    @Environment(\.sessionAlerts) private var alerts
    @Environment(\.writeLinearIssue) private var writeIssue

    var body: some View {
        HStack(alignment: .center, spacing: Theme.Space.s2) {
            Image(systemName: "exclamationmark.circle")
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .accessibilityHidden(true)
            Text(alert.sentence)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink2)
                .lineLimit(isCompact ? 1 : 3)
                .fixedSize(horizontal: false, vertical: true)
                // Apart from the next one when it takes several lines.
                .padding(.vertical, isCompact ? 0 : Theme.Space.s1)
                .help(isCompact ? alert.sentence : "")
                .accessibilityLabel(tr("Alerte : \(alert.sentence)"))
            Spacer(minLength: Theme.Space.s2)
            Button(tr("Ignorer"), action: onDismiss)
                .buttonStyle(.window(.quiet, size: .sm))
                .fixedSize()
                .help(tr("Ne plus afficher cette alerte"))
                .noteAction(isInRow: isCompact, column: actionColumn)
        }
        .contentShape(Rectangle())
        .contextMenu {
            // The plan's concerns no project.
            if let writeIssue, let session = alert.sessionId.flatMap(alerts.session) {
                Button {
                    let draft = linearDraftFromAlert(sentence: alert.sentence, session: session.label)
                    writeIssue(LinearNewIssueSeed(draft, workspaceId: session.workspaceId))
                } label: {
                    Label { Text(tr("Créer une issue Linear…")) } icon: { Image(nsImage: LinearLogo.menuImage) }
                }
            }
            Button(tr("Ignorer"), systemImage: "eye.slash", action: onDismiss)
        }
    }
}

/// The plan's alert, above the sections of « Vue d’ensemble ».
struct PlanAlertNote: View {
    @Environment(\.sessionAlerts) private var alerts

    var body: some View {
        if !alerts.plan.isEmpty {
            VStack(spacing: Theme.Space.s1) {
                ForEach(alerts.plan, id: \.kind) { alert in
                    AlertLine(alert: alert) { alerts.dismiss(alert) }
                }
            }
            .padding(.vertical, Theme.Space.s2)
            .padding(.leading, Theme.Space.s4)
            .padding(.trailing, Theme.Space.s2)
            .controlPanel()
        }
    }
}

/// The alerts of the conversation shown, between its header and its thread.
struct ConversationAlerts: View {
    let sessionId: String?
    /// Around the thread.
    let gutter: CGFloat

    @Environment(\.sessionAlerts) private var alerts

    var body: some View {
        let shown = sessionId.map(alerts.alerts(of:)) ?? []
        if !shown.isEmpty {
            VStack(spacing: 0) {
                ForEach(shown, id: \.kind) { alert in
                    AlertLine(alert: alert) { alerts.dismiss(alert) }
                }
            }
            .frame(maxWidth: ChatThread.maxWidth)
            .frame(maxWidth: .infinity)
            .padding(.horizontal, gutter)
            .padding(.vertical, Theme.Space.s1)
            .background { SunkenFill() }
            .overlay(alignment: .bottom) { Rectangle().fill(Palette.line).frame(height: 1) }
        }
    }
}

/// What goes with a session's row, under it and inside the table: its alert (the latest only),
/// then the next task of its workspace when it just finished (TaskQueue.swift).
struct SessionRowNotes: View {
    let sessionId: String
    /// The width of the row's first column, continued beside the notes.
    let leading: CGFloat
    /// The first column keeps the color of a session that waits.
    var isWaiting = false
    /// The width of the row's last column when it holds words: the notes' buttons start where they
    /// do. Without it, they end where the row's content ends.
    var actionColumn: CGFloat?
    /// « Vue d’ensemble » only: a workspace's page shows its whole queue.
    var proposesNextTask = false

    @Environment(\.sessionAlerts) private var alerts
    @Environment(\.taskQueue) private var queue

    var body: some View {
        let alert = alerts.alerts(of: sessionId).max { $0.since < $1.since }
        let proposal = proposesNextTask ? queue.proposal(for: sessionId) : nil
        if alert != nil || proposal != nil {
            HStack(spacing: 0) {
                Group {
                    if isWaiting { Palette.signalSoft } else { SunkenFill() }
                }
                .frame(width: leading)
                VStack(spacing: 0) {
                    if let alert {
                        AlertLine(
                            alert: alert, onDismiss: { alerts.dismiss(alert) }, isCompact: true, actionColumn: actionColumn)
                    }
                    if let proposal {
                        NextTaskLine(proposal: proposal, queue: queue, actionColumn: actionColumn)
                    }
                }
                .padding(.leading, Theme.Space.s4)
                // Under the title rather than under the row: one entry, not two lines apart.
                .padding(.top, -Theme.Space.s2)
                .padding(.bottom, Theme.Space.s2)
            }
            .fixedSize(horizontal: false, vertical: true)
        }
    }
}

extension View {
    /// The button at the end of a row's note: its words start with those of the row's last column, or
    /// end where the row's cells do. A quiet button keeps 6 pt around its words, a cell 12.
    @ViewBuilder
    func noteAction(isInRow: Bool = true, column: CGFloat?) -> some View {
        if let column {
            padding(.leading, Theme.Space.s3 - 6).frame(width: column, alignment: .leading)
        } else {
            padding(.trailing, isInRow ? Theme.Space.s3 - 6 : 0)
        }
    }
}
