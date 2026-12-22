import MiradorCore
import SwiftUI

// « Suivi »: what is done but not finished, every project together. « À valider » of each
// STATUS.md, to tick, then « Non publié »: files not committed and branches to push. The core
// reads and words everything (`wrap_up`); this file only lays it out.

/// The page with its model. Git is asked again every 30 s while it shows, GitHub every 5 min.
struct WrapUpScreen: View {
    let model: any WrapUpModel
    let now: Int64
    var onReply: (ValidationItemView, ValidationGroupView) -> Void = { _, _ in }
    var onOpenWorkspace: (Int64) -> Void = { _ in }

    var body: some View {
        WrapUpPage(
            validations: model.wrapUp.validations,
            work: model.wrapUp.work,
            workError: model.wrapUp.workError,
            pullRequests: model.wrapUp.pullRequests,
            merged: model.wrapUp.merged,
            merging: model.wrapUp.merging,
            mergeErrors: model.wrapUp.mergeErrors,
            now: now,
            onValidate: { model.setValidated($0, in: $1, $2) },
            onReply: onReply,
            onOpenWorkspace: onOpenWorkspace,
            onMerge: { item, merge in Task { await model.mergePullRequest(item, merge) } },
            onRemoveCopy: { merged in Task { await model.removeCopy(of: merged) } }
        )
        .task {
            while !Task.isCancelled {
                await model.readWorkLeft()
                try? await Task.sleep(for: .seconds(30))
            }
        }
        .task {
            while !Task.isCancelled {
                await model.readPullRequests()
                try? await Task.sleep(for: .seconds(300))
            }
        }
    }
}

struct WrapUpPage: View {
    let validations: [ValidationGroupView]
    /// nil: git has not answered yet.
    let work: [WorkLeftView]?
    var workError: String?
    /// nil: GitHub has not answered yet.
    var pullRequests: PullRequestsView?
    /// Merged from here.
    var merged: [MergedPullRequest] = []
    /// By the page of the pull request: a merge under way, why the last one failed.
    var merging: Set<String> = []
    var mergeErrors: [String: String] = [:]
    /// Milliseconds since 1970, for « il y a 5 min ».
    let now: Int64
    var onValidate: (ValidationItemView, ValidationGroupView, Bool) -> Void = { _, _, _ in }
    /// « Répondre »: a message to write about the item; nothing is sent from here.
    var onReply: (ValidationItemView, ValidationGroupView) -> Void = { _, _ in }
    var onOpenWorkspace: (Int64) -> Void = { _ in }
    /// « Fusionner », once confirmed.
    var onMerge: (PullRequestView, MergeView) -> Void = { _, _ in }
    var onRemoveCopy: (MergedPullRequest) -> Void = { _ in }

    /// « Fusionner » waiting for a yes.
    @State private var asked: MergeAsked?
    @State private var showsOlderWork = false
    @State private var showsOlderPullRequests = false

    private var leftCount: Int { validations.reduce(0) { $0 + Int($1.leftCount) } }

    var body: some View { page }

    /// The page without its scroll view, for the previews.
    var pageBody: some View { page.pageBody }

    private var page: WindowPage<EmptyView, some View> {
        WindowPage {
            EmptyView()
        } content: {
            VStack(alignment: .leading, spacing: Theme.Space.s8) {
                ControlSection(title: tr("À valider"), count: leftCount > 0 ? leftCount : nil) {
                    if validations.isEmpty {
                        WrapUpEmptyPanel(
                            title: tr("Rien à valider"),
                            detail: tr("Mirador réunit ici la section « À valider » du STATUS.md de chaque projet."))
                    } else {
                        VStack(spacing: Theme.Space.s3) {
                            ForEach(validations, id: \.folder) { group in
                                ValidationGroupPanel(
                                    group: group, now: now,
                                    onValidate: { onValidate($0, group, $1) },
                                    onReply: { onReply($0, group) },
                                    onOpen: { onOpenWorkspace(group.workspaceId) })
                            }
                        }
                    }
                }
                let items = pullRequests?.items ?? []
                if !items.isEmpty || !merged.isEmpty {
                    ControlSection(title: tr("Pull requests"), count: items.isEmpty ? nil : items.count) {
                        pullRequestPanel(items)
                    }
                    .mergeQuestion(
                        Binding(get: { asked?.merge }, set: { if $0 == nil { asked = nil } }),
                        onConfirm: { merge in if let item = asked?.item { onMerge(item, merge) } })
                }
                ControlSection(title: tr("Non publié"), count: work.flatMap { $0.isEmpty ? nil : $0.count }) {
                    if let work, !work.isEmpty {
                        workPanel(work)
                    } else {
                        WrapUpEmptyPanel(
                            title: workError ?? (work == nil ? tr("Lecture des dépôts git…") : tr("Tout est publié")),
                            detail: tr("Fichiers non commités et branches à pousser de tes projets."))
                    }
                }
                if pullRequests?.isAvailable == false {
                    HelpText(tr("Pour voir ici tes pull requests, installe l’outil gh de GitHub et connecte-le avec « gh auth login »."))
                }
            }
        }
    }
}

extension WrapUpPage {
    /// Work not touched for longer is folded: old repositories would hide today's.
    private static let recentMs: Int64 = 14 * 24 * 3_600_000

    fileprivate func workPanel(_ work: [WorkLeftView]) -> some View {
        let recent = work.filter { now - ($0.at ?? 0) <= Self.recentMs }
        let older = work.filter { now - ($0.at ?? 0) > Self.recentMs }
        return VStack(spacing: 0) {
            blocks(recent)
            if !older.isEmpty {
                if !recent.isEmpty { WrapUpRule() }
                WrapUpFoldLine(
                    title: tr(
                        older.count, one: "\(older.count) dépôt sans activité depuis plus de 2 semaines",
                        other: "\(older.count) dépôts sans activité depuis plus de 2 semaines"),
                    isOpen: $showsOlderWork)
                if showsOlderWork {
                    WrapUpRule()
                    blocks(older)
                }
            }
        }
        .controlPanel()
    }

    fileprivate func pullRequestPanel(_ items: [PullRequestView]) -> some View {
        let recent = items.filter { now - ($0.at ?? 0) <= Self.recentMs }
        let older = items.filter { now - ($0.at ?? 0) > Self.recentMs }
        return VStack(spacing: 0) {
            ForEach(Array(merged.enumerated()), id: \.element.id) { index, done in
                if index > 0 { WrapUpRule() }
                PullRequestRow(
                    item: done.item, now: now, isBusy: merging.contains(done.id), error: mergeErrors[done.id],
                    merged: done, onRemoveCopy: { onRemoveCopy(done) })
            }
            if !merged.isEmpty, !recent.isEmpty { WrapUpRule() }
            rows(recent)
            if !older.isEmpty {
                if !recent.isEmpty || !merged.isEmpty { WrapUpRule() }
                WrapUpFoldLine(
                    title: tr(
                        older.count, one: "\(older.count) pull request sans activité depuis plus de 2 semaines",
                        other: "\(older.count) pull requests sans activité depuis plus de 2 semaines"),
                    isOpen: $showsOlderPullRequests)
                if showsOlderPullRequests {
                    WrapUpRule()
                    rows(older)
                }
            }
        }
        .controlPanel()
    }

    private func rows(_ items: [PullRequestView]) -> some View {
        ForEach(Array(items.enumerated()), id: \.element.url) { index, item in
            if index > 0 { WrapUpRule() }
            PullRequestRow(
                item: item, now: now, isBusy: merging.contains(item.url), error: mergeErrors[item.url],
                onMerge: { asked = MergeAsked(item: item, merge: $0) })
        }
    }

    private func blocks(_ work: [WorkLeftView]) -> some View {
        ForEach(Array(work.enumerated()), id: \.element.folderLabel) { index, repository in
            if index > 0 { WrapUpRule() }
            WorkLeftBlock(work: repository, now: now) { onOpenWorkspace(repository.workspaceId) }
        }
    }
}

/// One project's « À valider »: its name and when it was written, the items to tick, then those
/// already validated, folded.
private struct ValidationGroupPanel: View {
    let group: ValidationGroupView
    let now: Int64
    let onValidate: (ValidationItemView, Bool) -> Void
    let onReply: (ValidationItemView) -> Void
    let onOpen: () -> Void

    @State private var showsValidated = false
    @Environment(\.writeLinearIssue) private var writeIssue

    private var left: [ValidationItemView] { group.items.filter { !$0.isValidated } }
    private var validated: [ValidationItemView] { group.items.filter(\.isValidated) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            WrapUpHeader(
                title: group.title, folder: group.folderLabel,
                note: group.updatedAt.map { tr("modifié \(timeAgo(nowMs: now, atMs: $0))") },
                onOpen: onOpen)
            ForEach(left, id: \.text) { item in
                WrapUpRule()
                ValidationRow(
                    item: item, onToggle: { onValidate(item, true) }, onReply: { onReply(item) },
                    onWriteIssue: writeIssue.map { write in
                        {
                            let draft = linearDraftFromValidation(text: item.text, project: group.title)
                            write(LinearNewIssueSeed(draft, workspaceId: group.workspaceId))
                        }
                    })
            }
            if !validated.isEmpty {
                WrapUpRule()
                validatedLine
                if showsValidated {
                    ForEach(validated, id: \.text) { item in
                        WrapUpRule()
                        ValidationRow(item: item, onToggle: { onValidate(item, false) })
                    }
                }
            }
        }
        .controlPanel()
    }

    private var validatedLine: some View {
        WrapUpFoldLine(
            title: tr(validated.count, one: "\(validated.count) point validé", other: "\(validated.count) points validés"),
            isOpen: $showsValidated)
    }
}

/// A line that shows or folds what follows it.
private struct WrapUpFoldLine: View {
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
                    .frame(width: 18)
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

/// An item and its box. A long one is cut to three lines; a click on its words shows it whole.
private struct ValidationRow: View {
    let item: ValidationItemView
    let onToggle: () -> Void
    /// nil: already validated.
    var onReply: (() -> Void)?
    /// nil: already validated, or no Linear key.
    var onWriteIssue: (() -> Void)?

    @State private var isUnfolded = false
    @State private var isHovered = false

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Button(action: onToggle) {
                Image(systemName: item.isValidated ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 15))
                    .foregroundStyle(item.isValidated ? Palette.done : isHovered ? Palette.ink2 : Palette.ink3)
                    .frame(width: 18)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(item.isValidated ? tr("Remettre à valider") : tr("Marquer comme validé"))
            .accessibilityLabel(item.text)
            .accessibilityValue(item.isValidated ? tr("Validé") : tr("À valider"))
            Text(item.text)
                .font(.bodyText)
                .lineSpacing(Theme.LineSpacing.body)
                .foregroundStyle(item.isValidated ? Palette.ink3 : Palette.ink)
                .lineLimit(isUnfolded ? nil : 3)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
                .onTapGesture { isUnfolded.toggle() }
                .accessibilityHidden(true)
            if let onReply {
                // Together, so that one is never a pixel above the other; the row's baseline is
                // the words' one.
                HStack(alignment: .center, spacing: 6) {
                    if let onWriteIssue {
                        Button(action: onWriteIssue) { LinearLogo(size: 12) }
                            .buttonStyle(ChipButtonStyle(isOn: false, isIcon: true))
                            .help(tr("Créer une issue Linear avec ce point"))
                            .accessibilityLabel(tr("Créer une issue Linear avec ce point"))
                    }
                    Button(tr("Répondre"), action: onReply)
                        .buttonStyle(ChipButtonStyle(isOn: false))
                        .help(tr("Écrire à Claude à propos de ce point"))
                }
            }
        }
        .padding(.horizontal, Theme.Space.s4)
        .padding(.vertical, 10)
        .background(isHovered ? Palette.hover : .clear)
        .onHover { isHovered = $0 }
    }
}

/// A repository with work left: its name, then a line per checkout and per branch.
private struct WorkLeftBlock: View {
    let work: WorkLeftView
    let now: Int64
    let onOpen: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            WrapUpHeader(title: work.title, folder: work.folderLabel, note: nil, onOpen: onOpen)
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(work.lines.enumerated()), id: \.offset) { _, line in
                    row(line)
                }
            }
            .padding(.horizontal, Theme.Space.s4)
            .padding(.bottom, Theme.Space.s3)
        }
    }

    private func row(_ line: WorkLineView) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Image(systemName: line.worktreeLabel == nil ? "arrow.triangle.branch" : "square.on.square")
                .font(.system(size: 11))
                .foregroundStyle(Palette.ink3)
                .frame(width: 18)
                .accessibilityHidden(true)
            Text(line.branch)
                .font(.code)
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
                .truncationMode(.middle)
            Text(line.detail)
                .font(.calloutText)
                .foregroundStyle(Palette.ink2)
                .lineLimit(1)
                .layoutPriority(1)
            Spacer(minLength: Theme.Space.s2)
            if let at = line.at {
                Text(timeAgo(nowMs: now, atMs: at))
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .layoutPriority(1)
            }
        }
        .help(line.worktreeLabel.map { tr("Copie de travail : \($0)") } ?? "")
        .accessibilityElement(children: .combine)
    }
}

/// The pull request « Fusionner » was clicked on.
private struct MergeAsked {
    let item: PullRequestView
    let merge: MergeView
}

/// A pull request: a click opens its page on GitHub; « Fusionner » when nothing holds it back,
/// then the copy it came from, to delete.
private struct PullRequestRow: View {
    let item: PullRequestView
    let now: Int64
    var isBusy = false
    var error: String?
    /// Merged from here.
    var merged: MergedPullRequest?
    var onMerge: (MergeView) -> Void = { _ in }
    var onRemoveCopy: () -> Void = {}

    @Environment(\.openURL) private var openURL
    @State private var isHovered = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 0) {
                page
                if isBusy {
                    BusyIndicator().padding(.trailing, Theme.Space.s4)
                } else {
                    action.padding(.trailing, Theme.Space.s3)
                }
            }
            if let words = error ?? merged?.removed {
                Text(words)
                    .font(.calloutText)
                    .foregroundStyle(error == nil ? Palette.ink3 : Palette.danger)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                    .padding(.leading, Theme.Space.s4 + 26)
                    .padding(.trailing, Theme.Space.s4)
                    .padding(.bottom, 10)
            }
        }
        .background(isHovered ? Palette.hover : .clear)
        .onHover { isHovered = $0 }
    }

    @ViewBuilder
    private var action: some View {
        if let merged {
            if merged.item.copyFolder != nil, merged.removed == nil {
                Button(tr("Supprimer la copie"), action: onRemoveCopy)
                    .buttonStyle(.window(.secondary, size: .sm))
                    .fixedSize()
                    .help(tr("Le dossier de la copie et sa branche ici : tout est déjà fusionné sur GitHub."))
            }
        } else if let merge = item.merge {
            Button(tr("Fusionner")) { onMerge(merge) }
                .buttonStyle(.window(.secondary, size: .sm))
                .fixedSize()
        }
    }

    private var page: some View {
        Button {
            if let url = URL(string: item.url) { openURL(url) }
        } label: {
            HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
                Image(systemName: "arrow.triangle.pull")
                    .font(.system(size: 11))
                    .foregroundStyle(Palette.ink3)
                    .frame(width: 18)
                    .accessibilityHidden(true)
                Text(item.title)
                    .font(.bodyText)
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                Text(verbatim: "\(item.project) #\(item.number)")
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                Spacer(minLength: Theme.Space.s2)
                Text(merged == nil ? item.stateLabel : tr("Fusionnée"))
                    .font(.calloutText)
                    .foregroundStyle(merged != nil ? Palette.done : item.isBlocked ? Palette.danger : Palette.ink2)
                    .lineLimit(1)
                    .layoutPriority(1)
                if merged == nil, let at = item.at {
                    Text(timeAgo(nowMs: now, atMs: at))
                        .font(.calloutText)
                        .foregroundStyle(Palette.ink3)
                        .lineLimit(1)
                        .layoutPriority(1)
                }
            }
            .padding(.horizontal, Theme.Space.s4)
            .frame(minHeight: 40)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(tr("Ouvrir sur GitHub"))
        .accessibilityElement(children: .combine)
    }
}

/// A project's name (a click opens its page), its folder, and a note at the end.
private struct WrapUpHeader: View {
    let title: String
    let folder: String
    let note: String?
    let onOpen: () -> Void

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Theme.Space.s2) {
            Button(action: onOpen) {
                Text(title)
                    .font(.system(size: 13, weight: .medium))
                    .foregroundStyle(Palette.ink)
                    .lineLimit(1)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(tr("Ouvrir la page du workspace"))
            Text(folder)
                .font(.calloutText)
                .foregroundStyle(Palette.ink3)
                .lineLimit(1)
                .truncationMode(.middle)
            Spacer(minLength: Theme.Space.s2)
            if let note {
                Text(note)
                    .font(.calloutText)
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .layoutPriority(1)
            }
        }
        .padding(.horizontal, Theme.Space.s4)
        .padding(.vertical, Theme.Space.s3)
    }
}

private struct WrapUpEmptyPanel: View {
    let title: String
    let detail: String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Palette.ink)
            Text(detail)
                .font(.calloutText)
                .foregroundStyle(Palette.ink2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .padding(Theme.Space.s4)
        .frame(maxWidth: .infinity, alignment: .leading)
        .controlPanel()
    }
}

private struct WrapUpRule: View {
    var body: some View {
        Rectangle().fill(Palette.line).frame(height: 1)
    }
}

/// « Suivi » in the sidebar, with what is left to validate.
struct SidebarWrapUpRow: View {
    let count: Int

    var body: some View {
        HStack(spacing: Theme.Space.s2) {
            Label {
                SidebarPageName(name: tr("Suivi"))
            } icon: {
                Image(systemName: "checkmark.circle")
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
        .accessibilityLabel(count > 0 ? tr("Suivi, \(count) à valider") : tr("Suivi"))
    }
}
