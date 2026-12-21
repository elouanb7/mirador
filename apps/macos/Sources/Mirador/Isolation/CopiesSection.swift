import MiradorCore
import SwiftUI

/// « Copies isolées » on a workspace's page: each copy a task was launched in, what it holds, its
/// preparation and the session there; « Ouvrir », « Intégrer », « Supprimer ». Nothing when
/// there is none.
struct CopiesSection: View {
    let workspaceId: Int64
    /// Milliseconds since 1970, for « il y a 5 min ».
    let now: Int64
    /// The workspace's sessions: a turn that ends changes what its copy holds.
    let sessions: [SessionView]
    var onOpenSession: (String) -> Void = { _ in }
    /// Above the section, when there is one.
    var spacing: CGFloat = 0

    @Environment(\.isolationModel) private var model
    @State private var copies: [CopyView] = []
    @State private var state = CopiesListState()
    /// « Préparer à nouveau » held while the user reads the project's commands.
    @State private var pendingCommands: PendingCopyCommands?

    /// Between two reads while the page shows: an agent commits without telling.
    private static let readInterval: Duration = .seconds(15)
    /// While a copy is prepared: its command and what it says.
    private static let preparingInterval: Duration = .seconds(1)

    var body: some View {
        // Always there, for its task, even with nothing to show.
        Group {
            if !copies.isEmpty || state.notice != nil {
                CopiesList(
                    copies: copies, now: now, state: state,
                    actions: CopyActions(
                        open: { copy in run(copy) { await open(copy) } },
                        integrate: { copy in run(copy) { await integrate(copy) } },
                        askToRemove: askToRemove,
                        confirm: { copy in run(copy) { await remove(copy, accepted: copy.loss) } },
                        cancel: { state.confirming = nil },
                        openSession: onOpenSession,
                        prepareAgain: prepareAgainAsking,
                        openLog: { copy in run(copy) { await openLog(copy) } },
                        removeWithoutTeardown: { copy in
                            run(copy) { await remove(copy, accepted: copy.loss, skipTeardown: true) }
                        }
                    )
                )
                .padding(.top, spacing)
            } else {
                Color.clear.frame(height: 0)
            }
        }
        .copyCommandsQuestion($pendingCommands, model: model) { state.notice = $0 }
        .task(id: ReadKey(workspaceId: workspaceId, states: sessions.map(\.state))) {
            while !Task.isCancelled {
                await read()
                let preparing = copies.contains { $0.preparation.state == .running }
                try? await Task.sleep(for: preparing ? Self.preparingInterval : Self.readInterval)
            }
        }
        .onChange(of: workspaceId) {
            copies = []
            state = CopiesListState()
        }
    }

    private struct ReadKey: Equatable {
        let workspaceId: Int64
        let states: [SessionState]
    }

    private func read() async {
        guard let model else { return }
        let shown = workspaceId
        let result = await model.copies(inWorkspace: shown)
        guard !Task.isCancelled, shown == workspaceId, case .success(let list) = result else { return }
        if copies != list { copies = list }
    }

    /// One action at a time on a copy; then what it changed is read.
    private func run(_ copy: CopyView, _ action: @escaping () async -> Void) {
        guard !state.busy.contains(copy.folder) else { return }
        state.busy.insert(copy.folder)
        state.errors[copy.folder] = nil
        state.notice = nil
        Task {
            await action()
            await read()
            state.busy.remove(copy.folder)
        }
    }

    private func open(_ copy: CopyView) async {
        state.errors[copy.folder] = await model?.openCopy(copy, in: workspaceId)
    }

    private func integrate(_ copy: CopyView) async {
        receive(await model?.integrateCopy(copy), of: copy)
    }

    /// What would be lost, or stopped, is read first; with neither, the click is enough.
    private func askToRemove(_ copy: CopyView) {
        if copy.loss == nil, copy.runningSentence == nil {
            run(copy) { await remove(copy, accepted: nil) }
        } else {
            state.errors[copy.folder] = nil
            state.confirming = copy.folder
        }
    }

    /// The project's commands are asked about first when they changed since the user confirmed
    /// them.
    private func prepareAgainAsking(_ copy: CopyView) {
        Task {
            let go = { run(copy) { await prepareAgain(copy) } }
            if let asked = await model?.copyCommandsToConfirm(copy: copy.folder) {
                pendingCommands = PendingCopyCommands(commands: asked, then: go)
            } else {
                go()
            }
        }
    }

    private func prepareAgain(_ copy: CopyView) async {
        state.errors[copy.folder] = await model?.prepareCopyAgain(copy.folder)
    }

    private func openLog(_ copy: CopyView) async {
        state.errors[copy.folder] = await model?.openCopyLog(copy.folder, in: workspaceId)
    }

    private func remove(_ copy: CopyView, accepted: CopyLossView?, skipTeardown: Bool = false) async {
        receive(await model?.removeCopy(copy, accepted: accepted, skipTeardown: skipTeardown), of: copy)
        // Work came in meanwhile: the question is asked again, with what would be lost now.
        if state.errors[copy.folder] == nil { state.confirming = nil }
    }

    private func receive(_ result: Result<String, ChatComposeError>?, of copy: CopyView) {
        switch result {
        case .success(let done): state.notice = done
        case .failure(let error): state.errors[copy.folder] = error.message
        case nil: break
        }
    }
}

/// What the list shows beside the copies.
struct CopiesListState: Equatable {
    /// The copy whose removal waits for a yes.
    var confirming: String?
    var busy: Set<String> = []
    /// Why the last action did nothing, by copy.
    var errors: [String: String] = [:]
    /// What the last one did.
    var notice: String?
}

struct CopyActions {
    var open: (CopyView) -> Void = { _ in }
    var integrate: (CopyView) -> Void = { _ in }
    var askToRemove: (CopyView) -> Void = { _ in }
    var confirm: (CopyView) -> Void = { _ in }
    var cancel: () -> Void = {}
    var openSession: (String) -> Void = { _ in }
    /// « Préparer à nouveau » after a preparation that failed or stopped.
    var prepareAgain: (CopyView) -> Void = { _ in }
    /// « Journal » : what the copy's commands said, in the editor.
    var openLog: (CopyView) -> Void = { _ in }
    /// « Supprimer sans le script de fin », after it failed.
    var removeWithoutTeardown: (CopyView) -> Void = { _ in }
}

/// The section from plain values (the previews draw it too).
struct CopiesList: View {
    let copies: [CopyView]
    let now: Int64
    var state = CopiesListState()
    var actions = CopyActions()

    var body: some View {
        ControlSection(title: tr("Copies isolées"), count: copies.isEmpty ? nil : copies.count) {
            VStack(alignment: .leading, spacing: Theme.Space.s2) {
                if !copies.isEmpty {
                    VStack(spacing: 0) {
                        ForEach(Array(copies.enumerated()), id: \.element.folder) { index, copy in
                            if index > 0 {
                                Rectangle().fill(Palette.line).frame(height: 1)
                            }
                            CopyRow(
                                copy: copy, now: now,
                                isConfirming: state.confirming == copy.folder,
                                isBusy: state.busy.contains(copy.folder),
                                error: state.errors[copy.folder],
                                actions: actions
                            )
                        }
                    }
                    .controlPanel()
                }
                if let notice = state.notice {
                    HelpText(notice)
                }
            }
        }
    }
}

/// A copy: its request, its branch, what it holds, its session; its three buttons.
private struct CopyRow: View {
    let copy: CopyView
    let now: Int64
    let isConfirming: Bool
    let isBusy: Bool
    let error: String?
    let actions: CopyActions

    /// The least the words need beside the buttons.
    private static let wordsWidth: CGFloat = 340

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s3) {
            // On a narrow page the buttons go under the words, which keep the whole width.
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .center, spacing: Theme.Space.s4) {
                    words
                        .frame(minWidth: Self.wordsWidth, idealWidth: Self.wordsWidth, maxWidth: .infinity, alignment: .leading)
                    if isBusy { BusyIndicator() }
                    buttons
                }
                VStack(alignment: .leading, spacing: Theme.Space.s3) {
                    words
                        .frame(idealWidth: 0, maxWidth: .infinity, alignment: .leading)
                    HStack(spacing: Theme.Space.s3) {
                        buttons
                        if isBusy { BusyIndicator() }
                    }
                }
            }
            if copy.preparation.state != .ready {
                preparation
            }
            if let failed = copy.teardownFailed {
                teardownFailed(failed)
            }
            if isConfirming, !asked.isEmpty {
                confirmation
            }
            if let error {
                Text(error)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.danger)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.horizontal, Theme.Space.s4)
        .padding(.vertical, Theme.Space.s3)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(copy.title)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: Theme.Space.s1) {
            Text(copy.title)
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(Palette.ink)
                .lineLimit(1)
            HStack(spacing: Theme.Space.s2) {
                Text(copy.branch)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(Palette.ink2)
                    .lineLimit(1)
                    .truncationMode(.middle)
                Text(started)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .layoutPriority(1)
            }
            .help(copy.folderLabel)
            HStack(spacing: Theme.Space.s2) {
                if let session = copy.session {
                    Button { actions.openSession(session.sessionId) } label: {
                        HStack(spacing: 6) {
                            StateGlyph(state: session.state, size: 11)
                            Text(session.stateLabel)
                                .font(.system(size: 12))
                                .foregroundStyle(session.state == .waiting ? Palette.signalText : Palette.ink2)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .pointerStyle(.link)
                    .fixedSize()
                    .help(tr("Voir la conversation : \(session.title)"))
                    Text(verbatim: "·")
                        .font(.system(size: 12))
                        .foregroundStyle(Palette.ink3)
                        .accessibilityHidden(true)
                }
                Text(copy.stateLabel)
                    .font(.system(size: 12))
                    .foregroundStyle(Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    /// « depuis main · il y a 5 min · Ports 41000 à 41009 ».
    private var started: String {
        let since = tr("depuis \(copy.base) · \(timeAgo(nowMs: now, atMs: copy.createdAt))")
        guard let ports = copy.portsLabel else { return since }
        return "\(since) · \(ports)"
    }

    /// The command running and what it said last; or why it failed, « Préparer à nouveau ».
    private var preparation: some View {
        let isRunning = copy.preparation.state == .running || copy.preparation.state == .runningElsewhere
        return VStack(alignment: .leading, spacing: Theme.Space.s1) {
            HStack(alignment: .center, spacing: Theme.Space.s2) {
                if isRunning { BusyIndicator(size: 10) }
                Text(copy.preparation.sentence)
                    .font(.system(size: 12))
                    .foregroundStyle(copy.preparation.state == .failed ? Palette.danger : Palette.ink2)
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled)
                Spacer(minLength: Theme.Space.s2)
                if copy.preparation.log != nil {
                    Button(tr("Journal")) { actions.openLog(copy) }
                        .buttonStyle(.window(.quiet, size: .sm))
                        .help(tr("Ce que les commandes de préparation ont écrit"))
                }
                if !isRunning {
                    Button(tr("Préparer à nouveau")) { actions.prepareAgain(copy) }
                        .buttonStyle(.window(.secondary, size: .sm))
                        .help(tr("Recopier les fichiers ignorés et relancer les commandes de préparation"))
                }
            }
            if isRunning, !copy.preparation.lastLine.isEmpty {
                Text(copy.preparation.lastLine)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(Palette.ink3)
                    .lineLimit(1)
                    .truncationMode(.middle)
            }
        }
        .disabled(isBusy)
    }

    private func teardownFailed(_ reason: String) -> some View {
        HStack(spacing: Theme.Space.s3) {
            Text(reason)
                .font(.system(size: 12))
                .foregroundStyle(Palette.danger)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .textSelection(.enabled)
            Button(tr("Supprimer sans le script de fin")) { actions.removeWithoutTeardown(copy) }
                .buttonStyle(.window(.deny, size: .sm))
                .fixedSize()
                .disabled(isBusy || (copy.loss != nil && !isConfirming))
                .help(copy.loss == nil
                    ? tr("Supprimer la copie sans relancer son script de fin")
                    : tr("Cliquer d’abord sur « Supprimer » : ce qui serait perdu est demandé avant"))
        }
    }

    private var buttons: some View {
        HStack(spacing: Theme.Space.s2) {
            Button(tr("Ouvrir")) { actions.open(copy) }
                .buttonStyle(.window(.secondary, size: .sm))
                .help(tr("Ouvrir la copie dans l’éditeur"))
            Button(tr("Intégrer")) { actions.integrate(copy) }
                .buttonStyle(.window(.secondary, size: .sm))
                .disabled(copy.cannotIntegrate != nil)
                .help(copy.cannotIntegrate ?? tr("Fusionner \(copy.branch) dans \(copy.base), dans le projet. Rien n’est poussé."))
            Button(tr("Supprimer")) { actions.askToRemove(copy) }
                .buttonStyle(.window(.secondary, size: .sm))
                .disabled(isConfirming)
                .help(tr("Supprimer le dossier de la copie et sa branche, y compris les fichiers ignorés par git"))
        }
        .fixedSize()
        .disabled(isBusy)
    }

    /// What goes with the copy.
    private var asked: String {
        [copy.loss?.sentence, copy.runningSentence].compactMap(\.self).joined(separator: " ")
    }

    private var confirmation: some View {
        HStack(spacing: Theme.Space.s3) {
            Text(asked)
                .font(.system(size: 13))
                .foregroundStyle(Palette.ink)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: Theme.Space.s2) {
                Button(tr("Annuler"), action: actions.cancel)
                    .buttonStyle(.window(.secondary, size: .sm))
                Button(copy.loss == nil ? tr("Supprimer") : tr("Supprimer définitivement")) { actions.confirm(copy) }
                    .buttonStyle(.window(.deny, size: .sm))
            }
            .fixedSize()
            .disabled(isBusy)
        }
        .padding(.top, Theme.Space.s3)
        .overlay(alignment: .top) {
            Rectangle().fill(Palette.line).frame(height: 1)
        }
    }
}
