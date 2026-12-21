import MiradorCore
import SwiftUI

/// What the user asked for on a request card. Mirador never answers without one of these.
enum RequestAction: Equatable {
    case allow
    /// Adds `request.rules[rule]`, then allows.
    case always(rule: UInt32)
    case deny
    /// Question text → chosen label (several labels joined with ", ").
    case answer([String: String])
    case open
    /// A button of a terminal's screen (`RequestKind.terminal`), by its index: its key goes to
    /// the session's terminal.
    case terminal(Int)
}

/// A request in the window, as a strip (« tour de contrôle »): the signal tab with the
/// workspace's callsign and the kind of request, then the session, what Claude waits for, the
/// detail as code and the actions; the session's figures in ruled boxes at the right. One filled
/// button per strip.
struct WindowRequestCard: View {
    let request: RequestView
    var client: String?
    /// The request's session, for its figures (model, context, tokens, cost).
    var session: SessionView?
    /// For « il y a 4 min ».
    var now: Int64 = currentTimeMs()
    /// Opens the workspace page; nil on that page.
    var onSelectWorkspace: (() -> Void)?
    /// Previews: the context, already open.
    var previewContext: RequestContextState = .hidden
    /// Previews: questions already answered.
    var previewQuestions: QuestionFlowState?
    let onAction: (RequestAction) -> Void

    @Environment(\.requestContext) private var contextLoader
    @State private var context: RequestContextState?
    @Environment(\.chatIsNarrow) private var isNarrow

    var body: some View {
        Strip(tab: StripTab(callsign: callsign, word: kindLabel, tone: .signal)) {
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                if isNarrow {
                    VStack(alignment: .leading, spacing: 2) {
                        title
                        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                            if request.fullAccess { FullAccessMark() }
                            metaText
                            Spacer(minLength: Theme.Space.s2)
                            contextButton
                        }
                    }
                } else {
                    HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                        title
                        if request.fullAccess { FullAccessMark() }
                        Spacer(minLength: Theme.Space.s2)
                        contextButton
                        metaText
                    }
                }

                if currentContext.isOpen {
                    RequestContextBox(state: currentContext)
                }

                if request.kind != .question || request.questions.isEmpty {
                    Text(request.sentence)
                        .font(.system(size: 13))
                        .lineSpacing(Theme.LineSpacing.body)
                        .foregroundStyle(Palette.ink2)
                        .fixedSize(horizontal: false, vertical: true)
                }

                if request.kind == .terminal, let explanation = request.terminal?.detail, !explanation.isEmpty {
                    Text(explanation)
                        .font(.system(size: 13))
                        .lineSpacing(Theme.LineSpacing.body)
                        .foregroundStyle(Palette.ink2)
                        .fixedSize(horizontal: false, vertical: true)
                }

                if let detail = request.detail, !detail.isEmpty {
                    // A terminal's prompt shows whole: its lines are what « Autoriser » accepts.
                    RequestCodeBlock(text: detail, isExpanded: request.kind == .terminal)
                }

                switch request.kind {
                case .permission:
                    permissionActions
                case .question:
                    WindowQuestionFlow(
                        questions: request.questions,
                        opensIn: request.opensIn,
                        initial: previewQuestions,
                        onAnswer: { onAction(.answer($0)) },
                        onOpen: { onAction(.open) }
                    )
                    .id(request.id)
                case .notice:
                    if let prompt = request.editorPrompt {
                        editorPromptActions(prompt)
                    } else {
                        HStack {
                            Spacer(minLength: 0)
                            openButton(tr("Ouvrir dans \(request.opensIn)"))
                        }
                    }
                case .terminal:
                    terminalActions
                }
            }
        } meta: {
            let items = MetaBoxes.items(for: session?.tokens)
            if !items.isEmpty {
                MetaBoxes(items: items)
            }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(kindLabel), \(request.label)")
    }

    @ViewBuilder
    private var contextButton: some View {
        if canShowContext {
            RequestContextButton(isOpen: currentContext.isOpen, action: toggleContext)
        }
    }

    private var metaText: some View {
        Text(meta)
            .font(.system(size: 12))
            .foregroundStyle(Palette.ink3)
            .lineLimit(1)
            .fixedSize()
    }

    private var currentContext: RequestContextState { context ?? previewContext }

    private var canShowContext: Bool {
        // A terminal's screen is no message of Claude's: nothing before it to read.
        request.kind != .terminal && !request.sessionId.isEmpty
            && (contextLoader != nil || previewContext != .hidden)
    }

    /// Opens (reading the transcript once more, it may have grown) or closes the context.
    private func toggleContext() {
        if currentContext.isOpen {
            context = .hidden
            return
        }
        guard let contextLoader else { return }
        context = .loading
        let sessionId = request.sessionId, receivedAt = request.receivedAt
        Task {
            let text = await contextLoader.load(sessionId, receivedAt)
            if context == .loading { context = .shown(text) }
        }
    }

    /// The core's callsign; « SANS-NOM » would say less than the project's name.
    private var callsign: String {
        request.callsign.isEmpty ? request.project.uppercased() : request.callsign
    }

    @ViewBuilder
    private var title: some View {
        let text = request.session.flatMap { $0.isEmpty ? nil : $0 } ?? request.project
        if let onSelectWorkspace {
            Button(action: onSelectWorkspace) {
                Text(text)
            }
            .buttonStyle(TitleLinkStyle())
            .help(tr("Voir le workspace \(request.project)"))
        } else {
            Text(text)
                .font(.system(size: 14, weight: .medium))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
        }
    }

    /// « Bash · sous-agent · il y a 4 min ».
    private var meta: String {
        var parts: [String] = []
        if let tool = request.tool, request.kind == .permission || request.editorPrompt != nil { parts.append(tool) }
        if request.fromSubagent { parts.append(tr("sous-agent")) }
        parts.append(timeAgo(nowMs: now, atMs: request.receivedAt))
        return parts.joined(separator: " · ")
    }

    private var kindLabel: String { RequestCard.kindWord(of: request) }

    /// A permission waiting in the editor: no Autoriser nor Refuser, Mirador cannot give it.
    /// The core's words where the decisions would be, then « Ouvrir dans Cursor » as the
    /// strip's one filled button.
    private func editorPromptActions(_ prompt: String) -> some View {
        actionRow(spacing: Theme.Space.s3) {
            Text(prompt)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink2)
                .fixedSize(horizontal: false, vertical: true)
        } link: {
            Button { onAction(.open) } label: {
                OpenLinkLabel(title: tr("Ouvrir dans \(request.opensIn)"))
            }
            .buttonStyle(.window(.primary))
            .fixedSize()
        }
    }

    /// A terminal's screen: its buttons (the first one filled, the others say no, as in the
    /// chat), and the way to the chat at the right. A screen answered in a terminal only has
    /// the link.
    private var terminalActions: some View {
        actionRow {
            FlowLayout(spacing: Theme.Space.s2) {
                ForEach(Array((request.terminal?.actions ?? []).enumerated()), id: \.offset) { index, title in
                    Button(title) { onAction(.terminal(index)) }
                        .buttonStyle(.window(index == 0 ? .primary : .deny))
                }
            }
        } link: {
            openButton(tr("Ouvrir dans \(request.opensIn)"))
        }
    }

    private var permissionActions: some View {
        actionRow {
            FlowLayout(spacing: Theme.Space.s2) {
                Button(tr("Autoriser")) { onAction(.allow) }
                    .buttonStyle(.window(.primary))
                alwaysButton
                Button(tr("Refuser")) { onAction(.deny) }
                    .buttonStyle(.window(.deny))
            }
        } link: {
            openButton(tr("Ouvrir dans \(request.opensIn)"))
        }
    }

    /// The answers, and the way to the editor at the right; under them in a narrow window.
    @ViewBuilder
    private func actionRow(
        spacing: CGFloat = Theme.Space.s2, @ViewBuilder _ answers: () -> some View, @ViewBuilder link: () -> some View
    ) -> some View {
        if isNarrow {
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                answers()
                link().frame(maxWidth: .infinity, alignment: .trailing)
            }
        } else {
            HStack(spacing: spacing) {
                answers()
                Spacer(minLength: Theme.Space.s2)
                link()
            }
        }
    }

    /// « Toujours autoriser » adds the first rule; with several, a menu says which one.
    @ViewBuilder
    private var alwaysButton: some View {
        if request.rules.count > 1 {
            Menu {
                ForEach(Array(request.rules.enumerated()), id: \.offset) { index, rule in
                    Button(rule) { onAction(.always(rule: UInt32(index))) }
                }
            } label: {
                Text(tr("Toujours autoriser"))
            }
            .menuStyle(.button)
            .menuIndicator(.hidden)
            .buttonStyle(.window(.secondary))
            .fixedSize()
        } else {
            let rule = request.rules.first
            Button(tr("Toujours autoriser")) { onAction(.always(rule: 0)) }
                .buttonStyle(.window(.secondary))
                .disabled(rule == nil)
                .help(rule ?? "")
                .accessibilityHint(rule ?? "")
        }
    }

    private func openButton(_ title: String) -> some View {
        Button { onAction(.open) } label: {
            OpenLinkLabel(title: title)
        }
        .buttonStyle(.window(.quiet, size: .sm))
        .fixedSize()
    }
}

/// « Ouvrir dans Cursor ↗ »: the words, then the arrow.
struct OpenLinkLabel: View {
    let title: String

    var body: some View {
        HStack(spacing: Theme.Space.s1) {
            Text(title)
            Image(systemName: "arrow.up.right")
                .font(.system(size: 10, weight: .medium))
        }
    }
}

/// The workspace name of a card, as a link to its page: `headline`, accent on hover.
private struct TitleLinkStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Link(configuration: configuration)
    }

    private struct Link: View {
        let configuration: ButtonStyleConfiguration
        @State private var isHovered = false

        var body: some View {
            configuration.label
                .font(.system(size: 14, weight: .medium))
                .foregroundStyle(isHovered ? Palette.ink2 : Palette.ink)
                .lineLimit(1)
                .contentShape(Rectangle())
                .opacity(configuration.isPressed ? 0.7 : 1)
                .onHover { isHovered = $0 }
        }
    }
}

/// The command, file or URL of a request, as is (`.mi-code`): `sunken`, SF Mono. One line cut
/// in the middle; a click shows it whole, and the tooltip always does.
struct RequestCodeBlock: View {
    let text: String
    @State private var isExpanded: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// `isExpanded`: shown whole from the start.
    init(text: String, isExpanded: Bool = false) {
        self.text = text
        _isExpanded = State(initialValue: isExpanded)
    }

    var body: some View {
        Text(text)
            .font(.code)
            .lineSpacing(Theme.LineSpacing.small)
            .foregroundStyle(Palette.ink)
            .lineLimit(isExpanded ? nil : 1)
            .truncationMode(.middle)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.vertical, 10)
            .padding(.horizontal, Theme.Space.s3)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)))
            .contentShape(Rectangle())
            .onTapGesture {
                withAnimation(reduceMotion ? nil : .easeOut(duration: 0.2)) { isExpanded.toggle() }
            }
            .help(text)
    }
}

/// Answers the questions of a request. One question: a single choice answers on click, a multiple
/// choice ticks options, then « Envoyer ». Several: a tab per question (its short title, a check
/// once answered); an answer is recorded, then the next question without one shows, and nothing
/// leaves before « Envoyer les réponses ».
private struct WindowQuestionFlow: View {
    /// « Cursor », « Kiro »: where the session runs.
    let opensIn: String
    let onAnswer: ([String: String]) -> Void
    let onOpen: () -> Void

    @State private var flow: QuestionFlowState
    @State private var isSent = false
    /// The option under the pointer: its preview is the one shown.
    @State private var focusedOption: String?
    /// « Autre réponse »: the row turned into a field.
    @State private var isWritingOther: Bool
    @FocusState private var isOtherFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    /// `initial`: previews, some questions already answered.
    init(questions: [QuestionView], opensIn: String, initial: QuestionFlowState? = nil,
         onAnswer: @escaping ([String: String]) -> Void, onOpen: @escaping () -> Void) {
        self.opensIn = opensIn
        self.onAnswer = onAnswer
        self.onOpen = onOpen
        let flow = initial ?? QuestionFlowState(questions: questions)
        _flow = State(initialValue: flow)
        _isWritingOther = State(initialValue: !flow.shown.other.isEmpty)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            if let question = flow.current {
                if flow.hasTabs {
                    SegmentedControl(
                        label: tr("Questions"),
                        options: flow.questions.indices.map { ($0, flow.title(of: $0)) },
                        selection: flow.index,
                        checked: Set(flow.questions.indices.filter(flow.isAnswered))
                    ) { flow.show($0) }
                }

                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                    Text(question.question)
                        .font(.system(size: 14))
                        .lineSpacing(Theme.LineSpacing.body)
                        .foregroundStyle(Palette.ink)
                        .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 0)
                    if !flow.hasTabs, let header = question.header, !header.isEmpty {
                        Text(header)
                            .font(.system(size: 12))
                            .foregroundStyle(Palette.ink3)
                            .lineLimit(1)
                            .fixedSize()
                    }
                }

                if question.hasPreviews {
                    // As in Claude Code: the options on the left, the preview of the one under
                    // the pointer on the right.
                    HStack(alignment: .top, spacing: Theme.Space.s3) {
                        VStack(alignment: .leading, spacing: Theme.Space.s1) {
                            options(of: question)
                            otherRow(of: question)
                        }
                        .frame(minWidth: 240, maxWidth: 360, alignment: .leading)
                        QuestionPreviewBox(option: previewed(in: question))
                            .frame(minWidth: 280, maxWidth: .infinity, alignment: .leading)
                    }
                    // At its own height: given the card's, the options' rows took the height of
                    // descriptions on one line and drew them on several, one over the other
                    // (17 December, a tall preview on a wide window).
                    .fixedSize(horizontal: false, vertical: true)
                } else {
                    VStack(alignment: .leading, spacing: Theme.Space.s1) {
                        options(of: question)
                        otherRow(of: question)
                    }
                    .frame(maxWidth: 560, alignment: .leading)
                }

                HStack(spacing: Theme.Space.s2) {
                    if question.multiSelect {
                        Button(confirmTitle) { confirm() }
                            .buttonStyle(.window(flow.hasTabs ? .secondary : .primary))
                            .disabled(flow.shown.text(in: question) == nil)
                    }
                    if flow.hasTabs {
                        Button(tr("Envoyer les réponses")) { sendAll() }
                            .buttonStyle(.window(.primary))
                            .disabled(!flow.isComplete)
                    }
                    Spacer(minLength: 0)
                    openButton
                }
            } else {
                HStack {
                    Spacer(minLength: 0)
                    openButton
                }
            }
        }
        .disabled(isSent)
        .onChange(of: flow.index) {
            focusedOption = nil
            isWritingOther = !flow.shown.other.isEmpty
        }
    }

    /// One row per option, numbered: a click answers (or ticks, for several answers).
    private func options(of question: QuestionView) -> some View {
        ForEach(Array(question.options.enumerated()), id: \.offset) { index, option in
            let isSelected = question.multiSelect
                ? flow.shown.options.contains(option)
                : flow.chosenOption == option
            Button { choose(option, in: question) } label: {
                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                    if question.multiSelect {
                        Image(systemName: isSelected ? "checkmark.square.fill" : "square")
                            .font(.system(size: 13))
                            .foregroundStyle(isSelected ? Palette.run : Palette.ink3)
                            .frame(width: 18)
                    } else {
                        Text("\(index + 1)")
                            .font(.system(size: 11, design: .monospaced))
                            .foregroundStyle(Palette.ink3)
                            .frame(width: 18)
                    }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(option)
                            .font(.system(size: 13))
                            .foregroundStyle(Palette.ink)
                        if let description = question.detail(of: option)?.description {
                            Text(description)
                                .font(.system(size: 12))
                                .lineSpacing(Theme.LineSpacing.small)
                                .foregroundStyle(Palette.ink2)
                        }
                    }
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                    Spacer(minLength: 0)
                    if !question.multiSelect && isSelected {
                        Image(systemName: "checkmark")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(Palette.ink2)
                            .accessibilityHidden(true)
                    }
                }
                .padding(.horizontal, Theme.Space.s3)
                .padding(.vertical, Theme.Space.s2)
                .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(OptionRowStyle(
                isFocused: (!question.multiSelect && isSelected)
                    || (question.hasPreviews && previewed(in: question)?.label == option)
            ))
            .onHover { if $0 { focusedOption = option } }
            .accessibilityAddTraits(isSelected ? .isSelected : [])
        }
    }

    /// The last row, as in Claude Code: a free answer. A click turns it into a field; ↩ records
    /// it (one choice) or the text joins the ticked options (several).
    private func otherRow(of question: QuestionView) -> some View {
        let hasOther = !flow.shown.trimmedOther.isEmpty
        return HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
            if question.multiSelect {
                Image(systemName: hasOther ? "checkmark.square.fill" : "square")
                    .font(.system(size: 13))
                    .foregroundStyle(hasOther ? Palette.run : Palette.ink3)
                    .frame(width: 18)
            } else {
                Text("\(question.options.count + 1)")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .frame(width: 18)
            }
            if isWritingOther {
                otherField(of: question)
                if !question.multiSelect {
                    Button(confirmTitle) { confirm() }
                        .buttonStyle(.window(flow.hasTabs ? .secondary : .primary, size: .sm))
                        .disabled(!hasOther)
                        .fixedSize()
                }
            } else {
                Text(tr("Autre réponse"))
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.ink2)
                Spacer(minLength: 0)
            }
        }
        .padding(.horizontal, Theme.Space.s3)
        .padding(.vertical, Theme.Space.s2)
        .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                .fill(isWritingOther ? Palette.controlFillHover : Palette.controlFill)
        )
        .contentShape(Rectangle())
        .onTapGesture {
            guard !isWritingOther else { return }
            isWritingOther = true
            isOtherFocused = true
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(tr("Autre réponse"))
    }

    @ViewBuilder
    private func otherField(of question: QuestionView) -> some View {
        let text = flow.shown.other
        if drawsFieldsAsText {
            Text(text.isEmpty ? tr("Réponse libre") : text)
                .font(.system(size: 13))
                .foregroundStyle(text.isEmpty ? Palette.ink3 : Palette.ink)
                .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            TextField(tr("Réponse libre"), text: Binding(get: { flow.shown.other }, set: { flow.setOther($0) }),
                      prompt: Text(tr("Réponse libre")).foregroundStyle(Palette.ink3), axis: .vertical)
                .textFieldStyle(.plain)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .lineLimit(1 ... 6)
                .focused($isOtherFocused)
                .onSubmit { confirm() }
                .onExitCommand {
                    // Back to the recorded answer, if any.
                    flow.cancelOther()
                    isWritingOther = !flow.shown.other.isEmpty
                }
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var openButton: some View {
        Button(action: onOpen) {
            OpenLinkLabel(title: tr("Répondre dans \(opensIn)"))
        }
        .buttonStyle(.window(.quiet, size: .sm))
        .fixedSize()
    }

    /// One question: « Envoyer ». Several: « Suivant » while another waits, else « Valider ».
    private var confirmTitle: String {
        if !flow.hasTabs { return tr("Envoyer") }
        return flow.othersWait ? tr("Suivant") : tr("Valider")
    }

    /// The option whose preview shows: the one under the pointer, else the first with a preview.
    private func previewed(in question: QuestionView) -> QuestionOptionView? {
        if let focusedOption, let detail = question.detail(of: focusedOption) { return detail }
        return question.details.first { $0.preview != nil }
    }

    private func choose(_ option: String, in question: QuestionView) {
        if question.multiSelect {
            flow.toggle(option)
        } else {
            flow.choose(option)
            answered()
        }
    }

    /// Records the ticked options or the free answer of the current question.
    private func confirm() {
        guard flow.confirm() else { return }
        answered()
    }

    /// One question: its answer leaves at once, as before. Several: they wait for « Envoyer les
    /// réponses ».
    private func answered() {
        if flow.hasTabs {
            isWritingOther = !flow.shown.other.isEmpty
        } else {
            sendAll()
        }
    }

    /// Sends every answer, after a click on « Envoyer les réponses » (or on the answer of a lone
    /// question).
    private func sendAll() {
        guard flow.isComplete, !isSent else { return }
        isSent = true
        isWritingOther = false
        onAnswer(flow.answers)
    }
}

/// An option of a question: `control-fill`, a step darker under the pointer or while its
/// preview shows.
private struct OptionRowStyle: ButtonStyle {
    var isFocused = false

    func makeBody(configuration: Configuration) -> some View {
        Row(configuration: configuration, isFocused: isFocused)
    }

    private struct Row: View {
        let configuration: ButtonStyleConfiguration
        let isFocused: Bool
        @State private var isHovered = false
        @Environment(\.isEnabled) private var isEnabled

        var body: some View {
            configuration.label
                .background(
                    RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                        .fill((isHovered || isFocused) && isEnabled ? Palette.controlFillHover : Palette.controlFill)
                )
                .opacity(configuration.isPressed ? 0.8 : 1)
                .onHover { isHovered = $0 }
        }
    }
}

/// The preview of an option (an ASCII mockup, a snippet), as Claude Code shows it: monospaced,
/// on `sunken`, lines kept whole (wide ones scroll sideways).
struct QuestionPreviewBox: View {
    let option: QuestionOptionView?

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            Text(option.map { tr("Aperçu · \($0.label)") } ?? tr("Aperçu"))
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
            if let preview = option?.preview {
                // Lines are never wrapped (an ASCII mockup would break): a smaller size if
                // needed, then a sideways scroll for the widest ones.
                ViewThatFits(in: .horizontal) {
                    previewText(preview, size: 12)
                    previewText(preview, size: 10)
                    ScrollView(.horizontal) { previewText(preview, size: 10) }
                }
            } else {
                Text(tr("Pas d’aperçu pour cette réponse."))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
            }
        }
        .padding(Theme.Space.s3)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(SunkenFill().clipShape(RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)))
    }

    private func previewText(_ preview: String, size: CGFloat) -> some View {
        Text(preview)
            .font(.system(size: size, design: .monospaced))
            .lineSpacing(Theme.LineSpacing.small)
            .foregroundStyle(Palette.ink)
            .fixedSize()
            .textSelection(.enabled)
    }
}

extension QuestionView {
    /// True when at least one option comes with a preview.
    var hasPreviews: Bool { details.contains { $0.preview != nil } }

    /// The description and preview of an option, by its label.
    func detail(of label: String) -> QuestionOptionView? {
        details.first { $0.label == label }
    }
}
