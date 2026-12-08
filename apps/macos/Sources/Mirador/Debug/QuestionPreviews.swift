import AppKit
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// A question whose options carry a description and an ASCII preview, as Claude Code
    /// shows them.
    @MainActor
    static func renderQuestionPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        try write("window-question-details\(suffix).png", scheme: scheme, to: directory) {
            WindowRequestCard(
                request: WindowSample.detailedQuestion,
                client: "Atelier Nord",
                now: WindowSample.now,
                previewContext: .shown(WindowSample.detailedQuestionContext),
                onAction: { _ in }
            )
            .padding(Theme.Space.s8)
            .frame(width: 1100)
            .background(Palette.paper)
        }
        // The same question in the notch: descriptions, the preview below, « Autre réponse ».
        try write("notch-question-details\(suffix).png", scheme: scheme, to: directory) {
            RequestCard(
                request: WindowSample.detailedQuestion,
                now: WindowSample.now,
                previewContext: .shown(WindowSample.detailedQuestionContext)
            )
            .environment(\.colorScheme, .dark)
            .frame(width: Theme.Size.notchWidthMax - 2 * Theme.Space.s3)
            .padding(Theme.Space.s3)
            .background(Palette.notchBg)
        }

        // Three questions, one tab each: « Pertes » answered, « Seuil » shown with a box ticked
        // (not recorded yet), « Lien » waiting; « Envoyer les réponses » stays off.
        let started = WindowSample.tabsInProgress
        // All three answered, back on « Pertes »: its option checked, « Envoyer les réponses » on.
        let complete = WindowSample.tabsComplete
        for (name, state) in [("tabs", started), ("tabs-complete", complete)] {
            try write("window-question-\(name)\(suffix).png", scheme: scheme, to: directory) {
                WindowRequestCard(
                    request: WindowSample.tabbedQuestions,
                    client: "Atelier Nord",
                    now: WindowSample.now,
                    previewQuestions: state,
                    onAction: { _ in }
                )
                .padding(Theme.Space.s8)
                .frame(width: 1100)
                .background(Palette.paper)
            }
            try write("notch-question-\(name)\(suffix).png", scheme: scheme, to: directory) {
                RequestCard(
                    request: WindowSample.tabbedQuestions,
                    now: WindowSample.now,
                    previewQuestions: state
                )
                .environment(\.colorScheme, .dark)
                .frame(width: Theme.Size.notchWidthMax - 2 * Theme.Space.s3)
                .padding(Theme.Space.s3)
                .background(Palette.notchBg)
            }
        }
    }
}

extension WindowSample {
    /// Three questions in one request, as « Pertes · Seuil · Lien ».
    static let tabbedQuestions = RequestView(
        id: 41,
        kind: .question,
        label: "Kiosque · Atelier de tuiles",
        workspaceId: 2,
        project: "Kiosque",
        session: "Atelier de tuiles",
        sentence: "Claude pose 3 questions.",
        detail: nil,
        questions: [
            QuestionView(
                question: "Faut-il prévenir avant qu’un changement de modèle efface l’image d’une tuile ?",
                header: "Pertes",
                options: ["Prévenir s’il y a une perte", "Ne jamais prévenir", "Griser ce qui ferait perdre"],
                multiSelect: false
            ),
            QuestionView(
                question: "À partir de quelles tailles la bande remplace-t-elle la tuile ?",
                header: "Seuil",
                options: ["Téléphone", "Tablette", "Borne en portrait"],
                multiSelect: true
            ),
            QuestionView(
                question: "Où mène le lien d’une bande sans destination ?",
                header: "Lien",
                options: ["Vers l’accueil", "Nulle part, la bande reste inerte"],
                multiSelect: false
            ),
        ],
        rules: [],
        fromSubagent: false,
        receivedAt: now - 2 * minute,
        sessionId: "s5",
        callsign: workspaceCallsign(name: "Kiosque", client: "Atelier Nord")
    )

    /// « Pertes » answered, « Seuil » shown with « Téléphone » ticked, « Lien » waiting.
    static var tabsInProgress: QuestionFlowState {
        var state = QuestionFlowState(questions: tabbedQuestions.questions)
        state.choose("Prévenir s’il y a une perte")
        state.toggle("Téléphone")
        return state
    }

    /// Every question answered (« Lien » by a free answer), back on « Pertes ».
    static var tabsComplete: QuestionFlowState {
        var state = tabsInProgress
        state.toggle("Tablette")
        state.confirm()
        state.setOther("Vers la page du kiosque")
        state.confirm()
        state.show(0)
        return state
    }
}

extension WindowSample {
    /// What Claude wrote before asking, as the core returns it.
    static let detailedQuestionContext = """
    J’ai relu l’atelier : les tuiles **photo** gardent une image, les **bandes** une flèche et un style de bouton. Passer de l’une à l’autre efface ce que l’autre famille n’a pas.

    Avant de coder le changement de modèle, une question sur ce qu’on fait de ces pertes.
    """

    /// Options with an explanation each, and previews for the first two.
    static let detailedQuestion = RequestView(
        id: 40,
        kind: .question,
        label: "Kiosque · Atelier de tuiles",
        workspaceId: 2,
        project: "Kiosque",
        session: "Atelier de tuiles",
        sentence: "Claude pose une question.",
        detail: nil,
        questions: [
            QuestionView(
                question: "Passer une tuile en bande efface ce que l’autre famille n’a pas, comme l’image d’une tuile photo. L’atelier n’a pas de bouton « Annuler ». Faut-il prévenir avant ?",
                header: "Pertes",
                options: ["Prévenir s’il y a une perte", "Ne jamais prévenir", "Griser ce qui ferait perdre"],
                multiSelect: false,
                details: [
                    QuestionOptionView(
                        label: "Prévenir s’il y a une perte",
                        description: "Une confirmation qui dit ce qui sera retiré, seulement quand quelque chose se perd. Pour : rien ne disparaît par surprise. Contre : un clic de plus dans ces cas-là.",
                        preview: """
                        ┌──────────────────────────────────────┐
                        │ Passer en bande ?                    │
                        │                                      │
                        │ L’image de la tuile sera retirée.    │
                        │                                      │
                        │            [ Annuler ] [ Continuer ] │
                        └──────────────────────────────────────┘
                        """
                    ),
                    QuestionOptionView(
                        label: "Ne jamais prévenir",
                        description: "On change directement, comme aujourd’hui. Pour : rapide. Contre : une image retirée doit être reposée à la main.",
                        preview: """
                        [ Tuile ▾ ]  →  [ Bande ▾ ]
                        (l’image disparaît sans message)
                        """
                    ),
                    QuestionOptionView(
                        label: "Griser ce qui ferait perdre",
                        description: "Les modèles qui effaceraient quelque chose sont grisés, avec un « ? ». Pour : aucune perte possible. Contre : il faut d’abord retirer l’image à la main.",
                        preview: nil
                    ),
                ]
            ),
        ],
        rules: [],
        fromSubagent: false,
        receivedAt: now - 3 * minute,
        sessionId: "s5",
        callsign: workspaceCallsign(name: "Kiosque", client: "Atelier Nord")
    )
}
