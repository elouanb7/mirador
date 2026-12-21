import MiradorCore
import Observation

/// « Suivi »'s state, owned by `AppModel`: the sidebar counts what is left to validate
/// even while the page is closed.
@MainActor
@Observable
final class WrapUpState {
    /// « À valider » of every project, the file last written first.
    var validations: [ValidationGroupView] = []
    /// The work not committed or not pushed; nil until git has answered once.
    var work: [WorkLeftView]?
    /// Why the last reading failed (no git), in the core's words.
    var workError: String?
    /// nil until GitHub has answered once.
    var pullRequests: PullRequestsView?
    /// « Fusionner » under way, by the page of the pull request.
    var merging: Set<String> = []
    var mergeErrors: [String: String] = [:]
    /// Those merged from here, which GitHub no longer lists: their copy is offered to go.
    var merged: [MergedPullRequest] = []
    @ObservationIgnored fileprivate var isReadingWork = false

    var leftCount: Int { validations.reduce(0) { $0 + Int($1.leftCount) } }
}

/// A pull request merged from « Suivi ».
struct MergedPullRequest: Equatable, Identifiable {
    let item: PullRequestView
    /// What became of its copy, once deleted.
    var removed: String?

    var id: String { item.url }
}

/// What « Suivi » reads and calls. `AppModel` provides it; the previews draw `WrapUpPage`
/// with sample values.
@MainActor
protocol WrapUpModel: AnyObject {
    var wrapUp: WrapUpState { get }
    /// Runs git in every project, off the main thread.
    func readWorkLeft() async
    /// Asks GitHub through `gh`, off the main thread.
    func readPullRequests() async
    /// « Fusionner », once confirmed. Asks GitHub, off the main thread.
    func mergePullRequest(_ item: PullRequestView, _ merge: MergeView) async
    /// « Supprimer la copie » of a pull request merged.
    func removeCopy(of merged: MergedPullRequest) async
    func setValidated(_ item: ValidationItemView, in group: ValidationGroupView, _ validated: Bool)
}

extension AppModel: WrapUpModel {
    func mergePullRequest(_ item: PullRequestView, _ merge: MergeView) async {
        guard let core else { return }
        let done = await gitHubCall(item.url) { try core.mergePullRequest(merge: merge) }
        await readPullRequests()
        // Still there: its repository waits for something more before it merges it.
        if done != nil, wrapUp.pullRequests?.items.contains(where: { $0.url == item.url }) == false {
            wrapUp.merged.append(MergedPullRequest(item: item))
        }
    }

    func removeCopy(of merged: MergedPullRequest) async {
        guard let core, let folder = merged.item.copyFolder else { return }
        let removed = await gitHubCall(merged.id) { try core.removeMergedCopy(folder: folder) }
        if let removed, let index = wrapUp.merged.firstIndex(where: { $0.id == merged.id }) {
            wrapUp.merged[index].removed = removed
        }
    }

    /// A call about a pull request, off the main thread; why it failed shows under it.
    private func gitHubCall<Answer: Sendable>(
        _ url: String, _ call: @escaping @Sendable () throws -> Answer
    ) async -> Answer? {
        guard !wrapUp.merging.contains(url) else { return nil }
        wrapUp.merging.insert(url)
        wrapUp.mergeErrors[url] = nil
        let (answer, error): (Answer?, String?) = await Task.detached {
            do {
                return (try call(), nil)
            } catch {
                return (nil, coreErrorMessage(error))
            }
        }.value
        wrapUp.merging.remove(url)
        wrapUp.mergeErrors[url] = error
        refresh()
        return answer
    }

    func readWorkLeft() async {
        guard let core, !wrapUp.isReadingWork else { return }
        wrapUp.isReadingWork = true
        defer { wrapUp.isReadingWork = false }
        let (work, error): ([WorkLeftView]?, String?) = await Task.detached {
            do {
                return (try core.workLeft(), nil)
            } catch {
                return (nil, coreErrorMessage(error))
            }
        }.value
        if let work, wrapUp.work != work { wrapUp.work = work }
        if wrapUp.workError != error { wrapUp.workError = error }
    }

    func readPullRequests() async {
        guard let core, let read = await Task.detached(operation: { try? core.pullRequests() }).value else { return }
        // Offline for a moment: what was read stays.
        if !read.isAvailable, wrapUp.pullRequests?.isAvailable == true { return }
        if wrapUp.pullRequests != read { wrapUp.pullRequests = read }
    }

    func setValidated(_ item: ValidationItemView, in group: ValidationGroupView, _ validated: Bool) {
        send { try $0.setValidated(folder: group.folder, text: item.text, validated: validated) }
        reloadValidations()
    }

    /// Called with every new state: the core reads its base and the files that changed (quick).
    func reloadValidations() {
        guard let validations = try? core?.validations() else { return }
        if wrapUp.validations != validations { wrapUp.validations = validations }
    }
}
