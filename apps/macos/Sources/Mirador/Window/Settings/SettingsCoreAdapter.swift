import Foundation
import MiradorCore
import WebKit

/// Réglages › Clés API, Choix du projet, Dictée and Stockage on the real app: what `SettingsModel`
/// asks, answered by the core (`ffi/src/keys.rs`, `ffi/src/storage.rs`). Saving a key waits on its service (network) and the keychain
/// may ask the user first: those calls run off the main thread.
extension AppModel {
    /// Linear's connection, for Intégrations: the core's last reading.
    var linearConnection: LinearKeyStatus? { linear.keyStatus }

    var linearConnections: [LinearConnectionView] { linear.connections }

    func removeLinearKey(_ id: String) async -> String? {
        guard let core else { return nil }
        let result = await Task.detached { Result { try core.removeLinearKey(id: id) } }.value
        refresh()
        if case .failure(let error) = result { return coreErrorMessage(error) }
        return nil
    }

    /// No network, no keychain on the core's side (it read the keys in the background once);
    /// off the main thread all the same.
    func loadEditors() async -> [EditorView] {
        guard let core else { return [] }
        return await Task.detached { core.editors() }.value
    }

    /// Réglages › Outils d’IA: a few `stat` calls in the core (the `PATH`, the apps folders).
    func loadAiTools() async -> [AiToolView] {
        guard let core else { return [] }
        return await Task.detached { core.aiTools() }.value
    }

    func apiKeys() async -> [ApiKeyView] {
        guard let core else { return [] }
        return await Task.detached { core.apiKeys() }.value
    }

    func openRouterModels() async -> OpenRouterList {
        guard let core else { return OpenRouterList(error: tr("Le cœur de Mirador n’a pas démarré.")) }
        let result = await Task.detached { Result { try core.openrouterModels() } }.value
        switch result {
        case .success(let choices): return OpenRouterList(choices: choices)
        case .failure(let error): return OpenRouterList(error: coreErrorMessage(error))
        }
    }

    var openRouterLimit: Int { core.map { Int($0.openrouterModelsLimit()) } ?? 0 }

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

    /// Réglages › Stockage: the core walks Mirador's folders, WebKit's cache and Claude Code's
    /// conversations (gigabytes), off the main thread.
    func storageReport() async -> StorageReport? {
        guard let core else { return nil }
        let cacheDir = Self.webCacheFolder?.path
        return await Task.detached { core.storageReport(cacheDir: cacheDir) }.value
    }

    /// « Vider » : the core empties the pasted images; WebKit empties its own cache (it owns
    /// those files: never deleted by hand).
    func clearStorage(_ kind: StorageKind) async -> String? {
        switch kind {
        case .chatImages:
            guard let core else { return tr("Le cœur de Mirador n’a pas démarré.") }
            let result = await Task.detached { Result { try core.clearChatImages() } }.value
            if case .failure(let error) = result { return coreErrorMessage(error) }
            return nil
        case .cache:
            await WKWebsiteDataStore.default().removeData(ofTypes: Self.webCacheTypes, modifiedSince: .distantPast)
            return nil
        case .history, .claudeConversations:
            return nil
        }
    }

    /// Where WebKit keeps the web views' cache (Linear's page): `Caches/<bundle id>` of the
    /// user's Library. nil outside the app bundle (no identifier, no cache row).
    static var webCacheFolder: URL? {
        guard let id = Bundle.main.bundleIdentifier,
              let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask).first
        else { return nil }
        return caches.appendingPathComponent(id, isDirectory: true)
    }

    /// The cache only: cookies and local storage stay, so Linear stays signed in (« Effacer la
    /// connexion », on the Linear page, removes those).
    static let webCacheTypes: Set<String> = [
        WKWebsiteDataTypeDiskCache,
        WKWebsiteDataTypeMemoryCache,
        WKWebsiteDataTypeFetchCache,
        WKWebsiteDataTypeOfflineWebApplicationCache,
    ]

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
