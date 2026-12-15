import MiradorCore
import SwiftUI

// « Sessions sans éditeur (essai) »: Claude Code runs in a terminal Mirador owns, the chat is
// its window. What runs it is the core's (`hosted`); these views show where it stands and
// offer the user's buttons. Nothing is written into the terminal without a click or ↩.

/// A session Mirador started, as the composer shows it.
struct ChatHostedState: Equatable {
    var running: Bool
    /// « Lancée dans Mirador, arrêtée quand Mirador quitte », or how it ended.
    var statusLabel: String
    /// What Claude Code waits for in its terminal, if anything.
    var dialog: TerminalDialogView? = nil
    /// The terminal's last lines, when the session ended on its own.
    var screenTail: [String] = []
    /// The editor « Reprendre dans … » opens (« Cursor »).
    var editorName: String
    /// The user's message is on its way into the terminal.
    var isSending = false
    /// « Interrompre », « Arrêter », « Reprendre… » or a dialog's button is under way.
    var isBusy = false

    init(view: HostedSessionView, isSending: Bool = false, isBusy: Bool = false) {
        running = view.running
        statusLabel = view.statusLabel
        dialog = view.running ? view.dialog : nil
        screenTail = view.screenTail
        editorName = view.editorName
        self.isSending = isSending
        self.isBusy = isBusy
    }

    /// A session Mirador ran before it last quit: stopped, its conversation kept.
    init(stoppedIn editorName: String, isBusy: Bool = false) {
        running = false
        statusLabel = tr("Lancée dans Mirador, arrêtée quand Mirador a quitté.")
        self.editorName = editorName
        self.isBusy = isBusy
    }
}

/// What the hosted session's buttons do (each after a click).
struct ChatHostedActions {
    var interrupt: (String) -> Void = { _ in }
    var stop: (String) -> Void = { _ in }
    var resume: (String) -> Void = { _ in }
    /// « Continuer dans Mirador »: a conversation of the editor goes on here.
    var continueHere: (String) -> Void = { _ in }
    /// A dialog's button: the session, the dialog it answers (its number), the button's index.
    var answer: (String, UInt64, Int) -> Void = { _, _, _ in }
}

// MARK: - Where a new conversation starts

/// « Lancer dans » Cursor or Mirador, under the project row while the trial is on. Says, next
/// to the choice, that a session in Mirador stops when Mirador quits.
struct ChatLaunchPlaceRow: View {
    let place: ChatLaunchPlace
    /// The workspace's editor (« Cursor »).
    let editorName: String
    let onChoose: (ChatLaunchPlace) -> Void

    @Environment(\.chatIsNarrow) private var isNarrow

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            row
            if isNarrow {
                note.padding(.leading, Self.labelWidth + Theme.Space.s2)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Lieu de la session"))
    }

    private var row: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Text(tr("Lancer dans"))
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(Palette.ink2)
                .frame(minWidth: ChatLaunchPlaceRow.labelWidth, alignment: .leading)
                .frame(height: 24)

            HStack(spacing: 6) {
                Button(editorName) { onChoose(.editor) }
                    .buttonStyle(ChipButtonStyle(isOn: place == .editor))
                    .help(tr("\(editorName) s’ouvre dans le projet, la demande pré-remplie ; l’envoi se fait depuis \(editorName)"))
                    .accessibilityHint(place == .editor ? tr("Lieu de la demande") : tr("Lancer dans \(editorName)"))
                Button("Mirador") { onChoose(.mirador) }
                    .buttonStyle(ChipButtonStyle(isOn: place == .mirador))
                    .help(tr("Claude Code tourne dans Mirador, sans fenêtre d’éditeur : la conversation se suit et se poursuit ici. La session s’arrête quand Mirador quitte ; « Reprendre dans \(editorName) » la continue dans l’éditeur."))
                    .accessibilityHint(place == .mirador ? tr("Lieu de la demande") : tr("Lancer dans Mirador, sans éditeur"))
            }
            .frame(maxWidth: .infinity, alignment: .leading)

            if !isNarrow { note }
        }
    }

    private var note: some View {
        Text(place == .mirador ? tr("s’arrête quand Mirador quitte") : tr("envoi depuis \(editorName)"))
            .font(.calloutText)
            .foregroundStyle(place == .mirador ? Palette.ink2 : Palette.ink3)
            .lineLimit(1)
            .fixedSize()
    }

    /// « Lancer dans » and « Projet » share their column: the chips line up.
    static let labelWidth: CGFloat = 72
}

// MARK: - A dialog of Claude Code's

/// A screen Claude Code shows in its terminal before going on (trust the folder, the theme,
/// a login): its words, and its buttons, which send the key only on a click. Drawn as the
/// conversation's requests are, at the foot of the thread.
struct ChatTerminalDialogCard: View {
    let dialog: TerminalDialogView
    /// The conversation's callsign, for the tab.
    let callsign: String
    var isBusy = false
    let onAnswer: (Int) -> Void
    let onStop: () -> Void

    var body: some View {
        Strip(tab: StripTab(callsign: callsign, word: tr("Terminal"), tone: .signal)) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                Text(dialog.title)
                    .font(.system(size: 14, weight: .medium))
                    .foregroundStyle(Palette.ink)
                    .fixedSize(horizontal: false, vertical: true)
                Text(dialog.detail)
                    .font(.system(size: 13))
                    .lineSpacing(Theme.LineSpacing.body)
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
                if !dialog.prompt.isEmpty {
                    // The command a permission asks for, as the terminal shows it.
                    RequestCodeBlock(text: dialog.prompt.joined(separator: "\n"), isExpanded: true)
                }
                HStack(spacing: Theme.Space.s2) {
                    FlowLayout(spacing: Theme.Space.s2) {
                        ForEach(Array(dialog.actions.enumerated()), id: \.offset) { index, title in
                            Button(title) { onAnswer(index) }
                                .buttonStyle(.window(index == 0 ? .primary : .deny))
                        }
                    }
                    Spacer(minLength: Theme.Space.s2)
                    if dialog.actions.isEmpty {
                        Button(tr("Arrêter la session"), action: onStop)
                            .buttonStyle(.window(.secondary))
                    }
                    if isBusy {
                        BusyIndicator(size: 12)
                    }
                }
                .disabled(isBusy)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Claude Code attend dans son terminal, \(dialog.title)"))
    }
}

// MARK: - Under the composer

/// Where the session stands, and « Interrompre » / « Arrêter ».
struct ChatHostedControls: View {
    let state: ChatHostedState
    let onInterrupt: () -> Void
    let onStop: () -> Void

    var body: some View {
        HStack(alignment: .center, spacing: Theme.Space.s2) {
            Image(systemName: "terminal")
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            Text(state.statusLabel)
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .truncationMode(.tail)
            Spacer(minLength: Theme.Space.s2)
            if state.isBusy {
                BusyIndicator(size: 10)
            }
            Button(tr("Interrompre"), action: onInterrupt)
                .buttonStyle(.window(.quiet, size: .sm))
                .keyboardShortcut(".", modifiers: .command)
                .help(tr("Interrompre le tour de Claude, comme Échap dans son terminal (⌘.)"))
            Button(tr("Arrêter"), action: onStop)
                .buttonStyle(.window(.secondary, size: .sm))
                .help(tr("Arrêter la session : Claude Code se ferme comme à la fermeture de son terminal"))
        }
        .disabled(state.isBusy)
        .padding(.horizontal, 4)
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// A session Mirador ran, stopped since: how it ended (the terminal's last lines when it ended
/// on its own), and « Reprendre dans Cursor ».
struct ChatHostedStopped: View {
    let state: ChatHostedState
    let onResume: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            HStack(alignment: .center, spacing: Theme.Space.s3) {
                Image(systemName: "terminal")
                    .symbolRenderingMode(.hierarchical)
                    .foregroundStyle(Palette.ink3)
                    .accessibilityHidden(true)
                Text(state.statusLabel)
                    .font(.calloutText)
                    .lineSpacing(Theme.LineSpacing.small)
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                if state.isBusy {
                    BusyIndicator(size: 12)
                }
                Button(tr("Reprendre dans \(state.editorName)"), action: onResume)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .fixedSize()
                    .disabled(state.isBusy)
            }
            if !state.screenTail.isEmpty {
                ScreenTail(lines: state.screenTail)
            }
        }
        .padding(.vertical, 4)
    }
}

/// The terminal's last lines, as Claude Code left them.
private struct ScreenTail: View {
    let lines: [String]

    var body: some View {
        Text(lines.joined(separator: "\n"))
            .font(.system(size: 11, design: .monospaced))
            .foregroundStyle(Palette.ink2)
            .lineLimit(12)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(Theme.Space.s3)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(Palette.sunken)
            )
            .accessibilityLabel(tr("Dernières lignes du terminal"))
    }
}
