import MiradorCore
import SwiftUI

// « À relire »: the finished tasks on the left; the chosen one on the right, with what was
// asked, what the agent says it did, the checks with their real result, then each file's
// changes. The core reads and words everything (`review_sheet`, `checks`); this file lays it out.

/// The page with its model.
struct ReviewScreen: View {
    let model: any ReviewModel & PublishModel
    let now: Int64
    /// Whether the conversation can take a message from Mirador.
    var takesMessages: (String) -> Bool = { _ in false }
    /// The comments as a draft in the chat: the user reads it again and sends it.
    var onWriteMessage: ([ReviewCommentView], SessionView, _ request: String?) -> Void = { _, _, _ in }
    /// The message asking for the text to publish, as a draft in the chat, for a session Mirador
    /// does not run.
    var onAskText: (_ message: String, SessionView) -> Void = { _, _ in }
    var onOpenConversation: (String) -> Void = { _ in }

    /// Between two readings of the copy, then of its pull request (every fourth).
    private static let readInterval: Duration = .seconds(15)

    var body: some View {
        let sessions = model.sessionsToReview
        let selected = sessions.first { $0.sessionId == model.review.selected } ?? sessions.first
        let key = selected.map {
            ReviewKey(sessionId: $0.sessionId, scope: model.review.scope(of: $0), lastActivityAt: $0.lastActivityAt)
        }
        ReviewPage(
            sessions: sessions,
            summaries: model.review.summaries,
            selected: selected,
            sheet: model.review.shown?.sessionId == key?.sessionId && model.review.shown?.scope == key?.scope
                ? model.review.sheet : nil,
            error: model.review.error,
            scope: key?.scope ?? .lastRequest,
            publishing: selected.flatMap { model.review.publishing[$0.sessionId] },
            notes: selected.flatMap { model.review.notes[$0.sessionId] } ?? [],
            now: now,
            takesMessages: selected.map { takesMessages($0.sessionId) } ?? false,
            onSelect: { model.review.selected = $0 },
            onScope: { model.review.scope = $0 },
            onNotes: { notes in
                if let selected { model.review.notes[selected.sessionId] = notes.isEmpty ? nil : notes }
            },
            onMarkRead: {
                guard let selected else { return }
                model.review.selected = next(after: selected, in: sessions)
                model.markSessionRead(selected.sessionId)
            },
            onWriteMessage: {
                guard let selected, let notes = model.review.notes[selected.sessionId] else { return }
                let request = model.review.sheet?.firstRequest ?? model.review.sheet?.request
                onWriteMessage(notes.map(\.comment), selected, request)
                // They are in the composer now.
                model.review.notes[selected.sessionId] = nil
            },
            onOpenConversation: { if let selected { onOpenConversation(selected.sessionId) } },
            publishActions: selected.map(publishActions) ?? PublishActions()
        )
        .environment(\.fileOpener, selected.flatMap(fileOpener))
        // The task being read stays, whatever arrives above it in the list.
        .onChange(of: selected?.sessionId, initial: true) { _, id in
            if model.review.selected != id { model.review.selected = id }
        }
        .task(id: key) {
            guard let key, let selected else { return }
            await model.readReview(key)
            model.receivePublishText(selected)
        }
        // Another scope changes nothing here.
        .task(id: selected.map { "\($0.sessionId) \($0.lastActivityAt) \($0.inCopy)" }) {
            guard let selected, selected.inCopy else { return }
            var round = 0
            while !Task.isCancelled {
                await model.readPublication(selected.sessionId)
                model.receivePublishText(selected)
                if round % 4 == 0 { await model.readCopyPullRequest(selected.sessionId) }
                round += 1
                try? await Task.sleep(for: Self.readInterval)
            }
        }
        .task(id: sessions.map { "\($0.sessionId) \($0.lastActivityAt)" }) { await model.readReviewSummaries(sessions) }
    }

    private func fileOpener(for session: SessionView) -> FileOpener? {
        guard let editor = model.review.sheet?.editor, !editor.isEmpty else { return nil }
        return FileOpener(editor: editor) { file, line in model.openFile(file.path, at: line, of: session.sessionId) }
    }

    private func publishActions(for session: SessionView) -> PublishActions {
        let id = session.sessionId
        return PublishActions(
            edit: { model.review.publishing[id]?.draft = $0 },
            publish: { choice in Task { await model.publish(choice, for: id) } },
            cancel: { model.cancelPublish(id) },
            askText: session.readOnly ? nil : {
                guard let base = model.review.publishing[id]?.copy?.base else { return }
                if session.hosted {
                    Task { await model.askPublishText(session, base: base) }
                } else {
                    onAskText(publishTextRequest(base: base), session)
                }
            },
            openConversation: { onOpenConversation(id) },
            merge: { merge in Task { await model.mergeCopyPullRequest(merge, for: id) } },
            removeCopy: { Task { await model.removeMergedCopy(id, stopping: session.hosted) } })
    }

    private func next(after session: SessionView, in sessions: [SessionView]) -> String? {
        guard let index = sessions.firstIndex(where: { $0.sessionId == session.sessionId }) else { return nil }
        return sessions.indices.contains(index + 1) ? sessions[index + 1].sessionId : nil
    }
}

struct ReviewPage: View {
    let sessions: [SessionView]
    let summaries: [String: ReviewSummaryView]
    let selected: SessionView?
    /// nil while it is being read.
    let sheet: ReviewSheetView?
    var error: String?
    var scope: ReviewScope = .lastRequest
    /// The copy the task was done in, on its way to GitHub; nil for the others.
    var publishing: CopyPublishing?
    var notes: [ReviewNote] = []
    /// Milliseconds since 1970, for « il y a 5 min ».
    let now: Int64
    /// The comment being written when the page opens (the previews).
    var draft: ReviewNote?
    var takesMessages = true
    /// Whether the page opens narrow, before it is measured (the previews are not).
    var startsNarrow = false
    var onSelect: (String) -> Void = { _ in }
    var onScope: (ReviewScope) -> Void = { _ in }
    var onNotes: ([ReviewNote]) -> Void = { _ in }
    var onMarkRead: () -> Void = {}
    var onWriteMessage: () -> Void = {}
    var onOpenConversation: () -> Void = {}
    var publishActions = PublishActions()

    private static let listWidth: CGFloat = 264
    /// Under this, the list and the task do not fit side by side: a menu replaces the list.
    private static let narrowWidth: CGFloat = 760

    @State private var measuredNarrow: Bool?

    private var isNarrow: Bool { measuredNarrow ?? startsNarrow }

    var body: some View {
        if sessions.isEmpty {
            WindowPage { EmptyView() } content: { emptyPanel }
        } else {
            // One layout or the other around the same views: a comment being written stays when the
            // window changes size.
            columns {
                if isNarrow {
                    taskMenu
                } else {
                    ScrollView { list }
                        .scrollContentBackground(.hidden)
                        .frame(width: Self.listWidth)
                    separator
                }
                ScrollViewReader { reader in
                    ScrollView {
                        detail { withAnimation(.easeOut(duration: 0.25)) { reader.scrollTo(Self.publishId, anchor: .top) } }
                    }
                    .scrollContentBackground(.hidden)
                }
                // Another task is read from its start.
                .id(selected?.sessionId)
                .safeAreaInset(edge: .bottom, spacing: 0) { notesBar }
            }
            .frame(maxWidth: .infinity)
            .onGeometryChange(for: Bool.self) { $0.size.width < Self.narrowWidth } action: { measuredNarrow = $0 }
        }
    }

    private func columns(@ViewBuilder _ content: () -> some View) -> some View {
        let layout = isNarrow
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(alignment: .top, spacing: 0))
        return layout { content() }
    }

    private var separator: some View {
        Rectangle().fill(Palette.line).frame(width: 1)
    }

    /// The page without its scroll views, for the previews.
    @ViewBuilder
    var pageBody: some View {
        if sessions.isEmpty {
            WindowPage { EmptyView() } content: { emptyPanel }.pageBody
        } else {
            columns {
                if isNarrow {
                    taskMenu
                } else {
                    list.frame(width: Self.listWidth)
                    separator
                }
                VStack(spacing: 0) {
                    detail {}
                    notesBar
                }
            }
        }
    }

    private var emptyPanel: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(tr("Rien à relire"))
                .font(.bodyText)
                .foregroundStyle(Palette.ink)
            Text(tr("Les tâches terminées arrivent ici : la demande, le compte rendu, les vérifications et les fichiers modifiés."))
                .font(.calloutText)
                .foregroundStyle(Palette.ink3)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(Theme.Space.s4)
        .frame(maxWidth: .infinity, alignment: .leading)
        .controlPanel()
    }

    private var list: some View {
        VStack(spacing: 2) {
            ForEach(sessions, id: \.sessionId) { session in
                ReviewListRow(
                    session: session,
                    summary: summaries[session.sessionId],
                    now: now,
                    isSelected: session.sessionId == selected?.sessionId,
                    onSelect: { onSelect(session.sessionId) })
            }
        }
        .padding(.horizontal, Theme.Space.s3)
        .padding(.vertical, Theme.Space.s2)
    }

    /// The list as a menu, in a narrow window. One task needs none.
    @ViewBuilder
    private var taskMenu: some View {
        if sessions.count > 1, let index = sessions.firstIndex(where: { $0.sessionId == selected?.sessionId }) {
            Menu {
                ForEach(sessions, id: \.sessionId) { session in
                    Toggle(isOn: Binding(
                        get: { session.sessionId == selected?.sessionId }, set: { _ in onSelect(session.sessionId) })
                    ) {
                        Text(session.label)
                        Text([timeAgo(nowMs: now, atMs: session.lastActivityAt), summaries[session.sessionId]?.filesLabel]
                            .compactMap { $0 }
                            .joined(separator: " · "))
                    }
                }
            } label: {
                HStack(spacing: 6) {
                    Text(tr("Tâche \(index + 1) sur \(sessions.count)"))
                        .foregroundStyle(Palette.ink)
                    Image(systemName: "chevron.down")
                        .font(.system(size: 9, weight: .semibold))
                        .foregroundStyle(Palette.ink2)
                }
            }
            .menuStyle(.button)
            .buttonStyle(.window(.secondary, size: .sm))
            .menuIndicator(.hidden)
            .fixedSize()
            .padding(.horizontal, Theme.Space.s6)
            .padding(.vertical, Theme.Space.s2)
        }
    }

    private static let publishId = "publish"

    /// Known at once for a copy: a button that comes late may wrap the title, and move all that is
    /// under it.
    private var canPublish: Bool {
        publishing.map { $0.copy != nil } ?? (selected?.inCopy == true)
    }

    /// `onPublish`: goes down to « Publier », under the files.
    @ViewBuilder
    private func detail(onPublish: @escaping () -> Void) -> some View {
        if let selected {
            VStack(alignment: .leading, spacing: Theme.Space.s6) {
                ReviewHeader(
                    session: selected, now: now, onOpenConversation: onOpenConversation,
                    onPublish: canPublish ? onPublish : nil, onMarkRead: onMarkRead)
                if let sheet {
                    ReviewSheetBody(
                        sheet: sheet, scope: scope, isInCopy: selected.inCopy, notes: notes, draft: draft,
                        onScope: onScope, onNotes: onNotes)
                } else {
                    Text(error ?? tr("Lecture de la conversation…"))
                        .font(.bodyText)
                        .foregroundStyle(Palette.ink3)
                }
                if let publishing {
                    PublishSection(state: publishing, isHosted: selected.hosted, actions: publishActions)
                        .id(Self.publishId)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.top, Theme.Space.s2)
            .padding(.horizontal, Theme.Space.s6)
            .padding(.bottom, 28)
        }
    }

    /// The comments waiting, and the message they make: the chat opens with it, nothing is sent.
    @ViewBuilder
    private var notesBar: some View {
        if !notes.isEmpty {
            HStack(spacing: Theme.Space.s3) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(tr(notes.count, one: "\(notes.count) commentaire", other: "\(notes.count) commentaires"))
                        .font(.bodyText)
                        .foregroundStyle(Palette.ink)
                    Text(takesMessages
                        ? tr("Réunis en un message dans la conversation, que tu relis et envoies.")
                        : tr("Cette conversation ne reçoit pas de message : il s’ouvrira dans une nouvelle, sans être envoyé."))
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink3)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer(minLength: Theme.Space.s2)
                if let selected {
                    ReviewIssueButton(notes: notes, session: selected, request: sheet?.firstRequest ?? sheet?.request)
                }
                Button(tr("Préparer le message"), action: onWriteMessage)
                    .buttonStyle(.window(.accent, size: .sm))
                    .fixedSize()
            }
            .padding(.horizontal, Theme.Space.s4)
            .padding(.vertical, 10)
            .windowOverlay(radius: Theme.Radius.lg)
            .padding(.horizontal, Theme.Space.s6)
            .padding(.vertical, Theme.Space.s3)
        }
    }
}

/// « Créer une issue » with the comments, for a task to take up later; nothing without a Linear
/// key.
private struct ReviewIssueButton: View {
    let notes: [ReviewNote]
    let session: SessionView
    let request: String?

    @Environment(\.writeLinearIssue) private var writeIssue

    var body: some View {
        if let writeIssue {
            Button(tr("Créer une issue")) {
                let draft = linearDraftFromReview(
                    comments: notes.map(\.comment), session: session.label, request: request)
                writeIssue(LinearNewIssueSeed(draft, workspaceId: session.workspaceId))
            }
            .buttonStyle(.window(.secondary, size: .sm))
            .fixedSize()
            .help(tr("Réunir les commentaires dans une issue Linear, à relire avant de la créer. Ils restent ici."))
        }
    }
}

// MARK: - List

private struct ReviewListRow: View {
    let session: SessionView
    /// nil until it is read.
    let summary: ReviewSummaryView?
    let now: Int64
    let isSelected: Bool
    let onSelect: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: onSelect) {
            VStack(alignment: .leading, spacing: 3) {
                Text(session.label)
                    .font(.bodyText)
                    .foregroundStyle(Palette.ink)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                Text(timeAgo(nowMs: now, atMs: session.lastActivityAt))
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink3)
                if let summary {
                    HStack(spacing: 6) {
                        Text(summary.filesLabel)
                            .font(.calloutText)
                            .foregroundStyle(Palette.ink2)
                            .lineLimit(1)
                        DiffCounts(added: summary.added, removed: summary.removed)
                        Spacer(minLength: 0)
                        if let checks = summary.checks, let label = summary.checksLabel {
                            CheckGlyph(result: checks)
                                .help(tr("Vérifications : \(label)"))
                                .accessibilityLabel(tr("Vérifications : \(label)"))
                        }
                    }
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, Theme.Space.s2)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                RoundedRectangle(cornerRadius: Theme.Radius.md, style: .continuous)
                    .fill(isSelected ? Palette.controlFillHover : isHovered ? Palette.hover : .clear)
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

/// A check's result as a shape: the words say it too, next to it or on hover.
private struct CheckGlyph: View {
    let result: CheckResult

    var body: some View {
        let (symbol, ink): (String, Color) = switch result {
        case .passed: ("checkmark", Palette.done)
        case .failed: ("xmark", Palette.danger)
        case .unknown: ("questionmark", Palette.ink3)
        }
        Image(systemName: symbol)
            .font(.system(size: 11, weight: .semibold))
            .foregroundStyle(ink)
            .frame(width: 14)
    }
}

// MARK: - Task

private struct ReviewHeader: View {
    let session: SessionView
    let now: Int64
    let onOpenConversation: () -> Void
    /// nil: the task was not done in a copy.
    var onPublish: (() -> Void)?
    let onMarkRead: () -> Void

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .top, spacing: Theme.Space.s4) {
                title
                    // Room for a few words a line: else the buttons go under the title.
                    .frame(minWidth: 260, idealWidth: 260, maxWidth: .infinity, alignment: .leading)
                buttons
            }
            VStack(alignment: .leading, spacing: Theme.Space.s3) {
                title
                buttons
            }
        }
    }

    private var title: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(session.label)
                .font(.system(size: 17, weight: .semibold))
                .foregroundStyle(Palette.ink)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
            Text([session.folder, timeAgo(nowMs: now, atMs: session.lastActivityAt)].joined(separator: " · "))
                .font(.calloutText)
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .truncationMode(.middle)
        }
    }

    private var buttons: some View {
        HStack(spacing: Theme.Space.s2) {
            Button(tr("Ouvrir la conversation"), action: onOpenConversation)
                .buttonStyle(.window(.secondary, size: .sm))
            if let onPublish {
                Button(tr("Publier"), action: onPublish)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .help(tr("Aller au commit et à la pull request, sous les fichiers"))
            }
            if session.state == .review {
                Button(tr("Marquer comme relu"), action: onMarkRead)
                    .buttonStyle(.window(.accent, size: .sm))
            }
        }
        .fixedSize()
    }
}

private struct ReviewSheetBody: View {
    let sheet: ReviewSheetView
    let scope: ReviewScope
    /// Its changes can be read from git.
    var isInCopy = false
    let notes: [ReviewNote]
    let draft: ReviewNote?
    let onScope: (ReviewScope) -> Void
    let onNotes: ([ReviewNote]) -> Void

    @State private var showsOlderChecks = false

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s6) {
            if scopes.count > 1 {
                SegmentedControl(
                    label: tr("Étendue de la relecture"), options: scopes, selection: scope, onSelect: onScope)
            }
            request
            report
            checks
            files
            ForEach(sheet.notes, id: \.self) { HelpText($0) }
        }
    }

    /// The copy's whole work first: what would be published.
    private var scopes: [(value: ReviewScope, title: String)] {
        var scopes: [(value: ReviewScope, title: String)] = [(.lastRequest, tr("Dernière demande"))]
        if sheet.firstRequest != nil { scopes.append((.conversation, tr("Toute la conversation"))) }
        if isInCopy { scopes.insert((.copy, tr("Toute la copie")), at: 0) }
        return scopes
    }

    @ViewBuilder
    private var request: some View {
        if let request = sheet.request {
            ControlSection(title: tr("Demande")) {
                VStack(alignment: .leading, spacing: 0) {
                    FoldingText(text: request, lines: 6)
                        .padding(Theme.Space.s4)
                    if let first = sheet.firstRequest {
                        ReviewRule()
                        VStack(alignment: .leading, spacing: 4) {
                            FieldLabel(tr("Au départ de la conversation"))
                            FoldingText(text: first, lines: 3, ink: Palette.ink2)
                        }
                        .padding(Theme.Space.s4)
                    }
                }
                .controlPanel()
            }
        }
    }

    @ViewBuilder
    private var report: some View {
        if sheet.report != nil {
            ControlSection(title: tr("Compte rendu")) {
                ReviewReport(sheet: sheet)
            }
        }
    }

    private var checks: some View {
        ControlSection(title: tr("Vérifications"), count: sheet.checks.isEmpty ? nil : sheet.checks.count) {
            VStack(alignment: .leading, spacing: 0) {
                if sheet.checks.isEmpty {
                    Text(tr("Aucun test, compilation ou analyse du code dans la conversation."))
                        .font(.bodyText)
                        .foregroundStyle(Palette.ink3)
                        .padding(Theme.Space.s4)
                }
                rows(sheet.checks)
                if !sheet.olderChecks.isEmpty {
                    if !sheet.checks.isEmpty { ReviewRule() }
                    FoldLine(
                        title: tr(
                            sheet.olderChecks.count,
                            one: "\(sheet.olderChecks.count) vérification plus ancienne, refaite depuis",
                            other: "\(sheet.olderChecks.count) vérifications plus anciennes, refaites depuis"),
                        isOpen: $showsOlderChecks)
                    if showsOlderChecks {
                        ReviewRule()
                        rows(sheet.olderChecks)
                    }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .controlPanel()
        }
    }

    private func rows(_ checks: [ReviewCheckView]) -> some View {
        ForEach(Array(checks.enumerated()), id: \.offset) { index, check in
            if index > 0 { ReviewRule() }
            ReviewCheckRow(check: check)
        }
    }

    private var files: some View {
        ControlSection(title: sheet.filesLabel) {
            DiffCounts(added: sheet.added, removed: sheet.removed)
        } content: {
            if !sheet.files.isEmpty {
                ReviewFileList(
                    files: sheet.files, isFromGit: scope == .copy, notes: notes, draft: draft, onNotes: onNotes)
            }
        }
    }
}

/// What the agent says it did and what is left: its closing lines when it wrote them, with its
/// whole message a click away; else that message.
private struct ReviewReport: View {
    let sheet: ReviewSheetView

    @State private var showsAll = false

    private var lines: [(label: String, text: String)] {
        [(tr("Fait"), sheet.done), (tr("À valider"), sheet.toCheck), (tr("Suite"), sheet.next)]
            .compactMap { label, text in text.map { (label, $0) } }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(lines.enumerated()), id: \.offset) { index, line in
                if index > 0 { ReviewRule() }
                HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s3) {
                    FieldLabel(line.label)
                        .frame(width: 70, alignment: .leading)
                    ChatMarkdownText(text: line.text)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.horizontal, Theme.Space.s4)
                .padding(.vertical, 10)
            }
            if !lines.isEmpty {
                ReviewRule()
                FoldLine(title: tr("Message complet"), isOpen: $showsAll)
            }
            if lines.isEmpty || showsAll, let report = sheet.report {
                if !lines.isEmpty { ReviewRule() }
                ChatMarkdownText(text: report)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(Theme.Space.s4)
            }
        }
        .controlPanel()
    }
}

private struct ReviewCheckRow: View {
    let check: ReviewCheckView

    /// « Tests · web · 17:52 ».
    private var context: String {
        [check.kindLabel, check.folder, check.time.isEmpty ? nil : check.time]
            .compactMap { $0 }
            .joined(separator: " · ")
    }

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            CheckGlyph(result: check.result)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(check.command)
                    .font(.code)
                    .foregroundStyle(Palette.ink)
                    .lineLimit(2)
                    .truncationMode(.middle)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                if let proof = check.proof {
                    Text(proof)
                        .font(.code)
                        .foregroundStyle(Palette.ink2)
                        .lineLimit(2)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if !check.notes.isEmpty {
                    Text(check.notes.joined(separator: " · "))
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink3)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: Theme.Space.s2)
            VStack(alignment: .trailing, spacing: 3) {
                Text(check.resultLabel)
                    .font(.calloutText)
                    .foregroundStyle(check.result == .failed ? Palette.danger : Palette.ink)
                Text(context)
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink3)
            }
            .lineLimit(1)
            .fixedSize()
        }
        .padding(.horizontal, Theme.Space.s4)
        .padding(.vertical, 10)
        .accessibilityElement(children: .combine)
    }
}

// MARK: - Files

/// The files, each opened on its changes. Short ones are open from the start.
private struct ReviewFileList: View {
    let files: [ReviewFileView]
    let isFromGit: Bool
    let notes: [ReviewNote]
    let onNotes: ([ReviewNote]) -> Void

    /// Files the user opened or closed; the others follow `opensAtFirst`.
    @State private var opened: [String: Bool] = [:]
    /// The comment being written.
    @State private var draft: ReviewNote?

    init(
        files: [ReviewFileView], isFromGit: Bool, notes: [ReviewNote], draft: ReviewNote?,
        onNotes: @escaping ([ReviewNote]) -> Void
    ) {
        self.files = files
        self.isFromGit = isFromGit
        self.notes = notes
        self.onNotes = onNotes
        _draft = State(initialValue: draft)
    }

    /// Lines shown at once when the sheet opens: past this, the files stay closed.
    private static let openLines = 160

    private var openAtFirst: Set<String> {
        var left = Self.openLines
        var open: Set<String> = []
        for file in files {
            left -= file.lines.count
            if left < 0 { break }
            open.insert(file.path)
        }
        return open
    }

    var body: some View {
        let first = openAtFirst
        LazyVStack(spacing: Theme.Space.s3) {
            ForEach(files, id: \.path) { file in
                ReviewFilePanel(
                    file: file,
                    isFromGit: isFromGit,
                    isOpen: opened[file.path] ?? first.contains(file.path),
                    notes: notes.filter { $0.file == file.name },
                    draft: draft?.file == file.name ? draft : nil,
                    onToggle: { opened[file.path] = !(opened[file.path] ?? first.contains(file.path)) },
                    onDraft: { draft = $0 },
                    onSave: save,
                    onDelete: { note in onNotes(notes.filter { $0.id != note.id }) })
            }
        }
    }

    private func save(_ note: ReviewNote) {
        draft = nil
        let text = note.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        var note = note
        note.text = text
        onNotes(notes.filter { $0.id != note.id } + [note])
    }
}

private struct ReviewFilePanel: View {
    let file: ReviewFileView
    /// Its changes are git's, not the conversation's.
    let isFromGit: Bool
    let isOpen: Bool
    let notes: [ReviewNote]
    let draft: ReviewNote?
    let onToggle: () -> Void
    let onDraft: (ReviewNote?) -> Void
    let onSave: (ReviewNote) -> Void
    let onDelete: (ReviewNote) -> Void

    @Environment(\.fileOpener) private var fileOpener

    /// The one of the files that are still there.
    private var opener: FileOpener? { file.isThere ? fileOpener : nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            header
            let onFile = notes.filter { $0.anchor == nil && $0.id != draft?.id }
            if !onFile.isEmpty || draft != nil && draft?.anchor == nil {
                ReviewRule()
                VStack(alignment: .leading, spacing: Theme.Space.s2) {
                    ForEach(onFile) { noteView($0) }
                    if let draft, draft.anchor == nil { editor(draft) }
                }
                .padding(Theme.Space.s3)
            }
            if isOpen {
                ReviewRule()
                if file.lines.isEmpty {
                    missingLines
                } else {
                    DiffBlock(lines: file.lines, comments: DiffComments(
                        under: { line in under(line) },
                        onComment: { onDraft(ReviewNote(file: file.name, anchor: .init($0), text: "")) },
                        onOpen: opener.map { opener in { opener.open(file, $0) } },
                        editor: opener?.editor))
                    if file.partial {
                        ReviewRule()
                        missingLines
                    }
                }
            }
        }
        .controlPanel(isFlat: true)
    }

    private var header: some View {
        HStack(spacing: Theme.Space.s2) {
            Button(action: onToggle) {
                HStack(spacing: Theme.Space.s2) {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(Palette.ink3)
                        .rotationEffect(.degrees(isOpen ? 90 : 0))
                        .frame(width: 14)
                        .accessibilityHidden(true)
                    Text(file.name)
                        .font(.code)
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                        .truncationMode(.head)
                    Text(file.label)
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink3)
                        .fixedSize()
                    Spacer(minLength: Theme.Space.s2)
                    if !isOpen, !notes.isEmpty {
                        Text(tr(notes.count, one: "\(notes.count) commentaire", other: "\(notes.count) commentaires"))
                            .font(.calloutText)
                            .foregroundStyle(Palette.ink2)
                            .fixedSize()
                    }
                    DiffCounts(added: file.added, removed: file.removed)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(file.path)
            .accessibilityValue(isOpen ? tr("Déplié") : tr("Replié"))
            Button(tr("Commenter")) { onDraft(ReviewNote(file: file.name, text: "")) }
                .buttonStyle(ChipButtonStyle(isOn: false))
                .help(tr("Commenter le fichier"))
            if let opener {
                ChatIconButton(
                    label: tr("Ouvrir dans \(opener.editor)"), systemImage: "arrow.up.forward.app"
                ) { opener.open(file) }
            }
        }
        .padding(.horizontal, Theme.Space.s3)
        .frame(minHeight: 40)
    }

    private var missingLines: some View {
        Text(isFromGit
            ? tr("Fichier trop long ou qui n’est pas du texte : tout n’est pas montré.")
            : tr("La conversation ne garde pas le détail de toutes les modifications de ce fichier."))
            .font(.calloutText)
            .foregroundStyle(Palette.ink3)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, Theme.Space.s4)
            .padding(.vertical, 10)
    }

    /// The comments of a line, and the one being written there.
    private func under(_ line: DiffLineView) -> AnyView? {
        let anchor = ReviewNote.Anchor(line)
        let here = notes.filter { $0.anchor == anchor && $0.id != draft?.id }
        let written = draft?.anchor == anchor ? draft : nil
        guard !here.isEmpty || written != nil else { return nil }
        return AnyView(
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                ForEach(here) { noteView($0) }
                if let written { editor(written) }
            }
            .padding(.leading, 60)
            .padding(.trailing, Theme.Space.s3)
            .padding(.vertical, Theme.Space.s2)
        )
    }

    private func noteView(_ note: ReviewNote) -> some View {
        ReviewNoteView(note: note, onEdit: { onDraft(note) }, onDelete: { onDelete(note) })
    }

    private func editor(_ note: ReviewNote) -> some View {
        ReviewNoteEditor(note: note, onSave: onSave, onCancel: { onDraft(nil) })
            .id(note.id)
    }
}

private struct ReviewNoteView: View {
    let note: ReviewNote
    let onEdit: () -> Void
    let onDelete: () -> Void

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Text(note.text)
                .font(.bodyText)
                .foregroundStyle(Palette.ink)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            Button(tr("Modifier"), action: onEdit)
                .buttonStyle(.window(.quiet, size: .sm))
            Button(tr("Supprimer"), action: onDelete)
                .buttonStyle(.window(.quiet, size: .sm))
        }
        .padding(.leading, Theme.Space.s3)
        .padding(.vertical, 4)
        .windowCard(radius: Theme.Radius.md)
    }
}

/// The field of a comment: ↩ adds it, ⇧↩ goes to the line, Échap gives up.
private struct ReviewNoteEditor: View {
    let note: ReviewNote
    let onSave: (ReviewNote) -> Void
    let onCancel: () -> Void

    @State private var text = ""
    @FocusState private var isFocused: Bool
    /// The previews draw fields as plain text.
    @Environment(\.chatStaticRendering) private var isStatic

    private var isEmpty: Bool { text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        HStack(alignment: .bottom, spacing: Theme.Space.s2) {
            Group {
                if isStatic {
                    Text(note.text.isEmpty ? tr("Ton commentaire") : note.text)
                        .foregroundStyle(note.text.isEmpty ? Palette.ink3 : Palette.ink)
                } else {
                    TextField(tr("Ton commentaire"), text: $text,
                              prompt: Text(tr("Ton commentaire")).foregroundStyle(Palette.ink3), axis: .vertical)
                        .textFieldStyle(.plain)
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1 ... 8)
                        .focused($isFocused)
                        .onSubmit(save)
                        .onExitCommand(perform: onCancel)
                }
            }
            .font(.bodyText)
            .frame(maxWidth: .infinity, minHeight: Theme.Size.controlMd, alignment: .leading)
            Button(tr("Annuler"), action: onCancel)
                .buttonStyle(.window(.quiet, size: .sm))
            Button(note.text.isEmpty ? tr("Ajouter") : tr("Enregistrer"), action: save)
                .buttonStyle(.window(.secondary, size: .sm))
                .disabled(isEmpty && !isStatic)
        }
        .padding(.leading, Theme.Space.s3)
        .padding(4)
        .windowCard(radius: Theme.Radius.md)
        .onAppear {
            text = note.text
            isFocused = true
        }
    }

    private func save() {
        guard !isEmpty else { return }
        var note = note
        note.text = text
        onSave(note)
    }
}

// MARK: - Small parts

private struct ReviewRule: View {
    var body: some View {
        Rectangle().fill(Palette.line).frame(height: 1)
    }
}

/// A quiet name above or before a text.
private struct FieldLabel: View {
    let text: String

    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.calloutText)
            .foregroundStyle(Palette.ink3)
    }
}

/// A line that shows or folds what follows it.
private struct FoldLine: View {
    let title: String
    @Binding var isOpen: Bool

    var body: some View {
        Button {
            isOpen.toggle()
        } label: {
            HStack(spacing: Theme.Space.s2) {
                Image(systemName: "chevron.right")
                    .font(.system(size: 10, weight: .semibold))
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: 14)
                    .accessibilityHidden(true)
                Text(title)
                    .font(.calloutText)
                Spacer(minLength: 0)
            }
            .foregroundStyle(Palette.ink3)
            .padding(.horizontal, Theme.Space.s4)
            .settlesSmallText()
            .frame(height: 34)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(isOpen ? tr("Déplié") : tr("Replié"))
    }
}

/// A long text cut to its first lines; a click shows it whole.
private struct FoldingText: View {
    let text: String
    let lines: Int
    var ink: Color = Palette.ink

    @State private var isUnfolded = false

    var body: some View {
        Text(text)
            .font(.bodyText)
            .lineSpacing(Theme.LineSpacing.body)
            .foregroundStyle(ink)
            .lineLimit(isUnfolded ? nil : lines)
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
            .onTapGesture { isUnfolded.toggle() }
            .help(isUnfolded ? tr("Replier") : tr("Cliquer pour tout lire"))
    }
}

/// « À relire », with how many tasks are.
struct SidebarReviewRow: View {
    let count: Int

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            Label {
                SidebarPageName(name: tr("À relire"))
            } icon: {
                Image(systemName: "doc.text.magnifyingglass")
                    .foregroundStyle(Palette.ink2)
            }
            Spacer(minLength: 0)
            if count > 0 {
                Text("\(count)")
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(count > 0
            ? tr(count, one: "À relire, \(count) tâche", other: "À relire, \(count) tâches") : tr("À relire"))
    }
}
