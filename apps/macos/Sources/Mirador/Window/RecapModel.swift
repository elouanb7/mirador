import MiradorCore
import Observation

/// « Activité »'s state, owned by `AppModel` so the day, week or month shown outlives the window:
/// the period asked for and the core's last reading of it.
@MainActor
@Observable
final class RecapState {
    var kind: RecapKind = .week
    /// 0 the current period, −1 the one before…
    var offset: Int32 = 0
    /// nil until the page has opened once (or without the core).
    var view: RecapView?
    /// The page is on screen: every change of the core reads the period again.
    @ObservationIgnored var isShown = false
}

/// What « Activité » reads and calls. `AppModel` provides it; the previews draw `RecapPage`
/// with sample values.
@MainActor
protocol RecapModel: AnyObject {
    var recap: RecapState { get }
    /// The page opens: the core reads the conversations that changed in the background (it tells
    /// the listener when the history grew), and the period is read at once from the base.
    func openRecap()
    func closeRecap()
    /// « Jour » / « Semaine » / « Mois » (offset 0), and the arrows.
    func showRecap(kind: RecapKind, offset: Int32)
}

extension AppModel: RecapModel {
    func openRecap() {
        recap.isShown = true
        core?.refreshRecap()
        reloadRecap()
    }

    func closeRecap() {
        recap.isShown = false
    }

    func showRecap(kind: RecapKind, offset: Int32) {
        recap.kind = kind
        recap.offset = min(offset, 0)
        reloadRecap()
    }

    /// Called with every new state while the page shows: the core only reads its base (quick).
    func reloadRecap() {
        guard recap.isShown, let core else { return }
        guard let view = try? core.recap(kind: recap.kind, offset: recap.offset) else { return }
        recap.offset = view.offset
        if recap.view != view { recap.view = view }
    }
}
