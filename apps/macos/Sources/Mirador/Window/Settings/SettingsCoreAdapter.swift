import Foundation
import MiradorCore

/// Réglages › Clés API, Choix du projet and Dictée on the real app: what `SettingsModel` asks, answered
/// by the core (`ffi/src/keys.rs`). Saving a key waits on its service (network) and the keychain
/// may ask the user first: those calls run off the main thread.
extension AppModel {
    /// Linear's connection, for Intégrations: the core's last reading.
    var linearConnection: LinearKeyStatus? { linear.keyStatus }

    /// No network, no keychain on the core's side (it read the keys in the background once);
    /// off the main thread all the same.
    func loadEditors() async -> [EditorView] {
        guard let core else { return [] }
        return await Task.detached { core.editors() }.value
    }

    func apiKeys() async -> [ApiKeyView] {
        guard let core else { return [] }
        return await Task.detached { core.apiKeys() }.value
    }

    func saveApiKey(_ kind: ApiKeyKind, key: String) async -> String? {
        guard let core else { return tr("Le cœur de Mirador n’a pas démarré.") }
        let result = await Task.detached { Result { try core.saveApiKey(kind: kind, key: key) } }.value
        refresh()
        switch result {
        case .success: return nil
        case .failure(let error): return coreErrorMessage(error)
        }
    }

    func retryApiKey(_ kind: ApiKeyKind) async {
        guard let core else { return }
        _ = await Task.detached { core.retryApiKey(kind: kind) }.value
        refresh()
    }

    func removeApiKey(_ kind: ApiKeyKind) async -> String? {
        guard let core else { return nil }
        let result = await Task.detached { Result { try core.removeApiKey(kind: kind) } }.value
        refresh()
        if case .failure(let error) = result { return coreErrorMessage(error) }
        return nil
    }

    /// In cascade order. The core knows whether Apple's model runs on this Mac: the app tells it
    /// at start (`setAppleModelAvailable`).
    func pickerSteps() async -> [PickerStepView] {
        guard let core else { return [] }
        return await Task.detached { core.pickerSteps() }.value
    }

    /// « Réponse proposée » : the core says what is sent where with the keys saved.
    func replySuggestionSetting() async -> ReplySuggestionSettingView? {
        guard let core else { return nil }
        return await Task.detached { core.replySuggestionSetting() }.value
    }

    /// Réglages › Dictée: the core says which engines can run with the keys saved.
    func dictationSetting() async -> DictationSettingView? {
        guard let core else { return nil }
        return await Task.detached { core.dictationSetting() }.value
    }

    func setPickerStep(_ step: PickerStepKind, enabled: Bool) {
        guard var next = settings else { return }
        switch step {
        case .keywords: return
        case .apple: next.pickerApple = enabled
        case .jev: next.pickerJev = enabled
        case .haiku: next.pickerHaiku = enabled
        case .ollama: next.pickerOllama = enabled
        }
        if next != settings { updateSettings(next) }
    }
}
