import Foundation
import MiradorCore
import SwiftUI

extension WindowPreviews {
    /// « Publier » (PublishSection.swift): the end of a task done in a copy, its text written by
    /// the agent; then the section at each moment: asked, sending, stopped by a hook, its pull
    /// request open, then merged.
    @MainActor
    static func renderPublishPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        var session = data.snapshot.sessions.first { $0.state == .review }!
        session.inCopy = true
        try write("publish-\(suffix).png", scheme: scheme, to: directory) {
            WindowReplica(data: data, selection: .review, title: "À relire", height: 1_500) {
                ReviewPage(
                    sessions: [session], summaries: [:], selected: session, sheet: PublishSamples.sheet,
                    scope: .copy, publishing: PublishSamples.ready.known, now: WindowSample.now,
                    publishActions: PublishSamples.actions
                ).pageBody
            }
            .environment(\.chatStaticRendering, true)
        }
        try write("publish-states-\(suffix).png", scheme: scheme, to: directory) {
            VStack(alignment: .leading, spacing: Theme.Space.s6) {
                ForEach(Array(PublishSamples.states.enumerated()), id: \.offset) { index, state in
                    PublishSection(state: state.known, isHosted: index % 2 == 0, actions: PublishSamples.actions)
                }
            }
            .padding(Theme.Space.s6)
            .frame(width: 720)
            .background(Palette.paper)
            .environment(\.chatStaticRendering, true)
        }
        try write("publish-narrow-\(suffix).png", scheme: scheme, to: directory) {
            VStack(alignment: .leading, spacing: Theme.Space.s6) {
                ForEach([PublishSamples.ready, PublishSamples.states[3], PublishSamples.states[4]], id: \.draft.commit) {
                    PublishSection(state: $0.known, isHosted: true, actions: PublishSamples.actions)
                }
            }
            .padding(Theme.Space.s6)
            .frame(width: 480)
            .background(Palette.paper)
            .environment(\.chatStaticRendering, true)
        }
    }
}

@MainActor
private enum PublishSamples {
    static let actions = PublishActions(askText: {})

    static let proposal = PublishTextView(
        commit: "Corrige le total des factures avec quantité\n\nLe calcul se fait en centimes, puis revient en euros à l’affichage.",
        title: "Corrige le total des factures avec quantité",
        body: "Le total ignorait la quantité de chaque ligne.\n\n- Calcul en centimes, sans arrondi intermédiaire\n- 64 tests sur le total et l’export")

    static let sheet = ReviewSheetView(
        request: "Le total d’une facture est faux dès qu’une ligne a une quantité : corrige-le, et ajoute des tests.",
        firstRequest: nil,
        report: "Le total multiplie maintenant la quantité et calcule en centimes.",
        done: "Total corrigé dans `invoice.ts`, calcul en centimes, 64 tests ajoutés.",
        toCheck: "Une facture réelle avec remise, dans l’export.",
        next: nil,
        checks: [
            ReviewCheckView(
                kindLabel: "Tests", command: "npm test", folder: "packages/billing", result: .passed, resultLabel: "Réussi",
                proof: "Tests  128 passed (128)", notes: [], time: "17:46"),
        ],
        filesLabel: "2 fichiers modifiés",
        files: [
            ReviewFileView(name: "src/billing/invoice.ts", path: "/a/src/billing/invoice.ts", label: "Modifié", added: 2, removed: 1, lines: [
                DiffLineView(kind: .hunk, text: "@@ -12,4 +12,6 @@", number: nil),
                DiffLineView(kind: .context, text: "export function total(lines: Line[]): number {", number: 12),
                DiffLineView(kind: .removed, text: "  return lines.reduce((sum, line) => sum + line.price, 0)", number: 13),
                DiffLineView(kind: .added, text: "  const cents = lines.reduce((sum, line) => sum + line.quantity * toCents(line.price), 0)", number: 13),
                DiffLineView(kind: .added, text: "  return fromCents(cents)", number: 14),
                DiffLineView(kind: .context, text: "}", number: 15),
            ]),
            ReviewFileView(name: "src/billing/prices.generated.ts", path: "/a/src/billing/prices.generated.ts", label: "Créé", added: 412, removed: 0, lines: [], partial: true),
        ],
        added: 414, removed: 1,
        notes: [])

    static func copy(
        _ stateLabel: String, uncommitted: Bool = false, commits: Bool = false, unpushed: Bool = false,
        blocked: String? = nil, warnings: [String] = []
    ) -> CopyPublicationView {
        CopyPublicationView(
            folder: "/copies/billing/total", branch: "mirador/le-total-dune-facture", base: "main", head: "abc",
            stateLabel: stateLabel, hasUncommitted: uncommitted, hasCommits: commits, hasUnpushed: unpushed,
            canPush: true, onGithub: true, blocked: blocked, warnings: warnings, title: "Le total d’une facture est faux")
    }

    static func written() -> PublishDraft {
        var draft = PublishDraft(title: "Le total d’une facture est faux")
        draft.receive(proposal)
        return draft
    }

    static let ready = CopyPublishing(copy: copy("2 fichiers non commités", uncommitted: true), draft: written())

    static func steps(_ states: PublishStepState...) -> [PublishStepView] {
        zip(["Commit", "Push", "Pull request"], states).map { PublishStepView(label: $0, state: $1) }
    }

    static func pullRequest(_ stage: PullRequestStage, _ label: String, isBlocked: Bool = false) -> CopyPullRequestView {
        CopyPullRequestView(
            number: 48, title: proposal.title, url: "https://github.com/exemple/billing/pull/48", head: "abc", stage: stage,
            stateLabel: label, isBlocked: isBlocked,
            merge: stage == .open && !isBlocked
                ? MergeView(repository: "exemple/billing", number: 48, head: "abc", method: .squash, question: "", detail: "") : nil)
    }

    static var states: [CopyPublishing] {
        var edited = written()
        edited.commit = "Total des factures : la quantité compte"
        return [
            // Before the agent is asked, a warning, then while it writes.
            CopyPublishing(
                copy: copy(
                    "3 fichiers non commités · 1 commit à pousser", uncommitted: true, commits: true, unpushed: true,
                    warnings: ["Le commit prendrait .env.local, qui peut contenir un secret : à ajouter au .gitignore, sauf si c’est voulu."]),
                draft: PublishDraft(title: "Le total d’une facture est faux")),
            CopyPublishing(
                copy: copy("2 fichiers non commités", uncommitted: true, blocked: "Claude travaille dans cette copie."),
                draft: PublishDraft(title: "Le total d’une facture est faux"), askedAt: 1),
            CopyPublishing(
                copy: copy("1 commit à pousser", commits: true, unpushed: true), draft: written(),
                progress: PublishProgressView(
                    steps: steps(.done, .running, .waiting),
                    output: ["[mirador/total 3f2a91c] Corrige le total des factures", "pre-push : npm run lint", "✓ 214 fichiers"],
                    running: true, failure: nil),
                isBusy: true),
            CopyPublishing(
                copy: copy("2 fichiers non commités", uncommitted: true), draft: edited,
                progress: PublishProgressView(
                    steps: steps(.failed, .waiting, .waiting),
                    output: ["pre-commit : eslint src", "src/billing/invoice.ts", "  14:3  error  'cents' is never reassigned  prefer-const", "✖ 1 problem (1 error, 0 warnings)"],
                    running: false, failure: "« git » a échoué : ✖ 1 problem (1 error, 0 warnings)")),
            CopyPublishing(
                copy: copy("Tout est poussé", commits: true), pullRequest: pullRequest(.open, "Ouverte"),
                draft: PublishDraft(),
                progress: PublishProgressView(steps: steps(.done, .done, .done), output: ["https://github.com/exemple/billing/pull/48"], running: false, failure: nil)),
            CopyPublishing(
                copy: copy("Tout est poussé", commits: true),
                pullRequest: pullRequest(.open, "Vérifications en échec", isBlocked: true), draft: PublishDraft()),
            CopyPublishing(
                copy: copy("Tout est poussé", commits: true), pullRequest: pullRequest(.merged, "Fusionnée"), draft: PublishDraft()),
        ]
    }
}

private extension CopyPublishing {
    /// GitHub has answered.
    var known: Self {
        var known = self
        known.hasAskedGitHub = true
        return known
    }
}
