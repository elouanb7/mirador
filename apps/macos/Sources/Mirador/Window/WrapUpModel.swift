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
    @ObservationIgnored fileprivate var isReadingWork = false

    var leftCount: Int { validations.reduce(0) { $0 + Int($1.leftCount) } }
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
    func setValidated(_ item: ValidationItemView, in group: ValidationGroupView, _ validated: Bool)
}

extension AppModel: WrapUpModel {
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
