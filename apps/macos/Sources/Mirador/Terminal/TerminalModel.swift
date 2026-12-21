import AppKit
import MiradorCore
import Observation
import SwiftUI

// « Terminal » (core `terminals`): the user's own shell beside a session, in its project or its
// copy, to run a server or the tests by hand. The core holds the shells; this side draws them
// and sends the keys. The agent does not see them, and Mirador types nothing in them.

/// Owned by `AppModel`: which conversations show their terminals, and what they are.
@MainActor
@Observable
final class TerminalState {
    /// The conversations whose drawer is open.
    var opened: Set<String> = []
    /// Their terminals, as last read (the sessions of one copy share theirs).
    var lists: [String: [SessionTerminalView]] = [:]
    /// The one in front, by conversation; the last one opened when none was picked.
    var picked: [String: String] = [:]
    /// Why the last one did not open or close, by conversation.
    var errors: [String: String] = [:]
    /// A shell is starting there.
    var opening: Set<String> = []
    /// The core's number for the terminals open: the lists are read again when it changes.
    var revision: UInt64 = 0
    /// The drawer's height, kept across launches.
    var height: CGFloat = TerminalState.savedHeight {
        didSet { UserDefaults.standard.set(Double(height), forKey: Self.heightKey) }
    }
    /// The terminal the user just opened or picked: it takes the keyboard once on screen.
    @ObservationIgnored var takesKeyboard: String?
    /// The views on screen, told when their terminal writes.
    @ObservationIgnored let screens = NSHashTable<ShellScreen>.weakObjects()
    @ObservationIgnored var lines: [String: any ShellLine] = [:]

    static let minHeight: CGFloat = 120
    private static let heightKey = "chat.terminalHeight"
    private static var savedHeight: CGFloat {
        let saved = UserDefaults.standard.double(forKey: heightKey)
        return saved >= minHeight ? saved : 260
    }

    /// The terminal in front in a conversation.
    func front(of sessionId: String) -> SessionTerminalView? {
        let list = lists[sessionId] ?? []
        return list.first { $0.id == picked[sessionId] } ?? list.last
    }

    /// `id` wrote something.
    func draw(_ id: String) {
        for screen in screens.allObjects where screen.line.id == id { screen.drawNew() }
    }
}

/// What the drawer and its button call. `AppModel` provides it; the previews show samples.
@MainActor
protocol TerminalModel: AnyObject {
    var terminals: TerminalState { get }
    func readTerminals(of sessionId: String) async
    func openTerminal(for sessionId: String) async
    func closeTerminal(_ id: String, of sessionId: String) async
    func line(to id: String) -> (any ShellLine)?
}

extension TerminalModel {
    /// Opens or folds the drawer; opened on nothing, a first shell starts. Returns whether it is
    /// open.
    @discardableResult
    func toggleTerminals(of sessionId: String) -> Bool {
        if terminals.opened.remove(sessionId) != nil { return false }
        terminals.opened.insert(sessionId)
        terminals.errors[sessionId] = nil
        Task {
            await readTerminals(of: sessionId)
            if let front = terminals.front(of: sessionId) {
                pickTerminal(front.id, of: sessionId)
            } else {
                await openTerminal(for: sessionId)
            }
        }
        return true
    }

    func pickTerminal(_ id: String, of sessionId: String) {
        terminals.takesKeyboard = id
        terminals.picked[sessionId] = id
        for screen in terminals.screens.allObjects where screen.line.id == id { screen.takeKeyboardIfAsked() }
    }
}

extension AppModel: TerminalModel {
    /// At start, once the core runs.
    func followTerminals() {
        core?.setTerminalListener(listener: OutputListener { [weak self] id in
            Task { @MainActor in self?.terminals.draw(id) }
        })
    }

    /// Called with every new state: quick, the lists are read only when a terminal came or went.
    func reloadTerminals() {
        guard let revision = core?.terminalsRevision(), revision != terminals.revision else { return }
        terminals.revision = revision
    }

    func readTerminals(of sessionId: String) async {
        guard let core else { return }
        let list = await Task.detached { core.sessionTerminals(sessionId: sessionId) }.value
        guard !Task.isCancelled else { return }
        let had = !(terminals.lists[sessionId] ?? []).isEmpty
        if terminals.lists[sessionId] ?? [] != list { terminals.lists[sessionId] = list }
        // `exit` in the last one folds the drawer.
        if had, list.isEmpty, !terminals.opening.contains(sessionId) { terminals.opened.remove(sessionId) }
    }

    func openTerminal(for sessionId: String) async {
        guard let core, terminals.opening.insert(sessionId).inserted else { return }
        terminals.errors[sessionId] = nil
        // Its view tells the real size as soon as it is laid out.
        let result = await Task.detached {
            Result { try core.openSessionTerminal(sessionId: sessionId, rows: 16, cols: 100) }
        }.value
        switch result {
        case .success(let id):
            await readTerminals(of: sessionId)
            pickTerminal(id, of: sessionId)
        case .failure(let error):
            terminals.errors[sessionId] = coreErrorMessage(error)
        }
        terminals.opening.remove(sessionId)
    }

    func closeTerminal(_ id: String, of sessionId: String) async {
        guard let core else { return }
        let failure: String? = await Task.detached {
            do {
                try core.closeTerminal(id: id)
                return nil
            } catch {
                return coreErrorMessage(error)
            }
        }.value
        terminals.errors[sessionId] = failure
        if failure == nil { terminals.lines[id] = nil }
        await readTerminals(of: sessionId)
    }

    func line(to id: String) -> (any ShellLine)? {
        if let line = terminals.lines[id] { return line }
        guard let core else { return nil }
        let line = CoreShellLine(core: core, id: id)
        terminals.lines[id] = line
        return line
    }
}

/// Receives the core's notices of output, from any thread.
private final class OutputListener: TerminalListener, @unchecked Sendable {
    private let onOutput: @Sendable (String) -> Void

    init(_ onOutput: @escaping @Sendable (String) -> Void) { self.onOutput = onOutput }

    func terminalWrote(id: String) { onOutput(id) }
}

/// What a terminal's view reads and writes.
protocol ShellLine: Sendable {
    var id: String { get }
    /// What the shell wrote after `from`; nil once it is closed.
    func output(from: UInt64?) -> TerminalOutput?
    func write(_ bytes: [UInt8])
    func resize(rows: Int, cols: Int)
}

/// The keys go to the core in the order they are typed, off the main thread: a program that
/// does not read them makes only its own terminal wait.
private final class CoreShellLine: ShellLine {
    let id: String
    private let core: MiradorCore
    private let queue: DispatchQueue

    init(core: MiradorCore, id: String) {
        self.core = core
        self.id = id
        queue = DispatchQueue(label: "mirador.terminal", qos: .userInteractive)
    }

    func output(from: UInt64?) -> TerminalOutput? { core.terminalOutput(id: id, from: from) }

    // A shell that just ended takes nothing more: its tab says so.
    func write(_ bytes: [UInt8]) {
        queue.async { [core, id] in try? core.writeTerminal(id: id, bytes: Data(bytes)) }
    }

    func resize(rows: Int, cols: Int) {
        queue.async { [core, id] in
            try? core.resizeTerminal(id: id, rows: UInt16(clamping: rows), cols: UInt16(clamping: cols))
        }
    }
}

extension EnvironmentValues {
    /// Set by the main window and the detached chat's; nil elsewhere: no « Terminal ».
    @Entry var terminalModel: (any TerminalModel)?
}
