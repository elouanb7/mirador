import Foundation
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « À relire » (ReviewPage.swift): a task with its three kinds of results, a comment on a
    /// line and one being written; a task still read whose agent wrote no closing lines; the page
    /// in a narrow window, and with nothing to review.
    @MainActor
    static func renderReviewPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let samples = ReviewSamples(data: data)
        try write("review-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .review, title: "À relire", height: 2_080) {
                ReviewPage(
                    sessions: samples.sessions, summaries: samples.summaries, selected: samples.sessions[0],
                    sheet: ReviewSamples.sheet, notes: ReviewSamples.notes, now: WindowSample.now,
                    draft: ReviewSamples.draft
                ).pageBody
            }
            .environment(\.writeLinearIssue) { _ in }
            .environment(\.fileOpener, ReviewSamples.opener)
            .environment(\.chatStaticRendering, true)
        }
        // The README's picture: the sheet as a window shows it, nothing noted yet.
        try write("review-window-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .review, title: "À relire", height: 1_120) {
                ReviewPage(
                    sessions: samples.sessions, summaries: samples.summaries, selected: samples.sessions[0],
                    sheet: ReviewSamples.sheet, now: WindowSample.now
                ).pageBody
            }
            .environment(\.fileOpener, ReviewSamples.opener)
        }
        try write("review-plain-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .review, title: "À relire", height: 860) {
                ReviewPage(
                    sessions: samples.sessions, summaries: samples.summaries, selected: samples.sessions[1],
                    sheet: ReviewSamples.plainSheet, notes: [ReviewSamples.notes[1]], now: WindowSample.now,
                    takesMessages: false
                ).pageBody
            }
            .environment(\.writeLinearIssue) { _ in }
            .environment(\.fileOpener, ReviewSamples.opener)
            .environment(\.chatStaticRendering, true)
        }
        try write("review-narrow-\(suffix).png", scheme: scheme, to: directory) {
            ReviewPage(
                sessions: samples.sessions, summaries: samples.summaries, selected: samples.sessions[0],
                sheet: ReviewSamples.sheet, now: WindowSample.now, startsNarrow: true
            ).pageBody
                .environment(\.fileOpener, ReviewSamples.opener)
                .frame(width: 560)
                .background(Palette.paper)
        }
        try write("review-empty-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .review, title: "À relire", height: 420) {
                ReviewPage(sessions: [], summaries: [:], selected: nil, sheet: nil, now: WindowSample.now).pageBody
            }
        }
    }
}

@MainActor
private struct ReviewSamples {
    let sessions: [SessionView]
    let summaries: [String: ReviewSummaryView]

    init(data: WindowSample) {
        sessions = data.snapshot.sessions.filter { $0.state == .review }
        var summaries: [String: ReviewSummaryView] = [:]
        for (index, session) in sessions.enumerated() {
            summaries[session.sessionId] = index == 0
                ? ReviewSummaryView(filesLabel: "5 fichiers modifiés", added: 84, removed: 12, checks: .failed, checksLabel: "Échec")
                : ReviewSummaryView(filesLabel: "1 fichier modifié", added: 3, removed: 1, checks: .passed, checksLabel: "Réussi")
        }
        self.summaries = summaries
    }

    private static func line(_ kind: DiffKind, _ number: UInt64?, _ text: String) -> DiffLineView {
        DiffLineView(kind: kind, text: text, number: number)
    }

    static let edited = [
        line(.hunk, nil, "@@ -12,4 +12,6 @@"),
        line(.context, 12, "export function total(lines: Line[]): number {"),
        line(.removed, 13, "  return lines.reduce((sum, line) => sum + line.price, 0)"),
        line(.added, 13, "  const cents = lines.reduce((sum, line) => sum + line.quantity * toCents(line.price), 0)"),
        line(.added, 14, "  return fromCents(cents)"),
        line(.context, 15, "}"),
    ]

    static let created = [line(.hunk, nil, "@@ -0,0 +1,64 @@")]
        + (1 ... 64).map { line(.added, $0, $0 % 8 == 0 ? "" : "  it(\"arrondit au centime, cas \($0)\", () => expect(total(sample[\($0)])).toBe(expected[\($0)]))") }

    static let sheet = ReviewSheetView(
        request: "Le total d’une facture est faux dès qu’une ligne a une quantité : corrige-le, calcule en centimes pour éviter les arrondis, et ajoute des tests.\n\nAu passage, garde le format à deux décimales dans l’export.",
        firstRequest: "Ajoute l’export CSV des factures du mois, avec le total par client.",
        report: "Le total multiplie maintenant la quantité et calcule en centimes.",
        done: "Total corrigé dans `invoice.ts`, calcul en centimes, 64 tests ajoutés.",
        toCheck: "Une facture réelle avec remise, dans l’export.",
        next: "Les avoirs suivent la même règle : à faire si tu confirmes.",
        checks: [
            ReviewCheckView(
                kindLabel: "Analyse du code", command: "npx eslint src", result: .failed, resultLabel: "Échec",
                proof: "✖ 2 problems (1 error, 1 warning)", notes: ["1 fichier modifié depuis"], time: "17:40"),
            ReviewCheckView(
                kindLabel: "Analyse du code", command: "npx tsc --noEmit -p tsconfig.json", result: .unknown,
                resultLabel: "Résultat inconnu", notes: ["Aucune erreur affichée, code de sortie non visible"], time: "17:44"),
            ReviewCheckView(
                kindLabel: "Tests", command: "npm test", folder: "packages/billing", result: .passed, resultLabel: "Réussi",
                proof: "Tests  128 passed (128)", notes: ["3 exécutions"], time: "17:46"),
        ],
        olderChecks: [
            ReviewCheckView(
                kindLabel: "Tests", command: "npx vitest run src/invoice.test.ts", result: .failed, resultLabel: "Échec",
                proof: "Tests  2 failed | 62 passed (64)", notes: ["2 fichiers modifiés depuis"], time: "17:31"),
        ],
        filesLabel: "5 fichiers modifiés",
        files: [
            ReviewFileView(name: "src/billing/invoice.ts", path: "/a/src/billing/invoice.ts", label: "Modifié 2 fois", added: 2, removed: 1, lines: edited),
            ReviewFileView(name: "src/billing/invoice.test.ts", path: "/a/src/billing/invoice.test.ts", label: "Créé", added: 64, removed: 0, lines: created),
            ReviewFileView(name: "src/export/csv.ts", path: "/a/src/export/csv.ts", label: "Modifié", added: 18, removed: 11, lines: created),
            ReviewFileView(name: "package-lock.json", path: "/a/package-lock.json", label: "Modifié", added: 0, removed: 0, lines: [], partial: true),
            ReviewFileView(name: "src/export/old-format.ts", path: "/a/src/export/old-format.ts", label: "Supprimé", added: 0, removed: 0, lines: [], partial: true, isThere: false),
        ],
        added: 84, removed: 12,
        notes: [
            "7 autres fichiers modifiés plus tôt dans la conversation.",
            "Une partie du travail a été confiée à d’autres agents : leurs modifications ne figurent pas ici.",
        ])

    static let plainSheet = ReviewSheetView(
        request: "Renomme le bouton « Valider » en « Enregistrer ».",
        firstRequest: nil,
        report: "C’est fait dans `VehicleForm.tsx`. Le libellé vient du fichier de traduction, donc l’anglais (« Save ») change aussi.",
        done: nil, toCheck: nil, next: nil,
        checks: [],
        filesLabel: "1 fichier modifié",
        files: [ReviewFileView(name: "src/VehicleForm.tsx", path: "/a/src/VehicleForm.tsx", label: "Modifié", added: 2, removed: 1, lines: edited)],
        added: 2, removed: 1)

    static let notes = [
        ReviewNote(file: "src/billing/invoice.ts", anchor: .init(edited[3]), text: "Et si la quantité est décimale (heures) ? Arrondis après la multiplication."),
        ReviewNote(file: "src/VehicleForm.tsx", text: "Vérifie aussi la page de modification."),
    ]

    static let opener = FileOpener(editor: "Cursor") { _, _ in }

    static let draft = ReviewNote(file: "src/billing/invoice.ts", anchor: .init(edited[4]), text: "")
}
