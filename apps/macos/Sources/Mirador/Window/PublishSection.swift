import MiradorCore
import SwiftUI

// « Publier », on « À relire » : from the copy of a task to its merged pull request. The branch
// and what is left to send, the text (the user's, or proposed by the session's agent), then one
// button for the whole way, less in its menu. What git and the project's hooks say shows as it
// comes. The core does and words everything (`isolation::publish`); this file lays it out.

struct PublishActions {
    var edit: (PublishDraft) -> Void = { _ in }
    var publish: (PublishChoiceView) -> Void = { _ in }
    var cancel: () -> Void = {}
    /// nil: this conversation takes no message from Mirador.
    var askText: (() -> Void)?
    var openConversation: () -> Void = {}
    /// Once confirmed.
    var merge: (MergeView) -> Void = { _ in }
    var removeCopy: () -> Void = {}
}

struct PublishSection: View {
    let state: CopyPublishing
    /// Mirador runs the session: deleting the copy stops it first.
    var isHosted = false
    var actions = PublishActions()

    @State private var merging: MergeView?

    var body: some View {
        if let removed = state.removed {
            ControlSection(title: tr("Publier")) { HelpText(removed) }
        } else if let copy = state.copy {
            ControlSection(title: tr("Publier")) {
                VStack(alignment: .leading, spacing: 0) {
                    PublishBranchLine(copy: copy)
                    if let pullRequest = state.pullRequest {
                        PublishRule()
                        PublishPullRequestRow(
                            pullRequest: pullRequest, isHosted: isHosted, isBusy: state.isBusy,
                            onMerge: { merging = $0 }, onRemoveCopy: actions.removeCopy)
                    }
                    let choices = publishChoices(publication: copy, pullRequest: state.pullRequest)
                    if !choices.isEmpty || state.progress != nil {
                        PublishRule()
                        PublishForm(state: state, copy: copy, choices: choices, asksAtOnce: isHosted, actions: actions)
                    }
                    if let error = state.error {
                        PublishRule()
                        Text(error)
                            .font(.calloutText)
                            .foregroundStyle(Palette.danger)
                            .fixedSize(horizontal: false, vertical: true)
                            .textSelection(.enabled)
                            .padding(Theme.Space.s4)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .controlPanel()
                if let error = state.gitHubError { HelpText(error) }
            }
            .mergeQuestion($merging, onConfirm: actions.merge)
        } else if let error = state.error {
            ControlSection(title: tr("Publier")) { HelpText(error) }
        }
    }
}

/// « mirador/export → main », and what is left to send.
private struct PublishBranchLine: View {
    let copy: CopyPublicationView

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Image(systemName: "arrow.triangle.branch")
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .accessibilityHidden(true)
            Text(copy.branch.isEmpty ? tr("Sans branche") : copy.branch)
                .font(.code)
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.middle)
                .textSelection(.enabled)
            Text(tr("depuis \(copy.base)"))
                .font(.calloutText)
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .layoutPriority(1)
            Spacer(minLength: Theme.Space.s2)
            Text(copy.stateLabel)
                .font(.calloutText)
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
                .layoutPriority(1)
        }
        .padding(.horizontal, Theme.Space.s4)
        .frame(minHeight: 44)
        .accessibilityElement(children: .combine)
    }
}

/// The branch's pull request: its page, « Fusionner », then the copy to delete.
private struct PublishPullRequestRow: View {
    let pullRequest: CopyPullRequestView
    let isHosted: Bool
    let isBusy: Bool
    let onMerge: (MergeView) -> Void
    let onRemoveCopy: () -> Void

    @Environment(\.openURL) private var openURL

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Theme.Space.s4) {
                words.frame(minWidth: 240, idealWidth: 240, maxWidth: .infinity, alignment: .leading)
                buttons
            }
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                words.frame(maxWidth: .infinity, alignment: .leading)
                buttons
            }
        }
        .padding(.horizontal, Theme.Space.s4)
        .padding(.vertical, 10)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(pullRequest.title)
                .font(.bodyText)
                .foregroundStyle(Palette.ink)
                .lineLimit(2)
            HStack(spacing: 5) {
                Text(verbatim: "Pull request #\(pullRequest.number) ·")
                    .foregroundStyle(Palette.ink3)
                Text(pullRequest.stateLabel)
                    .foregroundStyle(
                        pullRequest.isBlocked ? Palette.danger : pullRequest.stage == .merged ? Palette.done : Palette.ink2)
            }
            .font(.calloutText)
            .lineLimit(1)
        }
        .accessibilityElement(children: .combine)
    }

    private var buttons: some View {
        HStack(spacing: Theme.Space.s2) {
            if isBusy { BusyIndicator() }
            Button(tr("Ouvrir sur GitHub")) {
                if let url = URL(string: pullRequest.url) { openURL(url) }
            }
            .buttonStyle(.window(.secondary, size: .sm))
            if let merge = pullRequest.merge {
                Button(tr("Fusionner")) { onMerge(merge) }
                    .buttonStyle(.window(.accent, size: .sm))
            }
            if pullRequest.stage == .merged {
                Button(isHosted ? tr("Arrêter la session et supprimer la copie") : tr("Supprimer la copie"), action: onRemoveCopy)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .help(tr("Le dossier de la copie et sa branche ici : tout est déjà fusionné sur GitHub."))
            }
        }
        .fixedSize()
        .disabled(isBusy)
    }
}

/// The text and the button that sends it, then how it goes.
private struct PublishForm: View {
    let state: CopyPublishing
    let copy: CopyPublicationView
    let choices: [PublishChoiceView]
    /// « Demander le texte à l’agent » sends its message; else it is a draft in the chat.
    let asksAtOnce: Bool
    let actions: PublishActions

    private var commits: Bool { choices.first?.commits == true }
    private var opens: Bool { choices.first?.opensPullRequest == true }
    private var isAsking: Bool { state.askedAt != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s4) {
            if !choices.isEmpty {
                if commits {
                    field(tr("Message du commit"), text: \.commit, lines: 2 ... 8)
                }
                if opens {
                    field(tr("Titre de la pull request"), text: \.title, lines: 1 ... 2)
                    field(tr("Description"), text: \.body, lines: 3 ... 16, placeholder: tr("Facultative"))
                    draftToggle
                }
                if commits || opens { textLine }
                ForEach(copy.warnings, id: \.self) { warning in
                    Text("\(Image(systemName: "exclamationmark.triangle")) \(warning)")
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let blocked = copy.blocked, !isAsking {
                    Text(blocked)
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink2)
                        .fixedSize(horizontal: false, vertical: true)
                }
                send
            }
            if let progress = state.progress {
                PublishProgressBlock(progress: progress, onCancel: actions.cancel)
            }
        }
        .padding(Theme.Space.s4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func field(
        _ label: String, text: WritableKeyPath<PublishDraft, String>, lines: ClosedRange<Int>, placeholder: String = ""
    ) -> some View {
        PublishField(
            label: label,
            text: Binding(
                get: { state.draft[keyPath: text] },
                set: { words in
                    var draft = state.draft
                    draft[keyPath: text] = words
                    actions.edit(draft)
                }),
            placeholder: placeholder, lines: lines)
            .disabled(state.isPublishing)
    }

    private var draftToggle: some View {
        Button {
            var draft = state.draft
            draft.isDraft.toggle()
            actions.edit(draft)
        } label: {
            HStack(spacing: Theme.Space.s2) {
                CheckboxMark(isOn: state.draft.isDraft)
                Text(tr("Ouvrir en brouillon"))
                    .font(.bodyText)
                    .foregroundStyle(Palette.ink)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(tr("Ouvrir en brouillon"))
        .accessibilityValue(state.draft.isDraft ? tr("Coché") : tr("Non coché"))
        .accessibilityAddTraits(.isToggle)
    }

    /// « Demander le texte à l’agent », what it is doing, or its text to take back.
    @ViewBuilder
    private var textLine: some View {
        if isAsking {
            HStack(spacing: Theme.Space.s2) {
                BusyIndicator(size: 10)
                Text(tr("L’agent écrit le texte dans la conversation."))
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink2)
                Button(tr("Voir"), action: actions.openConversation)
                    .buttonStyle(.window(.quiet, size: .sm))
            }
        } else {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: Theme.Space.s2) {
                    if let askText = actions.askText {
                        Button(tr("Demander le texte à l’agent"), action: askText)
                            .buttonStyle(.window(.secondary, size: .sm))
                            .disabled(copy.blocked != nil || state.holdsTask)
                            .help(asksAtOnce
                                ? tr("Un message part dans la conversation : l’agent propose le message du commit, le titre et la description, sans rien modifier.")
                                : tr("Le message s’ouvre dans la conversation, à relire et à envoyer : l’agent propose le message du commit, le titre et la description, sans rien modifier."))
                    }
                    if state.draft.differsFromProposal {
                        Button(tr("Reprendre le texte de l’agent")) {
                            var draft = state.draft
                            draft.takeProposal()
                            actions.edit(draft)
                        }
                        .buttonStyle(.window(.quiet, size: .sm))
                    }
                }
                if state.hasNoText {
                    HStack(spacing: Theme.Space.s2) {
                        Text(tr("L’agent a répondu sans proposer de texte."))
                            .font(.calloutText)
                            .foregroundStyle(Palette.ink2)
                        Button(tr("Voir"), action: actions.openConversation)
                            .buttonStyle(.window(.quiet, size: .sm))
                    }
                }
            }
        }
    }

    /// The whole way in one button, less in its menu.
    @ViewBuilder
    private var send: some View {
        if let main = choices.first {
            HStack(spacing: 2) {
                Button(main.label) { actions.publish(main) }
                    .buttonStyle(.window(.accent, size: .sm))
                    .disabled(!canSend(main))
                if choices.count > 1 {
                    Menu {
                        ForEach(choices.dropFirst(), id: \.label) { choice in
                            Button(choice.label) { actions.publish(choice) }
                                .disabled(!canSend(choice))
                        }
                    } label: {
                        Image(systemName: "chevron.down")
                            .font(.system(size: 9, weight: .bold))
                    }
                    .menuStyle(.button)
                    .menuIndicator(.hidden)
                    .buttonStyle(.window(.accent, size: .sm))
                    .help(tr("S’arrêter avant"))
                    .accessibilityLabel(tr("S’arrêter avant"))
                }
            }
            .fixedSize()
            .disabled(copy.blocked != nil || state.holdsTask || !state.isReady)
        }
    }

    /// The text it needs is there.
    private func canSend(_ choice: PublishChoiceView) -> Bool {
        let isWritten = { (text: String) in !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
        return (!choice.commits || isWritten(state.draft.commit)) && (!choice.opensPullRequest || isWritten(state.draft.title))
    }
}

/// A named text field that grows with its lines.
private struct PublishField: View {
    let label: String
    @Binding var text: String
    let placeholder: String
    let lines: ClosedRange<Int>

    @FocusState private var isFocused: Bool
    /// The previews draw fields as plain text.
    @Environment(\.chatStaticRendering) private var isStatic

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Text(label)
                .font(.calloutText)
                .foregroundStyle(Palette.ink2)
                .accessibilityHidden(true)
            Group {
                if isStatic {
                    Text(text.isEmpty ? placeholder : text)
                        .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    TextField(
                        label, text: $text, prompt: Text(placeholder).foregroundStyle(Palette.ink3), axis: .vertical)
                        .textFieldStyle(.plain)
                        .labelsHidden()
                        .foregroundStyle(Palette.ink)
                        .lineLimit(lines)
                        .focused($isFocused)
                }
            }
            .font(.bodyText)
            .lineSpacing(Theme.LineSpacing.body)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 10)
            .padding(.vertical, 7)
            .fieldChrome(isFocused: isFocused)
            .onTapGesture { isFocused = true }
        }
    }
}

/// The steps, then what the commands say: the last line, all of it a click away.
private struct PublishProgressBlock: View {
    let progress: PublishProgressView
    let onCancel: () -> Void

    @State private var showsOutput: Bool?

    /// A failure is explained by what was said.
    private var isOpen: Bool { showsOutput ?? (progress.failure != nil) }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            HStack(spacing: Theme.Space.s4) {
                ForEach(progress.steps, id: \.label) { step in
                    HStack(spacing: 6) {
                        glyph(step.state).frame(width: 14)
                        Text(step.label)
                            .font(.calloutText)
                            .foregroundStyle(step.state == .waiting ? Palette.ink3 : Palette.ink)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(step.label)
                    .accessibilityValue(words(step.state))
                }
                Spacer(minLength: 0)
                if progress.running {
                    Button(tr("Arrêter"), action: onCancel)
                        .buttonStyle(.window(.quiet, size: .sm))
                }
            }
            if let failure = progress.failure {
                Text(failure)
                    .font(.calloutText)
                    .foregroundStyle(Palette.danger)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
            }
            if !progress.output.isEmpty {
                if isOpen {
                    output
                } else if progress.running, let last = progress.output.last(where: { !$0.isEmpty }) {
                    Text(last)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .truncationMode(.middle)
                }
                Button(isOpen ? tr("Masquer la sortie") : tr("Voir la sortie")) { showsOutput = !isOpen }
                    .buttonStyle(.window(.quiet, size: .sm))
                    .padding(.leading, -6)
                    .help(tr("Ce que git, les hooks du projet et gh ont écrit"))
            }
        }
    }

    private var output: some View {
        let text = Text(progress.output.joined(separator: "\n"))
            .font(.system(size: 11, design: .monospaced))
            .foregroundStyle(Palette.ink2)
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(10)
        // The last lines first: they say what went wrong.
        return ViewThatFits(in: .vertical) {
            text
            ScrollView { text }.defaultScrollAnchor(.bottom)
        }
        .frame(maxHeight: 220)
        .fixedSize(horizontal: false, vertical: true)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous).fill(Palette.controlFill))
    }

    @ViewBuilder
    private func glyph(_ state: PublishStepState) -> some View {
        switch state {
        case .waiting:
            Image(systemName: "circle").font(.system(size: 9)).foregroundStyle(Palette.ink3)
        case .running:
            BusyIndicator(size: 11)
        case .done:
            Image(systemName: "checkmark").font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.done)
        case .failed:
            Image(systemName: "xmark").font(.system(size: 11, weight: .semibold)).foregroundStyle(Palette.danger)
        }
    }

    private func words(_ state: PublishStepState) -> String {
        switch state {
        case .waiting: tr("En attente")
        case .running: tr("En cours")
        case .done: tr("Fait")
        case .failed: tr("Échec")
        }
    }
}

private struct PublishRule: View {
    var body: some View {
        Rectangle().fill(Palette.line).frame(height: 1)
    }
}

// MARK: - Merging

/// « Fusionner la pull request n° 48 dans main ? » : asked each time, since it cannot be undone
/// from Mirador.
private struct MergeQuestion: ViewModifier {
    @Binding var pending: MergeView?
    let onConfirm: (MergeView) -> Void

    func body(content: Content) -> some View {
        content.alert(
            pending?.question ?? "",
            isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
            presenting: pending
        ) { merge in
            Button(tr("Fusionner")) { onConfirm(merge) }
            Button(tr("Annuler"), role: .cancel) {}
        } message: { merge in
            Text(merge.detail)
        }
    }
}

extension View {
    func mergeQuestion(_ pending: Binding<MergeView?>, onConfirm: @escaping (MergeView) -> Void) -> some View {
        modifier(MergeQuestion(pending: pending, onConfirm: onConfirm))
    }
}
