import Foundation
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « Suivi » (WrapUpPage.swift): three projects to validate (a long item cut to three
    /// lines, one already ticked), a repository with a worktree and branches to push; then the
    /// page with nothing left, and while git is being read.
    @MainActor
    static func renderWrapUpPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WrapUpSamples.now
        try write("wrapup-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .wrapUp, title: "Suivi", height: 1080) {
                WrapUpPage(
                    validations: WrapUpSamples.validations, work: WrapUpSamples.work,
                    pullRequests: WrapUpSamples.pullRequests, now: now
                ).pageBody
            }
            .environment(\.writeLinearIssue) { _ in }
        }
        // One merged from here, its copy to delete; one GitHub refused to merge.
        try write("wrapup-merged-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .wrapUp, title: "Suivi", height: 640) {
                WrapUpPage(
                    validations: [], work: [], pullRequests: WrapUpSamples.pullRequests, merged: WrapUpSamples.merged,
                    mergeErrors: WrapUpSamples.mergeErrors, now: now
                ).pageBody
            }
        }
        try write("wrapup-empty-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .wrapUp, title: "Suivi", height: 420) {
                WrapUpPage(
                    validations: [], work: [],
                    pullRequests: PullRequestsView(isAvailable: false, items: []), now: now
                ).pageBody
            }
        }
        try write("wrapup-narrow-\(suffix).png", scheme: scheme, to: directory) {
            WrapUpPage(validations: WrapUpSamples.validations, work: nil, now: now).pageBody
                .environment(\.writeLinearIssue) { _ in }
                .frame(width: 560)
                .background(Palette.paper)
        }
    }
}

@MainActor
private enum WrapUpSamples {
    static let now: Int64 = 1_765_000_000_000
    private static let minute: Int64 = 60_000

    static let validations = [
        group(1, "Atelier · portail", "~/Code/atelier/portail", minutes: 12, [
            ("Le formulaire de contact sur un vrai téléphone : clavier, erreurs, envoi.", false),
            ("Les montants en euros dans l’export, puis le même export ouvert dans un tableur : les colonnes, les séparateurs de milliers, les dates au format français, les lignes sans client et les remises négatives, qui n’ont été essayés que sur des données d’exemple.", false),
            ("La couleur du bouton « Payer ».", true),
        ]),
        group(2, "Vitrine", "~/Code/vitrine", minutes: 190, [("Les textes anglais de la page d’accueil.", false)]),
        group(3, "Studio · api", "~/Code/studio/api", minutes: 1_600, [("La migration 014 sur une copie de la base.", true)]),
    ]

    static let work = [
        WorkLeftView(workspaceId: 1, title: "Atelier · portail", folderLabel: "~/Code/atelier/portail", lines: [
            WorkLineView(branch: "main", detail: "3 fichiers modifiés · 1 nouveau", worktreeLabel: nil, at: now - 12 * minute),
            WorkLineView(branch: "formulaire-contact", detail: "12 fichiers modifiés", worktreeLabel: "~/Code/atelier/_worktrees/formulaire", at: now - 50 * minute),
            WorkLineView(branch: "formulaire-contact", detail: "4 commits, branche jamais poussée", worktreeLabel: nil, at: now - 90 * minute),
        ], at: now - 12 * minute),
        WorkLeftView(workspaceId: 2, title: "Vitrine", folderLabel: "~/Code/vitrine", lines: [
            WorkLineView(branch: "main", detail: "2 commits à pousser", worktreeLabel: nil, at: now - 4_000 * minute),
        ], at: now - 4_000 * minute),
        WorkLeftView(workspaceId: 3, title: "Studio · api", folderLabel: "~/Code/studio/api", lines: [
            WorkLineView(branch: "essai", detail: "1 fichier modifié", worktreeLabel: nil, at: now - 60_000 * minute),
        ], at: now - 60_000 * minute),
    ]

    static let pullRequests = PullRequestsView(isAvailable: true, items: [
        pull(1, "Atelier · portail", 48, "Formulaire de contact et messages d’erreur", "Vérifications en échec", true, minutes: 35),
        pull(2, "Vitrine", 12, "Page d’accueil en anglais", "Approuvée", false, minutes: 300, canMerge: true),
        pull(3, "Studio · api", 7, "Essai de cache", "Brouillon", false, minutes: 90_000),
    ])

    static let merged = [
        MergedPullRequest(item: pull(1, "Atelier · portail", 46, "Export des montants", "Ouverte", false, minutes: 20)),
    ]

    static let mergeErrors = [
        "https://github.com/exemple/projet/pull/12": "GitHub a refusé la fusion : Head branch was modified. Review and try the merge again.",
    ]

    private static func pull(
        _ id: Int64, _ project: String, _ number: UInt64, _ title: String, _ state: String, _ isBlocked: Bool,
        minutes: Int64, canMerge: Bool = false
    ) -> PullRequestView {
        PullRequestView(
            workspaceId: id, project: project, number: number, title: title,
            url: "https://github.com/exemple/projet/pull/\(number)", stateLabel: state, isBlocked: isBlocked,
            at: now - minutes * minute,
            merge: canMerge
                ? MergeView(repository: "exemple/projet", number: number, head: "abc", method: .merge, question: "", detail: "") : nil,
            copyFolder: "/copies/projet")
    }

    private static func group(
        _ id: Int64, _ title: String, _ folder: String, minutes: Int64, _ items: [(String, Bool)]
    ) -> ValidationGroupView {
        ValidationGroupView(
            workspaceId: id, title: title, folder: folder, folderLabel: folder,
            updatedAt: now - minutes * minute,
            items: items.map { ValidationItemView(text: $0.0, isValidated: $0.1) },
            leftCount: UInt32(items.filter { !$0.1 }.count), replySessionId: nil)
    }
}
