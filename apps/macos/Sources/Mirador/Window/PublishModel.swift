import Foundation
import MiradorCore
import Observation

/// What the user writes on « Publier » before anything goes, kept while the page is closed.
struct PublishDraft: Equatable {
    var commit = ""
    var title = ""
    var body = ""
    /// « Brouillon » : the pull request opens as a draft.
    var isDraft = false
    /// The text put there without the user: only what they left as it was is replaced.
    private var filled = PublishTextView(commit: "", title: "", body: "")
    /// The agent's last text already seen.
    private(set) var proposal: PublishTextView?
    /// That text went: nothing of it to take back.
    private var isProposalSent = false

    /// The copy's request, to start from.
    init(title: String = "") {
        commit = title
        self.title = title
        filled = PublishTextView(commit: title, title: title, body: "")
    }

    /// The agent's text takes the place of what the user did not write.
    mutating func receive(_ proposal: PublishTextView) {
        guard proposal != self.proposal else { return }
        self.proposal = proposal
        isProposalSent = false
        if commit == filled.commit { commit = proposal.commit }
        if title == filled.title { title = proposal.title }
        if body == filled.body { body = proposal.body }
        filled = proposal
    }

    /// The user wrote over the agent's text: « Reprendre le texte de l’agent » is offered.
    var differsFromProposal: Bool {
        guard let proposal, !isProposalSent else { return false }
        return PublishTextView(commit: commit, title: title, body: body) != proposal
    }

    /// « Reprendre le texte de l’agent ».
    mutating func takeProposal() {
        guard let proposal else { return }
        commit = proposal.commit
        title = proposal.title
        body = proposal.body
        filled = proposal
    }

    /// The commit is made: the next one is another work's.
    mutating func commitSent() {
        commit = ""
        filled.commit = ""
        isProposalSent = true
    }

    mutating func pullRequestSent() {
        title = ""
        body = ""
        filled.title = ""
        filled.body = ""
        isProposalSent = true
    }
}

/// « Publier » for one session: where its copy stands, the text being written, how it goes.
struct CopyPublishing: Equatable {
    /// nil until git has answered.
    var copy: CopyPublicationView?
    /// Why the last action did nothing, in the core's words.
    var error: String?
    /// The branch's pull request, as GitHub last told.
    var pullRequest: CopyPullRequestView?
    /// GitHub did not answer: why.
    var gitHubError: String?
    /// GitHub was asked once, whatever it said: until then, the branch may already have its pull
    /// request.
    var hasAskedGitHub = false
    var draft = PublishDraft()
    /// The publication under way, or how the last one ended.
    var progress: PublishProgressView?
    /// The session's last activity when its agent was asked for the text; nil: not asked, or it
    /// has answered.
    var askedAt: Int64?
    /// The agent answered without the text.
    var hasNoText = false
    /// A merge, a removal or a message under way.
    var isBusy = false
    /// What became of the copy, once deleted.
    var removed: String?

    /// What can go is known.
    var isReady: Bool { copy?.onGithub != true || hasAskedGitHub }

    var isPublishing: Bool { progress?.running == true }

    /// The page keeps the task while something is under way for it.
    var holdsTask: Bool { askedAt != nil || isPublishing || isBusy }
}

/// What « Publier » reads and calls (core `isolation::publish`). `AppModel` provides it. Everything
/// that writes follows a click of the user's.
@MainActor
protocol PublishModel: AnyObject {
    var review: ReviewState { get }
    /// Where the session's copy stands; nothing when it works in none. Runs git, off the main
    /// thread.
    func readPublication(_ sessionId: String) async
    /// The branch's pull request. Asks GitHub, off the main thread.
    func readCopyPullRequest(_ sessionId: String) async
    /// Commits, pushes, opens the pull request: what the choice says, with the text written.
    func publish(_ choice: PublishChoiceView, for sessionId: String) async
    /// « Arrêter ».
    func cancelPublish(_ sessionId: String)
    /// « Demander le texte à l’agent » in a session Mirador runs: the message goes into its
    /// conversation.
    func askPublishText(_ session: SessionView, base: String) async
    /// Puts the text the agent wrote, read in the session's sheet, in the fields.
    func receivePublishText(_ session: SessionView)
    /// « Fusionner », once confirmed.
    func mergeCopyPullRequest(_ merge: MergeView, for sessionId: String) async
    /// « Supprimer la copie », once merged. `stopping`: the session Mirador still runs there is
    /// stopped first, as the button says.
    func removeMergedCopy(_ sessionId: String, stopping: Bool) async
}

extension AppModel: PublishModel {
    func readPublication(_ sessionId: String) async {
        guard let core, review.publishing[sessionId]?.removed == nil else { return }
        let (copy, error): (CopyPublicationView?, String?) = await Task.detached {
            do {
                return (try core.sessionPublication(sessionId: sessionId), nil)
            } catch {
                return (nil, coreErrorMessage(error))
            }
        }.value
        guard !Task.isCancelled else { return }
        guard copy != nil || error != nil else {
            review.publishing[sessionId] = nil
            return
        }
        change(sessionId) { now in
            if now.copy == nil, let copy, now.draft == PublishDraft() { now.draft = PublishDraft(title: copy.title) }
            now.copy = copy ?? now.copy
            if copy == nil { now.error = error }
        }
    }

    func readCopyPullRequest(_ sessionId: String) async {
        guard let core, let copy = review.publishing[sessionId]?.copy, copy.onGithub else { return }
        let (pullRequest, error): (CopyPullRequestView?, String?) = await Task.detached {
            do {
                return (try core.copyPullRequest(folder: copy.folder), nil)
            } catch {
                return (nil, coreErrorMessage(error))
            }
        }.value
        guard !Task.isCancelled else { return }
        change(sessionId) { now in
            // Offline, the last answer stays.
            if error == nil { now.pullRequest = pullRequest }
            now.gitHubError = error
            now.hasAskedGitHub = true
        }
    }

    func publish(_ choice: PublishChoiceView, for sessionId: String) async {
        guard let core, let now = review.publishing[sessionId], let copy = now.copy, !now.holdsTask else { return }
        let order = PublishOrder(
            commit: choice.commits ? now.draft.commit : nil,
            push: choice.pushes,
            opensPullRequest: choice.opensPullRequest,
            title: now.draft.title,
            body: now.draft.body,
            draft: now.draft.isDraft)
        change(sessionId) {
            $0.error = nil
            $0.progress = nil
            $0.isBusy = true
        }
        let work = Task.detached { () -> String? in
            do {
                _ = try core.publishCopy(folder: copy.folder, order: order)
                return nil
            } catch {
                return coreErrorMessage(error)
            }
        }
        // What git and the hooks say, as they say it.
        let watch = Task {
            while !Task.isCancelled {
                let progress = await Task.detached { core.publishProgress(folder: copy.folder) }.value
                guard !Task.isCancelled else { return }
                if progress?.running == true { change(sessionId) { $0.progress = progress } }
                try? await Task.sleep(for: .milliseconds(300))
            }
        }
        let failure = await work.value
        watch.cancel()
        let last = await Task.detached { core.publishProgress(folder: copy.folder) }.value
        change(sessionId) {
            $0.progress = last
            $0.isBusy = false
            // Refused before it started: the steps say nothing.
            $0.error = last?.failure == failure ? nil : failure
        }
        await readPublication(sessionId)
        change(sessionId) {
            if choice.commits, $0.copy?.hasUncommitted == false { $0.draft.commitSent() }
            if choice.opensPullRequest, failure == nil { $0.draft.pullRequestSent() }
        }
        if choice.pushes { await readCopyPullRequest(sessionId) }
    }

    func receivePublishText(_ session: SessionView) {
        let id = session.sessionId
        guard review.publishing[id] != nil, review.shown?.sessionId == id, let sheet = review.sheet else { return }
        change(id) {
            if let proposed = sheet.proposed { $0.draft.receive(proposed) }
            guard let askedAt = $0.askedAt, session.lastActivityAt > askedAt,
                  session.state != .running, session.state != .waiting
            else { return }
            $0.askedAt = nil
            $0.hasNoText = sheet.proposed == nil
        }
    }

    func cancelPublish(_ sessionId: String) {
        guard let core, let folder = review.publishing[sessionId]?.copy?.folder else { return }
        core.cancelPublish(folder: folder)
    }

    func askPublishText(_ session: SessionView, base: String) async {
        let id = session.sessionId
        guard review.publishing[id]?.holdsTask == false else { return }
        change(id) {
            $0.error = nil
            $0.hasNoText = false
            $0.askedAt = session.lastActivityAt
        }
        if let failure = await sendToHosted(publishTextRequest(base: base), pasted: [], toSession: id) {
            change(id) {
                $0.askedAt = nil
                $0.error = failure
            }
        }
    }

    func mergeCopyPullRequest(_ merge: MergeView, for sessionId: String) async {
        guard let core else { return }
        await busy(sessionId) {
            try core.mergePullRequest(merge: merge)
        }
        await readCopyPullRequest(sessionId)
    }

    func removeMergedCopy(_ sessionId: String, stopping: Bool) async {
        guard let core, let folder = review.publishing[sessionId]?.copy?.folder else { return }
        if stopping, let failure = await stopHosted(sessionId) {
            change(sessionId) { $0.error = failure }
            return
        }
        let removed = await busy(sessionId) { try core.removeMergedCopy(folder: folder) }
        if let removed { change(sessionId) { $0.removed = removed } }
    }

    /// A call on the session's copy, off the main thread; why it failed is shown.
    @discardableResult
    private func busy<Answer: Sendable>(
        _ sessionId: String, _ call: @escaping @Sendable () throws -> Answer
    ) async -> Answer? {
        guard review.publishing[sessionId]?.isBusy == false else { return nil }
        change(sessionId) {
            $0.isBusy = true
            $0.error = nil
        }
        let (answer, error): (Answer?, String?) = await Task.detached {
            do {
                return (try call(), nil)
            } catch {
                return (nil, coreErrorMessage(error))
            }
        }.value
        change(sessionId) {
            $0.isBusy = false
            $0.error = error
        }
        refresh()
        return answer
    }

    private func change(_ sessionId: String, _ edit: (inout CopyPublishing) -> Void) {
        let before = review.publishing[sessionId]
        var now = before ?? CopyPublishing()
        edit(&now)
        if now != before { review.publishing[sessionId] = now }
    }
}
