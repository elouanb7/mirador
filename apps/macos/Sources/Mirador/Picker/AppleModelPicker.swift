import Foundation
import FoundationModels

/// Asks Apple's on-device model which workspace a request belongs to (cahier des charges,
/// « Choix du projet par un petit modèle »). The core writes the instructions and the prompt;
/// this only runs the model, constrained to answer one of the given identifiers.
///
/// Checked on this Mac (docs/verifications.md, question 6): with a short reason asked before the
/// identifier, 4 to 5 right answers out of 5 in 0.6 to 1 s. The model's own confidence is not
/// used: it is always about 0.9, right or wrong. Its answer goes to the core's cascade
/// (`pickProject`), which preselects it only when the keywords agree. Off by default
/// (Réglages › Choix du projet).
enum AppleModelPicker {
    static var isAvailable: Bool {
        if case .available = SystemLanguageModel.default.availability { return true }
        return false
    }

    /// The chosen identifier, or nil when the model is unavailable or fails.
    static func pick(instructions: String, prompt: String, identifiers: [String]) async -> String? {
        guard isAvailable, !identifiers.isEmpty else { return nil }
        do {
            let root = DynamicGenerationSchema(name: "WorkspaceChoice", properties: [
                .init(name: "reason",
                      description: "One short sentence: which project matches the request, and why",
                      schema: DynamicGenerationSchema(type: String.self)),
                .init(name: "workspace",
                      schema: DynamicGenerationSchema(name: "WorkspaceId", anyOf: identifiers)),
            ])
            let schema = try GenerationSchema(root: root, dependencies: [])
            let session = LanguageModelSession(instructions: instructions)
            let response = try await session.respond(to: prompt, schema: schema)
            return try response.content.value(String.self, forProperty: "workspace")
        } catch {
            return nil
        }
    }
}
