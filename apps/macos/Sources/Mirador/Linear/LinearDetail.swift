import AppKit
import MiradorCore
import SwiftUI

/// The issue whose detail is open: what the page already knows of it at once, the rest once
/// Linear has answered.
struct LinearOpenedIssue {
    let id: String
    /// From the page, else from the detail.
    var issue: LinearIssueView?
    var detail: LinearIssueDetail?
    var isLoading = false
    /// Why the detail could not be read.
    var error: String?
    /// Its priorities and the people it can be assigned to; nil until read.
    var choices: LinearIssueChoices?
    /// An issue was open before this one (its parent, a sub-issue).
    var canGoBack = false
}

/// An issue in full, at the right of the page: its state, its priority and who it is assigned to
/// (each a menu to change it), its other properties,
/// « Lancer avec Claude », its description, its sub-issues, its links and its comments; « Ouvrir
/// dans Linear » at the top.
struct LinearDetailPanel: View {
    let opened: LinearOpenedIssue
    let workspaces: [WorkspaceView]
    var picked: Int64?
    /// The states it can go to.
    var moves: [LinearMove] = []
    var actions = LinearActions()

    @Environment(\.drawsScrollsAsClips) private var drawsScrollsAsClips

    static let width: CGFloat = 460

    private var issue: LinearIssueView? { opened.issue ?? opened.detail?.issue }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            bar
            Rectangle().fill(Palette.line).frame(height: 1)
            if drawsScrollsAsClips {
                content
                Spacer(minLength: 0)
            } else {
                ScrollView { content }
                    .scrollBounceBehavior(.basedOnSize)
                    .id(opened.id)
            }
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .linearPanel()
        .accessibilityElement(children: .contain)
        .accessibilityLabel(issue.map { tr("Détail de \($0.identifier)") } ?? tr("Détail de l’issue"))
    }

    // MARK: Bar

    private var bar: some View {
        HStack(spacing: 4) {
            if opened.canGoBack {
                ChatIconButton(label: tr("Issue précédente"), systemImage: "chevron.left", action: actions.openPrevious)
            }
            if let issue {
                Text(issue.identifier)
                    .font(.system(size: 12, weight: .medium, design: .monospaced))
                    .foregroundStyle(Palette.ink2)
                    .textSelection(.enabled)
                    .padding(.leading, opened.canGoBack ? 2 : 8)
                ChatCopyButton(label: tr("Copier le lien"), text: { issue.url }, size: 24)
            }
            Spacer(minLength: Theme.Space.s2)
            if let issue {
                Button { actions.showInLinear(issue.url) } label: {
                    Label(tr("Ouvrir dans Linear"), systemImage: "arrow.up.forward.app")
                }
                .buttonStyle(.window(.secondary))
                .fixedSize()
                .help(tr("L’issue dans Linear, sans quitter Mirador"))
                ChatIconButton(label: tr("Ouvrir dans le navigateur"), systemImage: "safari") {
                    actions.openInBrowser(issue.url)
                }
            }
            ChatIconButton(label: tr("Fermer (Échap)"), systemImage: "xmark", action: actions.closeDetail)
        }
        .padding(.leading, 12)
        .padding(.trailing, 10)
        .frame(height: 48)
    }

    // MARK: Content

    @ViewBuilder
    private var content: some View {
        if let issue {
            VStack(alignment: .leading, spacing: 20) {
                VStack(alignment: .leading, spacing: 10) {
                    if let parent = opened.detail?.parent {
                        LinearRelatedRow(related: parent, prefix: tr("Sous-issue de")) { actions.open(parent.id) }
                            .padding(.leading, -6)
                    }
                    Text(issue.title)
                        .font(.system(size: 18, weight: .semibold))
                        .lineSpacing(2)
                        .foregroundStyle(Palette.ink)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
                properties(issue)
                if issue.canLaunch || issue.sessionId != nil || issue.pullRequestUrl != nil {
                    launch(issue)
                }
                rest
            }
            .padding(20)
            .frame(maxWidth: .infinity, alignment: .leading)
        } else if let error = opened.error {
            LinearNotice(text: error)
                .padding(20)
        } else {
            BusyIndicator(size: 14)
                .frame(maxWidth: .infinity, minHeight: 160)
        }
    }

    /// One property a line, on two columns: the marks (a state, bars, initials, a color) centered
    /// in one, the words starting at the same place in the other.
    private func properties(_ issue: LinearIssueView) -> some View {
        Grid(alignment: .topLeading, horizontalSpacing: 14, verticalSpacing: 4) {
            property(tr("État")) { state(issue) }
            property(tr("Priorité")) {
                LinearChoiceMenu(
                    title: tr("Priorité"), options: (opened.choices?.priorities ?? []).map(ChoiceOption.init),
                    selection: opened.choices?.priorities.first(where: \.selected)?.id,
                    help: tr("Changer la priorité dans Linear"), width: 190,
                    onChoose: { actions.setPriority(issue, $0) }
                ) { option in
                    LinearPriorityIcon(option: option)
                } value: {
                    LinearPropertyValue(
                        text: issue.priorityLabel ?? tr("Sans priorité"), isMissing: issue.priorityLabel == nil
                    ) {
                        LinearPriorityIcon(priority: issue.priority, label: issue.priorityLabel)
                    }
                }
            }
            property(tr("Assignation")) {
                LinearChoiceMenu(
                    title: tr("Assignation"), options: (opened.choices?.assignees ?? []).map(ChoiceOption.init),
                    selection: opened.choices?.assignees.first(where: \.selected)?.id,
                    help: tr("Assigner l’issue à quelqu’un d’autre dans Linear"),
                    onChoose: { actions.assign(issue, $0) }
                ) { option in
                    LinearAssigneeBadge(
                        initials: opened.choices?.assignees.first { $0.id == option.id }?.initials, name: option.title,
                        size: 18)
                } value: {
                    LinearPropertyValue(
                        text: issue.assignee?.name ?? tr("Sans assignation"), isMissing: issue.assignee == nil
                    ) {
                        LinearAssigneeBadge(person: issue.assignee, size: 18)
                    }
                }
            }
            if let project = issue.projectName {
                property(tr("Projet")) { named(project, color: issue.projectColor) }
            }
            property(tr("Équipe")) { named(issue.teamName, color: issue.teamColor) }
            if let due = issue.dueLabel {
                property(tr("Échéance")) {
                    LinearPropertyValue(text: due, color: issue.overdue ? Palette.danger : Palette.ink) {
                        Image(systemName: "calendar")
                            .font(.system(size: 12))
                            .foregroundStyle(issue.overdue ? Palette.danger : Palette.ink3)
                    }
                }
            }
            if !issue.labels.isEmpty {
                property(tr("Labels")) {
                    FlowLayout(spacing: 5, lineSpacing: 5) {
                        ForEach(issue.labels, id: \.name) {
                            TintChip(title: $0.name, color: Color(tint: $0.color), size: .regular)
                        }
                    }
                    .padding(.vertical, 2)
                }
            }
        }
    }

    private func property(_ name: String, @ViewBuilder _ content: () -> some View) -> some View {
        GridRow {
            Text(name)
                .font(.system(size: 12))
                .foregroundStyle(Palette.ink3)
                .frame(width: 84, height: LinearPropertyMetrics.height, alignment: .leading)
            content()
                .frame(maxWidth: .infinity, minHeight: LinearPropertyMetrics.height, alignment: .leading)
        }
    }

    private func named(_ name: String, color: String?) -> some View {
        LinearPropertyValue(text: name) { TintDot(color: Color(tint: color ?? "")) }
    }

    /// Linear's state; a click lists those it can go to.
    private func state(_ issue: LinearIssueView) -> some View {
        LinearChoiceMenu(
            title: tr("Passer en"), options: moves.map { ChoiceOption(id: $0.key, title: $0.title) }, selection: nil,
            help: tr("Changer l’état dans Linear"), onChoose: { actions.move(issue, $0) }
        ) { option in
            if let move = moves.first(where: { $0.key == option.id }) {
                LinearStateIcon(kind: move.kind, color: move.color)
            }
        } value: {
            LinearPropertyValue(text: issue.stateLabel) {
                LinearStateIcon(kind: issue.stateKind, color: issue.stateColor)
            }
        }
    }

    private func launch(_ issue: LinearIssueView) -> some View {
        HStack(spacing: Theme.Space.s2) {
            LinearIssueStatus(issue: issue)
            LinearIssueAction(
                issue: issue, workspaces: workspaces, picked: picked, actions: actions)
            Spacer(minLength: 0)
        }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: 10, style: .continuous).fill(Palette.controlFill.opacity(0.6)))
    }

    /// What Linear had to be asked for.
    @ViewBuilder
    private var rest: some View {
        if let detail = opened.detail {
            section(tr("Description")) {
                if detail.description.isEmpty {
                    Text(tr("Aucune description."))
                        .font(.system(size: 13))
                        .foregroundStyle(Palette.ink3)
                } else {
                    LinearMarkdown(text: detail.description, id: "linear-\(opened.id)")
                }
            }
            if !detail.children.isEmpty {
                let done = detail.children.filter { $0.stateKind == .completed }.count
                section("\(tr("Sous-issues")) · \(done)/\(detail.children.count)") {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(detail.children, id: \.id) { child in
                            LinearRelatedRow(related: child) { actions.open(child.id) }
                        }
                    }
                    .padding(.horizontal, -6)
                }
            }
            if !detail.attachments.isEmpty {
                section(tr("Liens")) {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(Array(detail.attachments.enumerated()), id: \.offset) { _, attachment in
                            LinearAttachmentRow(attachment: attachment) { actions.openInBrowser(attachment.url) }
                        }
                    }
                    .padding(.horizontal, -6)
                }
            }
            if !detail.comments.isEmpty {
                section("\(tr("Commentaires")) · \(detail.comments.count)\(detail.moreComments ? "+" : "")") {
                    VStack(alignment: .leading, spacing: 14) {
                        if detail.moreComments {
                            Text(tr("Les plus anciens se lisent dans Linear."))
                                .font(.system(size: 12))
                                .foregroundStyle(Palette.ink3)
                        }
                        ForEach(detail.comments, id: \.id) { LinearCommentView(comment: $0) }
                    }
                }
            }
            Text("\(detail.createdLabel) · \(detail.updatedLabel)")
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
        } else if let error = opened.error {
            LinearNotice(text: error)
        } else {
            HStack(spacing: Theme.Space.s2) {
                BusyIndicator(size: 12)
                Text(tr("Lecture…"))
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
            }
        }
    }

    private func section(_ title: String, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: Theme.Space.s2) {
            Text(title)
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Palette.ink2)
                .accessibilityAddTraits(.isHeader)
            content()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private enum LinearPropertyMetrics {
    static let height: CGFloat = 26
    /// The widest mark: an assignee's initials.
    static let mark: CGFloat = 18
    /// Around a value that opens a list, inside its background.
    static let inset: CGFloat = 6
}

/// A property's value: its mark in the column of marks, then its words.
private struct LinearPropertyValue<Mark: View>: View {
    let text: String
    var isMissing = false
    var color: Color = Palette.ink
    @ViewBuilder let mark: Mark

    var body: some View {
        HStack(spacing: 8) {
            mark
                .frame(width: LinearPropertyMetrics.mark, height: LinearPropertyMetrics.mark)
            Text(text)
                .font(.system(size: 13))
                .foregroundStyle(isMissing ? Palette.ink3 : color)
                .lineLimit(1)
        }
        .frame(height: LinearPropertyMetrics.height)
    }
}

/// A property of an issue as a list of choices: its value, a chevron, a background under the
/// mouse. Without anything to choose from (not read yet), the value alone, at the same place.
private struct LinearChoiceMenu<Mark: View, Value: View>: View {
    let title: String
    let options: [ChoiceOption]
    let selection: String?
    let help: String
    var width: CGFloat = 230
    let onChoose: (String) -> Void
    @ViewBuilder let mark: (ChoiceOption) -> Mark
    @ViewBuilder let value: () -> Value

    @State private var isHovered = false

    var body: some View {
        if options.isEmpty {
            value()
        } else {
            ChoiceMenu(
                title: title, options: options, selection: selection, help: help, width: width, onChoose: onChoose,
                mark: mark
            ) { isOpen in
                HStack(spacing: 7) {
                    value()
                    Image(systemName: "chevron.down")
                        .font(.system(size: 8, weight: .semibold))
                        .foregroundStyle(Palette.ink3)
                        .accessibilityHidden(true)
                }
                .padding(.horizontal, LinearPropertyMetrics.inset)
                .background(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .fill(isHovered || isOpen ? Palette.controlFill : .clear)
                )
                .contentShape(Rectangle())
            }
            .fixedSize()
            // Its mark and its words stay lined up with the other properties'.
            .padding(.leading, -LinearPropertyMetrics.inset)
            .onHover { isHovered = $0 }
        }
    }
}

/// Another issue, named in a line: a click opens it in its turn.
private struct LinearRelatedRow: View {
    let related: LinearRelatedIssue
    /// « Sous-issue de ».
    var prefix: String? = nil
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 7) {
                if let prefix {
                    Text(prefix).foregroundStyle(Palette.ink3).fixedSize()
                }
                LinearStateIcon(kind: related.stateKind, color: related.stateColor, size: 11)
                Text(related.identifier)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .fixedSize()
                Text(related.title)
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.tail)
            }
            .font(.system(size: 12))
            .padding(.horizontal, 6)
            .settlesSmallText()
            .frame(height: 28)
            .background(RoundedRectangle(cornerRadius: 6, style: .continuous).fill(isHovered ? Palette.hover : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help("\(related.title)\n\(related.stateLabel)")
    }
}

/// A pull request, a design, a link: in the browser.
private struct LinearAttachmentRow: View {
    let attachment: LinearAttachment
    let action: () -> Void

    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: "link")
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.run)
                    .frame(width: 14)
                Text(attachment.title)
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .truncationMode(.tail)
                if let subtitle = attachment.subtitle, !subtitle.isEmpty {
                    Text(subtitle)
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .layoutPriority(-1)
                }
                Spacer(minLength: 0)
            }
            .font(.system(size: 12))
            .padding(.horizontal, 6)
            .settlesSmallText()
            .frame(height: 28)
            .background(RoundedRectangle(cornerRadius: 6, style: .continuous).fill(isHovered ? Palette.hover : .clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .help(attachment.url)
    }
}

private struct LinearCommentView: View {
    let comment: LinearComment

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            InitialsBadge(initials: comment.author.initials, size: 24)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Text(comment.author.name)
                        .font(.system(size: 12, weight: .semibold))
                        .foregroundStyle(Palette.ink)
                        .lineLimit(1)
                    Text(comment.atLabel)
                        .font(.system(size: 11))
                        .foregroundStyle(Palette.ink3)
                        .fixedSize()
                }
                .frame(minHeight: 24)
                LinearMarkdown(text: comment.body, id: "linear-comment-\(comment.id)")
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }
}

/// Markdown from Linear: as Claude's messages, with its images in their place (a click opens
/// them in the browser).
private struct LinearMarkdown: View {
    let text: String
    let id: String

    private enum Part {
        case words(String)
        case image(URL)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ForEach(Array(parts.enumerated()), id: \.offset) { index, part in
                switch part {
                case .words(let words): ChatMarkdownText(text: words, messageId: "\(id)-\(index)")
                case .image(let url): LinearImage(url: url)
                }
            }
        }
    }

    private var parts: [Part] {
        var parts: [Part] = []
        var rest = Substring(text)
        let pattern = /!\[[^\]]*\]\((https:\/\/[^\s)]+)[^)]*\)/
        while let match = rest.firstMatch(of: pattern) {
            let before = rest[..<match.range.lowerBound].trimmingCharacters(in: .whitespacesAndNewlines)
            if !before.isEmpty { parts.append(.words(before)) }
            if let url = URL(string: String(match.output.1)) { parts.append(.image(url)) }
            rest = rest[match.range.upperBound...]
        }
        let left = rest.trimmingCharacters(in: .whitespacesAndNewlines)
        if !left.isEmpty { parts.append(.words(left)) }
        return parts
    }
}

private struct LinearImage: View {
    let url: URL

    var body: some View {
        AsyncImage(url: url) { phase in
            switch phase {
            case .success(let image):
                image
                    .resizable()
                    .aspectRatio(contentMode: .fit)
                    .frame(maxWidth: .infinity, maxHeight: 320, alignment: .leading)
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                    .onTapGesture { NSWorkspace.shared.open(url) }
                    .help(tr("Ouvrir l’image dans le navigateur"))
            case .failure:
                Button { NSWorkspace.shared.open(url) } label: {
                    Label(tr("Ouvrir l’image dans le navigateur"), systemImage: "photo")
                }
                .buttonStyle(.window(.secondary, size: .sm))
            default:
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(Palette.controlFill)
                    .frame(height: 120)
                    .overlay { BusyIndicator(size: 12) }
            }
        }
        .accessibilityLabel(tr("Image"))
    }
}
