import AppKit
import MiradorCore
import SwiftUI

/// « Copies isolées » (core `isolation`): a task launched in a copy of its project, and the
/// copies a workspace's page lists. Each call follows a click of the user's.
@MainActor
protocol IsolationModel: AnyObject {
    /// The project's repositories where a copy can be made; none when it has no git repository.
    func copySources(_ workspaceId: Int64) async -> [CopySourceView]
    /// « Lancer », in a copy: the editor (the project's, or `editor` picked in « Lancer »'s menu)
    /// opens it with the request filled in (the user sends it).
    func launchInCopy(
        _ task: CopyTask, in workspaceId: Int64, copy: CopyChoice, suggested: Int64?, editor: EditorView?
    ) async -> Result<CopyLaunch, ChatComposeError>
    /// « Lancer dans Mirador », in a copy: the new session's id.
    func launchHostedInCopy(
        _ task: CopyTask, in workspaceId: Int64, copy: CopyChoice, suggested: Int64?, choice: ChatSessionChoice
    ) async -> Result<String, ChatComposeError>
    func copies(inWorkspace workspaceId: Int64) async -> Result<[CopyView], ChatComposeError>
    /// Nil, or why it did not open.
    func openCopy(_ copy: CopyView, in workspaceId: Int64) async -> String?
    /// What was done, in a sentence.
    func integrateCopy(_ copy: CopyView) async -> Result<String, ChatComposeError>
    /// `accepted`: the loss the user read and confirmed; nil when nothing would be lost.
    func removeCopy(_ copy: CopyView, accepted: CopyLossView?) async -> Result<String, ChatComposeError>
}

extension EnvironmentValues {
    @Entry var isolationModel: (any IsolationModel)? = nil
}

extension AppModel: IsolationModel {
    func copySources(_ workspaceId: Int64) async -> [CopySourceView] {
        guard let core else { return [] }
        return await Task.detached { (try? core.copySources(workspaceId: workspaceId)) ?? [] }.value
    }

    func launchInCopy(
        _ task: CopyTask, in workspaceId: Int64, copy: CopyChoice, suggested: Int64?, editor: EditorView?
    ) async -> Result<CopyLaunch, ChatComposeError> {
        let launched = await ask {
            try $0.launchInCopy(
                workspaceId: workspaceId, copy: copy, task: task, suggestedId: suggested, editorId: editor?.id)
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
        _ task: CopyTask, in workspaceId: Int64, copy: CopyChoice, suggested: Int64?, choice: ChatSessionChoice
    ) async -> Result<String, ChatComposeError> {
        await ask {
            try $0.launchHostedInCopy(
                workspaceId: workspaceId, copy: copy, task: task, suggestedId: suggested, choice: choice)
        }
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

    func removeCopy(_ copy: CopyView, accepted: CopyLossView?) async -> Result<String, ChatComposeError> {
        await ask { try $0.removeCopy(folder: copy.folder, accepted: accepted) }
    }

    /// A core call that runs git or waits for the editor, off the main thread; then the
    /// interface reads again.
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
