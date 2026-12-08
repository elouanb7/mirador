// Check 6: Apple's on-device model (Foundation Models) picks a workspace from a list.
//
// Uses DynamicGenerationSchema instead of the @Generable macro: the macro plugin ships
// with Xcode 26 only, and the workspace list is runtime data anyway.
//
//     swiftc -parse-as-library -O scripts/verifs/apple_model.swift -o /tmp/apple_model && /tmp/apple_model
import Foundation
import FoundationModels

@main
struct AppleModelCheck {
    static let workspaces: [(id: String, summary: String)] = [
        ("boutique-en-ligne", "boutique Nuxt, paiement Stripe, catalogue produits"),
        ("api-facturation", "API Rust, factures, TVA, export comptable"),
        ("site-vitrine", "site Astro statique d'une agence"),
        ("app-mobile", "app Flutter de réservation de cours"),
        ("outil-interne", "back-office Laravel, gestion des congés"),
    ]
    // Expected answer for each request, to score the run.
    static let requests: [(text: String, expected: String)] = [
        ("Corrige le calcul de la TVA sur les avoirs", "api-facturation"),
        ("Ajoute un créneau de réservation le samedi matin", "app-mobile"),
        ("Le bouton payer ne marche plus sur la fiche produit", "boutique-en-ligne"),
        ("Mets à jour les mentions légales de l'agence", "site-vitrine"),
        ("Les demandes de congés validées n'envoient plus d'email", "outil-interne"),
    ]

    static func main() async {
        let model = SystemLanguageModel.default
        print("availability:", model.availability)
        guard case .available = model.availability else { return }
        do {
            for withReason in [false, true] {
                print(withReason ? "\nwith a reason field first:" : "\nworkspace + confidence only:")
                try await run(schema: schema(withReason: withReason))
            }
        } catch {
            print("error:", error)
        }
    }

    static func schema(withReason: Bool) throws -> GenerationSchema {
        var properties: [DynamicGenerationSchema.Property] = []
        if withReason {
            properties.append(.init(
                name: "reason",
                description: "One short sentence: which project description matches the request, and why",
                schema: DynamicGenerationSchema(type: String.self)))
        }
        properties.append(.init(
            name: "workspace",
            schema: DynamicGenerationSchema(name: "WorkspaceId", anyOf: workspaces.map(\.id))))
        properties.append(.init(
            name: "confidence",
            description: "Confidence between 0 and 1",
            schema: DynamicGenerationSchema(type: Double.self)))
        let root = DynamicGenerationSchema(name: "WorkspaceChoice", properties: properties)
        return try GenerationSchema(root: root, dependencies: [])
    }

    static func run(schema: GenerationSchema) async throws {
        let instructions = "Tu choisis dans quel projet une demande de développement doit être lancée."
        let list = workspaces.map { "- \($0.id) : \($0.summary)" }.joined(separator: "\n")
        var correct = 0
        for request in requests {
            let session = LanguageModelSession(instructions: instructions)
            let start = Date()
            let response = try await session.respond(to: "Projets :\n\(list)\n\nDemande : \(request.text)", schema: schema)
            let elapsed = Date().timeIntervalSince(start)
            let picked = try response.content.value(String.self, forProperty: "workspace")
            let confidence = try response.content.value(Double.self, forProperty: "confidence")
            let ok = picked == request.expected
            if ok { correct += 1 }
            print(String(format: "%@ %.2fs  %@ -> %@ (%.2f)", ok ? "ok  " : "MISS", elapsed, request.text, picked, confidence))
        }
        print("score: \(correct)/\(requests.count)")
    }
}
