/// The previews' terminals: the « Terminal » button shows as in the app, none is open. The
/// terminals themselves are drawn by `TerminalCheck`, in a real window.
@MainActor
final class NoTerminals: TerminalModel {
    static let shared = NoTerminals()

    let terminals = TerminalState()

    func readTerminals(of sessionId: String) async {}
    func openTerminal(for sessionId: String) async {}
    func closeTerminal(_ id: String, of sessionId: String) async {}
    func line(to id: String) -> (any ShellLine)? { nil }
}
