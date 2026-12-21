import AppKit
import MiradorCore
import SwiftUI

/// « Copies isolées » (core `isolation`): a task launched in a copy of its project once the copy
/// is prepared, and the copies a workspace's page lists. Each call follows a click of the user's.
@MainActor
protocol IsolationModel: AnyObject {
    /// The project's repositories where a copy can be made; none when it has no git repository.
    func copySources(_ workspaceId: Int64) async -> [CopySourceView]
    /// Why a new task of this project starts in a copy unless the user says otherwise; nil when
    /// it starts in the project.
    func copyByDefault(_ workspaceId: Int64, mode: PermissionModeKind?) async -> String?
    /// What the settings of a repository ask of its copies.
    func copySettings(_ repository: String) async -> CopySettingsView?
    /// « Réglage du projet » / « Réglage personnel » : made when missing, opened in the editor.
    /// Nil, or why it did not open.
    func openCopySettings(_ repository: String, in workspaceId: Int64, personal: Bool) async -> String?
    /// The commands a file of the repository asks its copies to run, while the user has not
    /// confirmed them as they are; nil: nothing to ask.
    func copyCommandsToConfirm(repository: String) async -> CopyCommandsView?
    /// The same for « Préparer à nouveau » on a copy: its repository's.
    func copyCommandsToConfirm(copy folder: String) async -> CopyCommandsView?
    /// « Lancer les commandes » : remembered for the repository. Nil, or why it was not.
    func confirmCopyCommands(_ commands: CopyCommandsView) async -> String?
    /// « Lancer » in a copy, first half: the copy, its request, its preparation started.
    func makeCopy(
        for task: CopyTask, in workspaceId: Int64, copy: CopyChoice, suggested: Int64?, place: CopyPlace
    ) async -> Result<CopyForTask, ChatComposeError>
    /// Second half, in the editor (the project's, or `editor` picked in « Lancer »'s menu): once
    /// the copy is ready (unless not `wait`), it opens with the request filled in (the user
    /// sends it).
    func launchInCopy(
        _ made: CopyForTask, in workspaceId: Int64, editor: EditorView?, wait: Bool
    ) async -> Result<CopyLaunch, ChatComposeError>
    /// Second half, in Mirador: once the copy is ready (unless not `wait`), the new session's id.
    func launchHostedInCopy(
        _ made: CopyForTask, choice: ChatSessionChoice, wait: Bool
    ) async -> Result<String, ChatComposeError>
    func copyPreparation(_ folder: String) async -> CopyPreparationView?
    func cancelCopyPreparation(_ folder: String) async
    /// Nil, or why it did not start again.
    func prepareCopyAgain(_ folder: String) async -> String?
    /// A copy made for a task that did not go: taken back, unless work would be lost.
    func discardCopy(_ folder: String) async
    /// Nil, or why it did not open.
    func openCopyLog(_ folder: String, in workspaceId: Int64) async -> String?
    func copies(inWorkspace workspaceId: Int64) async -> Result<[CopyView], ChatComposeError>
    /// Nil, or why it did not open.
    func openCopy(_ copy: CopyView, in workspaceId: Int64) async -> String?
    /// What was done, in a sentence.
    func integrateCopy(_ copy: CopyView) async -> Result<String, ChatComposeError>
    /// `accepted`: the loss the user read and confirmed; nil when nothing would be lost.
    /// `skipTeardown`: « Supprimer sans le script de fin », after it failed.
    func removeCopy(_ copy: CopyView, accepted: CopyLossView?, skipTeardown: Bool) async -> Result<String, ChatComposeError>
}

extension EnvironmentValues {
    @Entry var isolationModel: (any IsolationModel)? = nil
}

extension AppModel: IsolationModel {
    func copySources(_ workspaceId: Int64) async -> [CopySourceView] {
        guard let core else { return [] }
        return await Task.detached { (try? core.copySources(workspaceId: workspaceId)) ?? [] }.value
    }

    func copyByDefault(_ workspaceId: Int64, mode: PermissionModeKind?) async -> String? {
        guard let core else { return nil }
        return await Task.detached { core.copyByDefault(workspaceId: workspaceId, mode: mode) }.value
    }

    func copySettings(_ repository: String) async -> CopySettingsView? {
        guard let core else { return nil }
        return await Task.detached { core.copySettings(repository: repository) }.value
    }

    func openCopySettings(_ repository: String, in workspaceId: Int64, personal: Bool) async -> String? {
        let opened = await ask {
            try $0.openCopySettings(workspaceId: workspaceId, repository: repository, personal: personal)
        }
        guard case .failure(let error) = opened else { return nil }
        return error.message
    }

    func copyCommandsToConfirm(repository: String) async -> CopyCommandsView? {
        guard let core else { return nil }
        return await Task.detached { core.copyCommandsToConfirm(repository: repository) }.value
    }

    func copyCommandsToConfirm(copy folder: String) async -> CopyCommandsView? {
        guard let core else { return nil }
        return await Task.detached { core.copyCommandsToConfirmForCopy(folder: folder) }.value
    }

    func confirmCopyCommands(_ commands: CopyCommandsView) async -> String? {
        let confirmed = await ask {
            try $0.confirmCopyCommands(
                repository: commands.repository, setup: commands.setup, teardown: commands.teardown)
        }
        guard case .failure(let error) = confirmed else { return nil }
        return error.message
    }

    func makeCopy(
        for task: CopyTask, in workspaceId: Int64, copy: CopyChoice, suggested: Int64?, place: CopyPlace
    ) async -> Result<CopyForTask, ChatComposeError> {
        await ask {
            try $0.makeCopyForTask(
                workspaceId: workspaceId, copy: copy, task: task, suggestedId: suggested, place: place)
        }
    }

    func launchInCopy(
        _ made: CopyForTask, in workspaceId: Int64, editor: EditorView?, wait: Bool
    ) async -> Result<CopyLaunch, ChatComposeError> {
        let launched = await ask {
            try $0.launchInCopy(
                workspaceId: workspaceId, folder: made.folder, request: made.request, editorId: editor?.id, wait: wait)
        }
        guard case .success(let launch) = launched else { return launched }
        // The request goes to the editor's window in front: never to another project's.
        guard await copyWindowIsInFront(launch) else {
            return .failure(ChatComposeError(message: tr(
                "La copie est prête, sur la page du workspace, mais sa fenêtre \(launch.editorName) ne s’est pas ouverte : la demande n’y est pas remplie.")))
        }
        let filled = await ask {
            try $0.fillCopyRequest(workspaceId: workspaceId, request: launch.request, editorId: editor?.id)
        }
        return filled.map { launch }
    }

    /// Waits for the window the editor opens on the copy (20 s at most), then for its extension
    /// to be ready. Without Accessibility the windows cannot be told apart: the editor has come
    /// to the front, and gets a little longer.
    private func copyWindowIsInFront(_ launch: CopyLaunch) async -> Bool {
        let deadline = Date().addingTimeInterval(20)
        while Date() < deadline {
            try? await Task.sleep(for: .milliseconds(250))
            if WindowRaiser.isTrusted {
                let isRaised = WindowRaiser.raiseEditorWindow(bundleIdentifier: launch.editorBundleIdentifier) { windows in
                    core?.editorWindowForCopy(folder: launch.folder, windows: windows.map(\.info)).map(Int.init)
                }
                if isRaised {
                    try? await Task.sleep(for: .milliseconds(900))
                    return true
                }
            } else if NSWorkspace.shared.frontmostApplication?.bundleIdentifier == launch.editorBundleIdentifier {
                try? await Task.sleep(for: .seconds(3))
                return true
            }
        }
        return false
    }

    func launchHostedInCopy(
        _ made: CopyForTask, choice: ChatSessionChoice, wait: Bool
    ) async -> Result<String, ChatComposeError> {
        await ask {
            try $0.launchHostedInCopy(folder: made.folder, request: made.request, choice: choice, wait: wait)
        }
    }

    func copyPreparation(_ folder: String) async -> CopyPreparationView? {
        guard let core else { return nil }
        return await Task.detached { core.copyPreparation(folder: folder) }.value
    }

    func cancelCopyPreparation(_ folder: String) async {
        guard let core else { return }
        await Task.detached { core.cancelCopyPreparation(folder: folder) }.value
    }

    func prepareCopyAgain(_ folder: String) async -> String? {
        let started = await ask { try $0.prepareCopyAgain(folder: folder) }
        guard case .failure(let error) = started else { return nil }
        return error.message
    }

    func discardCopy(_ folder: String) async {
        _ = await ask { $0.discardCopy(folder: folder) }
    }

    func openCopyLog(_ folder: String, in workspaceId: Int64) async -> String? {
        let opened = await ask { try $0.openCopyLog(workspaceId: workspaceId, folder: folder) }
        guard case .failure(let error) = opened else { return nil }
        return error.message
    }

    func copies(inWorkspace workspaceId: Int64) async -> Result<[CopyView], ChatComposeError> {
        guard let core else { return .success([]) }
        return await Self.answer(core) { try $0.workspaceCopies(workspaceId: workspaceId) }
    }

    func openCopy(_ copy: CopyView, in workspaceId: Int64) async -> String? {
        let opened = await ask { try $0.openCopy(workspaceId: workspaceId, folder: copy.folder) }
        guard case .failure(let error) = opened else { return nil }
        return error.message
    }

    func integrateCopy(_ copy: CopyView) async -> Result<String, ChatComposeError> {
        await ask { try $0.integrateCopy(folder: copy.folder) }
    }

    func removeCopy(_ copy: CopyView, accepted: CopyLossView?, skipTeardown: Bool) async -> Result<String, ChatComposeError> {
        await ask { try $0.removeCopy(folder: copy.folder, accepted: accepted, skipTeardown: skipTeardown) }
    }

    /// A core call that runs git, waits for a preparation or for the editor, off the main
    /// thread; then the interface reads again.
    private func ask<Answer: Sendable>(
        _ call: @escaping @Sendable (MiradorCore) throws -> Answer
    ) async -> Result<Answer, ChatComposeError> {
        guard let core else { return .failure(ChatComposeError(message: tr("Le cœur de Mirador n’a pas démarré."))) }
        let result = await Self.answer(core, call)
        refresh()
        return result
    }

    private static func answer<Answer: Sendable>(
        _ core: MiradorCore, _ call: @escaping @Sendable (MiradorCore) throws -> Answer
    ) async -> Result<Answer, ChatComposeError> {
        await Task.detached {
            do {
                return .success(try call(core))
            } catch {
                return .failure(ChatComposeError(message: coreErrorMessage(error)))
            }
        }.value
    }
}
