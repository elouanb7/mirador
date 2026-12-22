import MiradorCore
import SwiftUI

/// « Message à Claude » under a session that runs in Cursor (Réglages › « Message de suivi
/// depuis Mirador »): the text is pasted into the conversation in Cursor, then sent. Sent only
/// on « Envoyer » or ↩ in the field. Nothing at all when the setting is off or the session runs
/// in a terminal.
struct FollowUpField: View {
    let session: SessionView

    @State private var text = ""
    @State private var outcome: FollowUpSender.Outcome?
    @FocusState private var isFocused: Bool

    private var sender: FollowUpSender { .shared }

    var body: some View {
        if sender.isEnabled, session.inEditor {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: Theme.Space.s2) {
                    field
                    Button(action: send) {
                        if isSending {
                            HStack(spacing: 6) {
                                BusyIndicator()
                                Text(tr("Envoi…"))
                            }
                        } else {
                            Text(tr("Envoyer"))
                        }
                    }
                    .buttonStyle(.window(.secondary, size: .sm))
                    .disabled(trimmed.isEmpty || sender.sendingSession != nil)
                    .fixedSize()
                    .help(tr("Colle le message dans la conversation, dans \(session.opensIn), puis l’envoie."))
                }
                if let outcome {
                    OutcomeLine(outcome: outcome)
                }
            }
            .frame(maxWidth: 460, alignment: .leading)
        }
    }

    private var field: some View {
        Group {
            if sender.previewEnabled {
                // ImageRenderer cannot draw an AppKit text field: the previews show its text.
                Text(text.isEmpty ? tr("Message à Claude") : text)
                    .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                    .lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                TextField(tr("Message à Claude"), text: $text, prompt: Text(tr("Message à Claude")))
                    .textFieldStyle(.plain)
                    .focused($isFocused)
                    .onSubmit(send)
                    .disabled(isSending)
            }
        }
            .font(.calloutText)
            .padding(.horizontal, 10)
            .settlesSmallText()
            .frame(height: Theme.Size.controlSm + 2)
            .background(Capsule().fill(Palette.card))
            .overlay(Capsule().strokeBorder(isFocused ? Palette.focusRing : Palette.fieldBorder, lineWidth: isFocused ? 1 : 0.5))
            .onChange(of: text) { if outcome != nil { outcome = nil } }
            // Back from System Settings with the permission: the warning goes.
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
                if outcome == .accessibilityMissing, WindowRaiser.isTrusted { outcome = nil }
            }
    }

    private var trimmed: String {
        text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var isSending: Bool {
        sender.sendingSession == session.sessionId
    }

    private func send() {
        let message = trimmed
        guard !message.isEmpty, sender.sendingSession == nil else { return }
        outcome = nil
        Task {
            let result = await sender.send(message, toSession: session.sessionId)
            if result == .sent { text = "" }
            outcome = result
        }
    }
}

/// The result under the field: a check when sent, a triangle (`danger`) otherwise; without the
/// Accessibility permission, a button to its list in System Settings.
/// Also under the ⌘K chat's composer (Chat/).
struct OutcomeLine: View {
    let outcome: FollowUpSender.Outcome

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            Label {
                Text(outcome.message)
                    .fixedSize(horizontal: false, vertical: true)
            } icon: {
                Image(systemName: outcome == .sent ? "checkmark.circle" : "exclamationmark.triangle")
                    .symbolRenderingMode(.hierarchical)
            }
            .font(.calloutText)
            .foregroundStyle(outcome == .sent ? Palette.ink2 : Palette.danger)
            .labelStyle(OutcomeLabelStyle())
            .accessibilityElement(children: .combine)
            if outcome == .accessibilityMissing {
                Button(tr("Ouvrir Réglages Système"), action: WindowRaiser.openSystemSettings)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .fixedSize()
            }
        }
    }
}

private struct OutcomeLabelStyle: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 5) {
            configuration.icon
            configuration.title
        }
    }
}

extension FollowUpField {
    /// Previews only: the field with a text and a result already there.
    init(session: SessionView, previewText: String, previewOutcome: FollowUpSender.Outcome?) {
        self.session = session
        _text = State(initialValue: previewText)
        _outcome = State(initialValue: previewOutcome)
    }
}
