import MiradorCore
import SwiftUI

/// A request in the notch, as a strip (`Encoche`): at the left, its workspace's callsign and
/// what it is (« Autorisation ») on the signal color; at the right, the session, what Claude waits
/// for, the command as code, then the actions. All words come ready from the core.
struct RequestCard: View {
    let request: RequestView
    /// Now, for « il y a 4 min » (the notch refreshes it every 30 s while open).
    var now: Int64 = currentTimeMs()
    var onAllow: () -> Void = {}
    /// Adds the rule at this index of `request.rules`, then allows.
    var onAlways: (UInt32) -> Void = { _ in }
    var onDeny: () -> Void = {}
    /// Question text → chosen label (several labels joined with ", ").
    var onAnswer: ([String: String]) -> Void = { _ in }
    var onOpen: () -> Void = {}
    /// A button of a terminal's screen (`request.terminal`): its index. The key goes to the
    /// session's terminal on this click only.
    var onTerminal: (Int) -> Void = { _ in }
    /// Previews: the context, already open.
    var previewContext: RequestContextState = .hidden
    /// Previews: questions already answered.
    var previewQuestions: QuestionFlowState?
    /// The most the card may measure (the notch's queue): past it, its body scrolls between its
    /// head and its actions. nil: as tall as its content.
    var maxHeight: CGFloat?

    @Environment(\.requestContext) private var contextLoader
    @State private var context: RequestContextState?

    /// The tab at the left: room for « ATE·PORTAIL » at 12 pt.
    static let tabWidth: CGFloat = 112

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            tab
            content
        }
        .fixedSize(horizontal: false, vertical: true)
        .background(Palette.notchSurface)
        .clipShape(RoundedRectangle(cornerRadius: 14, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 14, style: .continuous)
                .strokeBorder(Palette.notchLine, lineWidth: 1)
        )
        .accessibilityElement(children: .contain)
        .accessibilityLabel(accessibilityTitle)
    }

    private var tab: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            // A break after « · » lets a long callsign wrap there rather than anywhere.
            Text(request.callsign.replacingOccurrences(of: "·", with: "·\u{200B}"))
                .font(.system(size: 12, weight: .medium, design: .monospaced))
                .tracking(0.24)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            Text(kindWord)
                .font(.system(size: 12, weight: .medium))
                .lineLimit(1)
        }
        .foregroundStyle(Palette.onNotchSignal)
        .padding(Theme.Space.s3)
        .frame(width: Self.tabWidth, alignment: .topLeading)
        .frame(maxHeight: .infinity, alignment: .topLeading)
        .background(Palette.notchSignal)
        .accessibilityElement(children: .combine)
    }

    /// The head (session, time, what Claude waits for) and the actions stay in view; between
    /// them, the context, the code and the question scroll when the card reaches `maxHeight`.
    @ViewBuilder
    private var content: some View {
        Group {
            switch request.kind {
            case .question:
                QuestionFlow(questions: request.questions, opensIn: request.opensIn, initial: previewQuestions,
                             maxHeight: contentMaxHeight, onAnswer: onAnswer, onOpen: onOpen) {
                    head
                } lead: {
                    lead
                }
                .id(request.id)
            case .permission:
                CappedStack(maxHeight: contentMaxHeight, spacing: 10) {
                    head
                    CappedScroll(spacing: 10) { lead }
                    permissionActions
                }
            case .notice:
                CappedStack(maxHeight: contentMaxHeight, spacing: 10) {
                    head
                    CappedScroll(spacing: 10) { lead }
                    if let prompt = request.editorPrompt {
                        editorPromptActions(prompt)
                    } else {
                        HStack {
                            Spacer(minLength: 0)
                            openButton(tr("Ouvrir dans \(request.opensIn)"))
                                .padding(.trailing, -6)
                        }
                    }
                }
            case .terminal:
                CappedStack(maxHeight: contentMaxHeight, spacing: 10) {
                    head
                    CappedScroll(spacing: 10) {
                        if let detail = request.terminal?.detail, !detail.isEmpty {
                            Text(detail)
                                .font(.system(size: 12))
                                .lineSpacing(2)
                                .foregroundStyle(Palette.notchInk2)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                        lead
                    }
                    terminalActions
                }
            }
        }
        .padding(.vertical, Self.contentPadding)
        .padding(.horizontal, 14)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private static let contentPadding: CGFloat = 14

    /// The card's limit, less its padding.
    private var contentMaxHeight: CGFloat? {
        maxHeight.map { $0 - 2 * Self.contentPadding }
    }

    /// The session, the time, the context button, and what Claude waits for.
    private var head: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                Text(title)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.notchInk)
                    .lineLimit(1)
                    .truncationMode(.tail)
                if request.fullAccess { FullAccessMark(inNotch: true) }
                Spacer(minLength: 0)
                if canShowContext {
                    RequestContextButton(isOpen: currentContext.isOpen, inNotch: true, action: toggleContext)
                        .padding(.vertical, -4)
                }
                Text(meta)
                    .font(.system(size: 12))
                    .monospacedDigit()
                    .foregroundStyle(Palette.notchInk2)
                    .lineLimit(1)
                    .fixedSize()
            }
            if request.kind != .question {
                Text(request.sentence)
                    .font(.system(size: 12))
                    .lineSpacing(2)
                    .foregroundStyle(Palette.notchInk2)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// What Claude wrote before (once asked for), and the command, file or URL.
    @ViewBuilder
    private var lead: some View {
        if currentContext.isOpen {
            RequestContextBox(state: currentContext, inNotch: true)
        }
        if let detail = request.detail, !detail.isEmpty {
            CodeBlock(text: detail, isCommand: request.tool == "Bash")
        }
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

    private var title: String { Self.title(of: request) }

    /// The session's title, else its workspace's name.
    static func title(of request: RequestView) -> String {
        if let session = request.session, !session.isEmpty { return session }
        return request.project
    }

    /// « sous-agent · il y a 4 min ».
    private var meta: String {
        var parts: [String] = []
        if request.fromSubagent { parts.append(tr("sous-agent")) }
        parts.append(timeAgo(nowMs: now, atMs: request.receivedAt))
        return parts.joined(separator: " · ")
    }

    private var kindWord: String { Self.kindWord(of: request) }

    /// A permission Claude Code shows in the editor is one, though Mirador cannot give it.
    static func kindWord(of request: RequestView) -> String {
        switch request.kind {
        case .permission: tr("Autorisation")
        case .question: tr("Question")
        case .notice: request.editorPrompt == nil ? tr("Notification") : tr("Autorisation")
        case .terminal: tr("Terminal")
        }
    }

    private var accessibilityTitle: String {
        "\(kindWord), \(request.label)"
    }

    /// Autoriser, Toujours, Refuser, and the way to the editor at the right; the link goes
    /// below them when the card is too narrow.
    private var permissionActions: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Theme.Space.s2) {
                decisionButtons
                Spacer(minLength: 0)
                openButton(tr("Ouvrir dans \(request.opensIn)"))
                    .padding(.trailing, -6)
            }
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                HStack(spacing: Theme.Space.s2) { decisionButtons }
                openButton(tr("Ouvrir dans \(request.opensIn)"))
                    .padding(.leading, -6)
            }
        }
    }

    /// A permission waiting in the editor: no Autoriser nor Refuser, Mirador cannot give it.
    /// The core's words (« Autorisation à donner dans Cursor. ») where the decisions would be,
    /// and the way to the editor as the card's one filled button; below them when too narrow.
    private func editorPromptActions(_ prompt: String) -> some View {
        let words = Text(prompt)
            .font(.system(size: 12))
            .foregroundStyle(Palette.notchInk2)
            .fixedSize(horizontal: false, vertical: true)
        let open = Button(tr("Ouvrir dans \(request.opensIn)"), action: onOpen)
            .buttonStyle(.notch(.primary, size: .md))
            .fixedSize()
        return ViewThatFits(in: .horizontal) {
            HStack(spacing: Theme.Space.s3) {
                words.lineLimit(1)
                Spacer(minLength: 0)
                open
            }
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                words
                open
            }
        }
    }

    @ViewBuilder
    private var decisionButtons: some View {
        let rule = request.rules.first
        Button(tr("Autoriser"), action: onAllow)
            .buttonStyle(.notch(.primary, size: .md))
        Button(tr("Toujours")) { onAlways(0) }
            .buttonStyle(.notch(.secondary, size: .md))
            .disabled(rule == nil)
            .help(rule ?? "")
            .accessibilityHint(rule ?? "")
        Button(tr("Refuser"), action: onDeny)
            .buttonStyle(.notch(.deny, size: .md))
    }

    /// A terminal's screen: its buttons (the first one filled), and the way to the chat at the
    /// right; the link goes below them when the card is too
    /// narrow. A screen answered in a terminal only has the link.
    private var terminalActions: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Theme.Space.s2) {
                terminalButtons
                Spacer(minLength: 0)
                openButton(tr("Ouvrir dans \(request.opensIn)"))
                    .padding(.trailing, -6)
            }
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                HStack(spacing: Theme.Space.s2) { terminalButtons }
                openButton(tr("Ouvrir dans \(request.opensIn)"))
                    .padding(.leading, -6)
            }
        }
    }

    @ViewBuilder
    private var terminalButtons: some View {
        let actions = request.terminal?.actions ?? []
        ForEach(Array(actions.enumerated()), id: \.offset) { index, title in
            // The first is the main one, the others say no (« Refuser »), as in the chat.
            Button(title) { onTerminal(index) }
                .buttonStyle(.notch(index == 0 ? .primary : .deny, size: .md))
                .fixedSize()
        }
    }

    private func openButton(_ title: String) -> some View {
        Button(title, action: onOpen)
            .buttonStyle(.notch(.quiet))
            .fixedSize()
    }
}

/// The command, file or URL of a request, as is, sunk in the card. Never cut: it is what the
/// user authorizes, so a long command wraps, and past six lines the block scrolls.
private struct CodeBlock: View {
    let text: String
    /// A shell command: « $ » before it.
    var isCommand = false

    private static let maxVisibleLines = 6
    /// SF Mono 12 in the notch card: about 48 characters per line, 18 pt per line.
    private static let charactersPerLine = 48
    private static let lineHeight: CGFloat = 18

    private var estimatedLines: Int {
        text.split(separator: "\n", omittingEmptySubsequences: false)
            .map { max(1, Int((Double($0.count) / Double(Self.charactersPerLine)).rounded(.up))) }
            .reduce(0, +)
    }

    private var code: some View {
        (isCommand ? Text("$ ").foregroundStyle(Palette.notchInk2) + Text(text) : Text(text))
            .font(.code)
            .lineSpacing(4)
            .foregroundStyle(Palette.notchInk)
            .textSelection(.enabled)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    var body: some View {
        Group {
            if estimatedLines <= Self.maxVisibleLines {
                code
            } else {
                ScrollView(.vertical) { code }
                    .scrollIndicators(.visible)
                    .frame(height: CGFloat(Self.maxVisibleLines) * Self.lineHeight)
            }
        }
        .padding(.vertical, Theme.Space.s2)
        .padding(.horizontal, 10)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Palette.notchSunken)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(Palette.notchLine, lineWidth: 1)
        )
    }
}

/// Answers the questions of a request. One question: a single choice answers on click, a multiple
/// choice ticks options, then « Envoyer ». Several: a tab per question (its short title, a check
/// once answered); an answer is recorded, then the next question without one shows, and nothing
/// leaves before « Envoyer les réponses ». The options are numbered to be told apart; only a
/// click answers. Each option shows its description; when some have a preview, the one under the
/// pointer shows below the list; « Autre réponse » opens a field for a free answer, as in Claude
/// Code.
private struct QuestionFlow<Head: View, Lead: View>: View {
    /// « Cursor », « Kiro »: where the session runs.
    let opensIn: String
    /// The card's limit (the notch's queue): the question scrolls between the head and the actions.
    let maxHeight: CGFloat?
    let onAnswer: ([String: String]) -> Void
    let onOpen: () -> Void
    /// The card's head, kept in view above the tabs.
    let head: Head
    /// The context and the code, which scroll with the question.
    let lead: Lead

    @State private var flow: QuestionFlowState
    @State private var isSent = false
    /// The option under the pointer: its preview is the one shown.
    @State private var focusedOption: String?
    @State private var isWritingOther: Bool
    @FocusState private var isOtherFocused: Bool
    @Environment(\.drawsFieldsAsText) private var drawsFieldsAsText

    /// `initial`: previews, some questions already answered.
    init(questions: [QuestionView], opensIn: String, initial: QuestionFlowState? = nil, maxHeight: CGFloat? = nil,
         onAnswer: @escaping ([String: String]) -> Void, onOpen: @escaping () -> Void,
         @ViewBuilder head: () -> Head, @ViewBuilder lead: () -> Lead) {
        self.opensIn = opensIn
        self.maxHeight = maxHeight
        self.onAnswer = onAnswer
        self.onOpen = onOpen
        self.head = head()
        self.lead = lead()
        let flow = initial ?? QuestionFlowState(questions: questions)
        _flow = State(initialValue: flow)
        _isWritingOther = State(initialValue: !flow.shown.other.isEmpty)
    }

    var body: some View {
        CappedStack(maxHeight: maxHeight, spacing: 10) {
            VStack(alignment: .leading, spacing: 10) {
                head
                if flow.hasTabs, flow.current != nil {
                    SegmentedControl(
                        label: tr("Questions"),
                        options: flow.questions.indices.map { ($0, flow.title(of: $0)) },
                        selection: flow.index,
                        checked: Set(flow.questions.indices.filter(flow.isAnswered)),
                        inNotch: true
                    ) { flow.show($0) }
                    .disabled(isSent)
                }
            }

            CappedScroll(spacing: 10) {
                lead
                if let question = flow.current {
                    questionBody(of: question)
                        .disabled(isSent)
                }
            }

            Group {
                if let question = flow.current {
                    actions(of: question)
                } else {
                    HStack {
                        Spacer(minLength: 0)
                        openButton
                            .padding(.trailing, -6)
                    }
                }
            }
            .disabled(isSent)
        }
        .onChange(of: flow.index) {
            focusedOption = nil
            isWritingOther = !flow.shown.other.isEmpty
        }
    }

    /// The question, its options, « Autre réponse » and the preview of the option under the pointer.
    @ViewBuilder
    private func questionBody(of question: QuestionView) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
            Text(question.question)
                .font(.system(size: 13))
                .lineSpacing(2)
                .foregroundStyle(Palette.notchInk)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if !flow.hasTabs, let header = question.header, !header.isEmpty {
                Text(header)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.notchInk2)
                    .lineLimit(1)
                    .fixedSize()
            }
        }

        VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(question.options.enumerated()), id: \.offset) { position, option in
                let isSelected = question.multiSelect
                    ? flow.shown.options.contains(option)
                    : flow.chosenOption == option
                let isFocused = question.hasPreviews && previewed(in: question)?.label == option
                Button { choose(option, in: question) } label: {
                    OptionLabel(number: position + 1, text: option,
                                description: question.detail(of: option)?.description,
                                isSelected: isSelected, showsBox: question.multiSelect)
                }
                .buttonStyle(NotchOptionStyle(isSelected: isSelected || isFocused))
                .onHover { if $0 { focusedOption = option } }
                .accessibilityAddTraits(isSelected ? .isSelected : [])
            }
            otherRow(of: question)
        }

        if question.hasPreviews {
            NotchPreviewBox(option: previewed(in: question))
        }
    }

    /// The confirm button of a multiple choice, « Envoyer les réponses » with several questions,
    /// and the way to the editor at the right (below them when the card is too narrow).
    @ViewBuilder
    private func actions(of question: QuestionView) -> some View {
        let showsConfirm = question.multiSelect
        if showsConfirm || flow.hasTabs {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Theme.Space.s2) {
                    actionButtons(of: question)
                    Spacer(minLength: 0)
                    openButton
                        .padding(.trailing, -6)
                }
                VStack(alignment: .leading, spacing: Theme.Space.s2) {
                    HStack(spacing: Theme.Space.s2) { actionButtons(of: question) }
                    openButton
                        .padding(.leading, -6)
                }
            }
        } else {
            HStack {
                Spacer(minLength: 0)
                openButton
                    .padding(.trailing, -6)
            }
        }
    }

    @ViewBuilder
    private func actionButtons(of question: QuestionView) -> some View {
        if question.multiSelect {
            Button(confirmTitle) { confirm() }
                .buttonStyle(.notch(flow.hasTabs ? .secondary : .primary, size: .md))
                .disabled(flow.shown.text(in: question) == nil)
        }
        if flow.hasTabs {
            Button(tr("Envoyer les réponses")) { sendAll() }
                .buttonStyle(.notch(.primary, size: .md))
                .disabled(!flow.isComplete)
        }
    }

    private var openButton: some View {
        Button(tr("Répondre dans \(opensIn)"), action: onOpen)
            .buttonStyle(.notch(.quiet))
            .fixedSize()
    }

    /// One question: « Envoyer ». Several: « Suivant » while another waits, else « Valider ».
    private var confirmTitle: String {
        if !flow.hasTabs { return tr("Envoyer") }
        return flow.othersWait ? tr("Suivant") : tr("Valider")
    }

    /// The last row: a free answer. A click turns it into a field; ↩ records it (one choice) or
    /// the text joins the ticked options (several).
    private func otherRow(of question: QuestionView) -> some View {
        let shape = RoundedRectangle(cornerRadius: 8, style: .continuous)
        let hasOther = !flow.shown.trimmedOther.isEmpty
        return HStack(alignment: .firstTextBaseline, spacing: 10) {
            if question.multiSelect {
                Image(systemName: hasOther ? "checkmark.square.fill" : "square")
                    .font(.system(size: 13))
                    .foregroundStyle(hasOther ? Palette.notchInk : Palette.notchInk2)
                    .frame(minWidth: 18)
                    .accessibilityHidden(true)
            } else {
                OptionNumber(number: question.options.count + 1)
            }
            if isWritingOther {
                otherField(of: question)
                if !question.multiSelect {
                    Button(confirmTitle) { confirm() }
                        .buttonStyle(.notch(flow.hasTabs ? .secondary : .primary))
                        .disabled(!hasOther)
                        .fixedSize()
                }
            } else {
                Text(tr("Autre réponse"))
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.notchInk2)
                Spacer(minLength: 0)
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .frame(maxWidth: .infinity, minHeight: 34, alignment: .leading)
        .background(shape.fill(isWritingOther ? Palette.notchFillHover : Palette.notchHover))
        .contentShape(shape)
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
                .foregroundStyle(text.isEmpty ? Palette.notchInk2 : Palette.notchInk)
                .frame(maxWidth: .infinity, alignment: .leading)
        } else {
            TextField(tr("Réponse libre"), text: Binding(get: { flow.shown.other }, set: { flow.setOther($0) }),
                      prompt: Text(tr("Réponse libre")).foregroundStyle(Palette.notchInk2), axis: .vertical)
                .textFieldStyle(.plain)
                .font(.system(size: 13))
                .foregroundStyle(Palette.notchInk)
                .lineLimit(1 ... 4)
                .focused($isOtherFocused)
                .onSubmit { confirm() }
                .frame(maxWidth: .infinity, alignment: .leading)
        }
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

/// The number of an option, in a small ruled box.
private struct OptionNumber: View {
    let number: Int

    var body: some View {
        Text("\(number)")
            .font(.system(size: 11, design: .monospaced))
            .foregroundStyle(Palette.notchInk2)
            .frame(minWidth: 18, minHeight: 18)
            .overlay(
                RoundedRectangle(cornerRadius: 4, style: .continuous)
                    .strokeBorder(Palette.notchLine, lineWidth: 1)
            )
            .accessibilityHidden(true)
    }
}

/// An option of a question: its number, its label and description, and a check when chosen (a
/// box for a multiple choice).
private struct OptionLabel: View {
    let number: Int
    let text: String
    var description: String?
    let isSelected: Bool
    let showsBox: Bool

    var body: some View {
        HStack(alignment: description == nil ? .center : .top, spacing: 10) {
            OptionNumber(number: number)
            VStack(alignment: .leading, spacing: 2) {
                Text(text)
                    .font(.system(size: 13))
                    .foregroundStyle(Palette.notchInk)
                if let description {
                    Text(description)
                        .font(.system(size: 12))
                        .lineSpacing(1)
                        .foregroundStyle(Palette.notchInk2)
                }
            }
            .multilineTextAlignment(.leading)
            .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if showsBox {
                Image(systemName: isSelected ? "checkmark.square.fill" : "square")
                    .font(.system(size: 13))
                    .foregroundStyle(isSelected ? Palette.notchInk : Palette.notchInk2)
                    .accessibilityHidden(true)
            } else if isSelected {
                // The option recorded, on a question that waits for « Envoyer les réponses ».
                Image(systemName: "checkmark")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(Palette.notchInk2)
                    .accessibilityHidden(true)
            }
        }
    }
}

/// The preview of an option (an ASCII mockup, a snippet), sunk like the code of a request:
/// lines kept whole (a smaller size, then a sideways scroll); past ten lines, it scrolls.
private struct NotchPreviewBox: View {
    let option: QuestionOptionView?

    private static let maxVisibleLines = 10
    private static let lineHeight: CGFloat = 15

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(option.map { tr("Aperçu · \($0.label)") } ?? tr("Aperçu"))
                .font(.system(size: 11))
                .foregroundStyle(Palette.notchInk2)
                .lineLimit(1)
            if let preview = option?.preview {
                let lines = preview.split(separator: "\n", omittingEmptySubsequences: false).count
                if lines > Self.maxVisibleLines {
                    ScrollView([.vertical, .horizontal]) { previewText(preview, size: 10) }
                        .frame(height: CGFloat(Self.maxVisibleLines) * Self.lineHeight)
                } else {
                    ViewThatFits(in: .horizontal) {
                        previewText(preview, size: 11)
                        previewText(preview, size: 10)
                        ScrollView(.horizontal) { previewText(preview, size: 10) }
                    }
                }
            } else {
                Text(tr("Pas d’aperçu pour cette réponse."))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.notchInk2)
            }
        }
        .padding(.vertical, Theme.Space.s2)
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .fill(Palette.notchSunken)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(Palette.notchLine, lineWidth: 1)
        )
    }

    private func previewText(_ preview: String, size: CGFloat) -> some View {
        Text(preview)
            .font(.system(size: size, design: .monospaced))
            .lineSpacing(2)
            .foregroundStyle(Palette.notchInk)
            .fixedSize()
            .textSelection(.enabled)
    }
}

/// The row of an option (`.mi-notch-fill`, 34 pt): a light fill, lighter on hover or chosen.
private struct NotchOptionStyle: ButtonStyle {
    let isSelected: Bool

    func makeBody(configuration: Configuration) -> some View {
        NotchOption(configuration: configuration, isSelected: isSelected)
    }

    private struct NotchOption: View {
        let configuration: ButtonStyleConfiguration
        let isSelected: Bool
        @Environment(\.isEnabled) private var isEnabled
        @State private var isHovered = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: 8, style: .continuous)
            configuration.label
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .frame(maxWidth: .infinity, minHeight: 34, alignment: .leading)
                .background(shape.fill(fill))
                .contentShape(shape)
                .opacity(isEnabled ? 1 : 0.4)
                .scaleEffect(configuration.isPressed && isEnabled ? 0.99 : 1)
                .animation(.easeOut(duration: 0.12), value: isHovered)
                .onHover { isHovered = $0 }
        }

        private var fill: Color {
            if isSelected { return Palette.notchFillHover }
            return isHovered && isEnabled ? Palette.notchFillHover : Palette.notchHover
        }
    }
}

/// Lays its children out in rows, wrapping to the next row when one is full (`.mi-row`).
struct FlowLayout: Layout {
    var spacing: CGFloat = Theme.Space.s2
    var lineSpacing: CGFloat = Theme.Space.s2

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(subviews, width: proposal.width ?? .infinity)
        let width = rows.map(\.width).max() ?? 0
        let height = rows.map(\.height).reduce(0, +) + lineSpacing * CGFloat(max(rows.count - 1, 0))
        return CGSize(width: proposal.width.map { min($0, width) } ?? width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for row in arrange(subviews, width: bounds.width) {
            var x = bounds.minX
            for (index, size) in zip(row.indices, row.sizes) {
                subviews[index].place(
                    at: CGPoint(x: x, y: y + (row.height - size.height) / 2),
                    proposal: ProposedViewSize(size)
                )
                x += size.width + spacing
            }
            y += row.height + lineSpacing
        }
    }

    private struct Row {
        var indices: [Int] = []
        var sizes: [CGSize] = []
        var width: CGFloat = 0
        var height: CGFloat = 0
    }

    private func arrange(_ subviews: Subviews, width maxWidth: CGFloat) -> [Row] {
        var rows: [Row] = []
        var row = Row()
        for index in subviews.indices {
            var size = subviews[index].sizeThatFits(.unspecified)
            size.width = min(size.width, maxWidth)
            let needed = row.indices.isEmpty ? size.width : row.width + spacing + size.width
            if needed > maxWidth, !row.indices.isEmpty {
                rows.append(row)
                row = Row()
            }
            row.width = row.indices.isEmpty ? size.width : row.width + spacing + size.width
            row.height = max(row.height, size.height)
            row.indices.append(index)
            row.sizes.append(size)
        }
        if !row.indices.isEmpty { rows.append(row) }
        return rows
    }
}
