import MiradorCore
import SwiftUI

/// « Copies isolées »: the section of a workspace's page, and « Dossier » in a new conversation.
extension WindowPreviews {
    @MainActor
    static func renderIsolationPreviews(data: WindowSample, scheme: ColorScheme, suffix: String, to directory: URL) throws {
        let now = WindowSample.now
        let copies = IsolationSamples.copies(now: now)

        try write("isolation-copies-\(suffix).png", scheme: scheme, to: directory) {
            CopiesList(copies: copies, now: now)
                .padding(Theme.Space.s6)
                .frame(width: 940)
                .background(Palette.paper)
        }

        // A removal to confirm, a conflict said under its copy, what the last action did.
        try write("isolation-copies-confirm-\(suffix).png", scheme: scheme, to: directory) {
            CopiesList(copies: copies, now: now, state: CopiesListState(
                confirming: copies[0].folder,
                busy: [copies[2].folder],
                errors: [
                    copies[1].folder: "Conflit avec main dans src/export/pdf.ts, src/export/index.ts. Rien n’a été intégré. Fusionner main dans la copie pour le résoudre, puis intégrer à nouveau.",
                ],
                notice: "2 commits intégrés dans main."))
                .padding(Theme.Space.s6)
                .frame(width: 940)
                .background(Palette.paper)
        }

        // The narrowest page (the window's 560 pt).
        try write("isolation-copies-narrow-\(suffix).png", scheme: scheme, to: directory) {
            CopiesList(copies: copies, now: now, state: CopiesListState(confirming: copies[0].folder))
                .frame(width: 512)
                .padding(Theme.Space.s6)
                .background(Palette.paper)
        }

        // In the page, read through the model as in the app.
        let portal = data.workspaces[0]
        try write("isolation-page-\(suffix).png", scheme: scheme, to: directory, settles: true) {
            WindowReplica(data: data, selection: .workspace(portal.id), title: portal.name, height: 1400) {
                VStack(alignment: .leading, spacing: 40) {
                    CopiesList(copies: copies, now: now)
                    ProjectStatusSection(workspace: portal, now: now)
                }
                .padding(Theme.Space.s6)
            }
        }

        let one = IsolationSamples.source
        var byDefault = ChatFolderPick(sources: [one], choice: ChatFolderChoice(isIsolated: true))
        byDefault.settings = [one.repository: IsolationSamples.settings]
        byDefault.defaultReason = "Une autre session travaille dans ce projet : la tâche part dans une copie."
        var unreadable = ChatFolderPick(sources: [one], choice: ChatFolderChoice(isIsolated: true))
        unreadable.settings = [one.repository: CopySettingsView(
            summary: "Réglage des copies illisible", detail: "",
            error: "Le réglage ~/code/portail/.mirador/config.toml est illisible : invalid type: string \"dix\", expected u16 (caractère 31)",
            hasProjectFile: true, hasPersonalFile: false)]
        let picks: [(String, ChatFolderPick, Bool)] = [
            ("project", ChatFolderPick(sources: [one]), false),
            ("copy", ChatFolderPick(sources: [one], choice: ChatFolderChoice(isIsolated: true)), false),
            ("copy-default", byDefault, true),
            ("copy-unreadable", unreadable, true),
            ("copy-hosted", ChatFolderPick(
                sources: [one, IsolationSamples.otherSource],
                choice: ChatFolderChoice(isIsolated: true, base: "livraison/2.4")), true),
            ("detached", ChatFolderPick(
                sources: [IsolationSamples.detachedSource], choice: ChatFolderChoice(isIsolated: true)), false),
            ("no-repository", ChatFolderPick(sources: [], choice: ChatFolderChoice(isIsolated: true)), false),
        ]
        for (name, folder, isHosted) in picks {
            var pick = ChatProjectPick(
                choices: Array(data.choices.prefix(3)),
                all: data.workspaces.map { WorkspaceChoice(id: $0.id, name: $0.name, client: $0.client) },
                selected: data.choices[0].id, isPicked: false, isSearching: false, hasQuery: true, isLaunching: false)
            pick.folder = folder
            pick.launchPlace = isHosted ? .mirador : .editor
            let draft = "Ajoute l’export PDF des tournées"
            let panel = ChatPanel(
                conversations: ChatSamples.conversations(now: now), hasLoadedConversations: true,
                selection: .new, selected: nil, launched: nil, messages: [], isLoadingMessages: false,
                usage: ChatSamples.usage(now: now), usageMissing: nil, modelLabel: "Opus 5.5", tokens: nil,
                opensIn: "Cursor", launchEditor: "Cursor", now: now,
                composer: .newConversation(pick), draft: .constant(draft), focusRequest: 0, actions: ChatActions(),
                tools: ChatComposerTools(info: ChatToolSamples.info(newSession: true)))
            try write("isolation-launch-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, draft: draft, panel: panel)
            }
        }

        // A request waiting for its copy: the project's commands running, then failed.
        let waiting: [(String, LaunchedCopy)] = [
            ("preparing", IsolationSamples.launchedCopy(failure: nil)),
            ("prepare-failed", IsolationSamples.launchedCopy(
                failure: "La préparation de la copie a échoué : « pnpm install » a échoué (code 1).")),
        ]
        for (name, copy) in waiting {
            let launched = LaunchedRequest(
                text: copy.text, workspaceId: nil, workspaceName: "Portail client",
                folder: copy.made.folderLabel, editorName: "Cursor", at: now - 40_000, knownSessions: [], copy: copy)
            let panel = ChatPanel(
                conversations: ChatSamples.conversations(now: now), hasLoadedConversations: true,
                selection: .launched, selected: nil, launched: launched, messages: [], isLoadingMessages: false,
                usage: ChatSamples.usage(now: now), usageMissing: nil, modelLabel: "Opus 5.5", tokens: nil,
                opensIn: "Cursor", launchEditor: "Cursor", now: now,
                composer: .launched, draft: .constant(""), focusRequest: 0, actions: ChatActions(),
                tools: ChatComposerTools(info: ChatToolSamples.info(newSession: true)))
            try write("isolation-launch-\(name)-\(suffix).png", scheme: scheme, to: directory) {
                ChatPreviewWindow(data: data, width: 1180, height: 820, draft: "", panel: panel)
            }
        }
    }
}

@MainActor
enum IsolationSamples {
    static let source = CopySourceView(
        repository: "/code/portail", name: "portail", branch: "main",
        branches: ["main", "livraison/2.4", "refonte-tarifs"],
        leftBehind: "3 fichiers non commités du projet ne seront pas dans la copie.")
    static let otherSource = CopySourceView(
        repository: "/code/studio", name: "studio", branch: "main", branches: ["main"], leftBehind: nil)
    static let detachedSource = CopySourceView(
        repository: "/code/portail", name: "portail", branch: nil, branches: ["main", "livraison/2.4"], leftBehind: nil)
    static let settings = CopySettingsView(
        summary: "Préparée par pnpm install · pnpm db:migrate",
        detail: "Fichiers ignorés recopiés : .env, .env.*, CLAUDE.local.md, .claude/settings.local.json\nPréparation : pnpm install · pnpm db:migrate\n10 ports réservés, le premier dans PORT\nRéglage lu dans : ~/code/portail/.mirador/config.toml",
        error: nil, hasProjectFile: true, hasPersonalFile: false)

    static func launchedCopy(failure: String?) -> LaunchedCopy {
        let folder = "/Users/demo/.mirador/copies/portail/ajoute-l-export-pdf-des-tournees"
        return LaunchedCopy(
            made: CopyForTask(
                folder: folder, folderLabel: "~/.mirador/copies/portail/ajoute-l-export-pdf-des-tournees",
                request: "Ajoute l’export PDF des tournées", runsCommands: true),
            workspaceId: 1, place: .mirador, editor: nil, choice: .unchanged,
            text: "Ajoute l’export PDF des tournées", attachments: nil, folderChoice: ChatFolderChoice(isIsolated: true),
            preparation: CopyPreparationView(
                state: failure == nil ? .running : .failed,
                sentence: failure == nil ? "Préparation : pnpm install" : "",
                lastLine: failure == nil ? "Progress: resolved 812, reused 790, downloaded 22, added 0" : "",
                log: "\(folder).log"),
            failure: failure)
    }

    static func copies(now: Int64) -> [CopyView] {
        [
            copy(
                "ajoute-l-export-pdf-des-tournees", "Ajoute l’export PDF des tournées", at: now - 12 * WindowSample.minute,
                state: "3 fichiers non commités · 2 commits à intégrer",
                cannot: "Une session travaille dans cette copie : attendre la fin de son tour.",
                loss: CopyLossView(files: 3, commits: 2, sentence: "3 fichiers non commités et 2 commits absents de main seront perdus."),
                session: ("Export PDF des tournées", .running, "En cours"), ports: "Ports 41000 à 41009",
                running: "pnpm dev s’arrêtera avec son terminal."),
            copy(
                "corrige-le-calcul-de-la-tva", "Corrige le calcul de la TVA sur les avoirs", at: now - 95 * WindowSample.minute,
                state: "4 commits à intégrer · en retard de 1 commit sur main", cannot: nil,
                loss: CopyLossView(files: 0, commits: 4, sentence: "4 commits absents de main seront perdus."),
                session: ("TVA sur les avoirs", .review, "À relire"), ports: "Ports 41010 à 41019",
                teardownFailed: "Le script de fin de la copie a échoué : « docker compose down » a échoué (code 1). La copie est gardée."),
            copy(
                "mets-a-jour-les-dependances", "Mets à jour les dépendances", at: now - 26 * 60 * WindowSample.minute,
                state: "Rien à intégrer", cannot: "Aucun commit à intégrer dans main.", loss: nil, session: nil,
                ports: "Ports 41020 à 41029",
                preparation: CopyPreparationView(
                    state: .failed, sentence: "La préparation a échoué : « pnpm install » a échoué (code 1).",
                    lastLine: "", log: "/Users/demo/.mirador/copies/portail/mets-a-jour-les-dependances.log")),
            copy(
                "ajoute-la-recherche", "Ajoute la recherche dans les tournées", at: now - 1 * WindowSample.minute,
                state: "Rien à intégrer", cannot: "Aucun commit à intégrer dans main.", loss: nil, session: nil,
                ports: "Ports 41030 à 41039",
                preparation: CopyPreparationView(
                    state: .running, sentence: "Préparation : pnpm install",
                    lastLine: "Progress: resolved 812, reused 790, downloaded 22, added 0",
                    log: "/Users/demo/.mirador/copies/portail/ajoute-la-recherche.log")),
        ]
    }

    static let ready = CopyPreparationView(state: .ready, sentence: "", lastLine: "", log: nil)

    private static func copy(
        _ slug: String, _ title: String, at: Int64, state: String, cannot: String?, loss: CopyLossView?,
        session: (String, SessionState, String)?, ports: String? = nil,
        preparation: CopyPreparationView = ready, teardownFailed: String? = nil, running: String? = nil
    ) -> CopyView {
        CopyView(
            folder: "/Users/demo/.mirador/copies/portail/\(slug)", folderLabel: "~/.mirador/copies/portail/\(slug)",
            title: title, branch: "mirador/\(slug)", base: "main", stateLabel: state, cannotIntegrate: cannot,
            loss: loss,
            session: session.map { CopySessionView(sessionId: slug, title: $0.0, state: $0.1, stateLabel: $0.2) },
            createdAt: at, portsLabel: ports, preparation: preparation, teardownFailed: teardownFailed,
            runningSentence: running)
    }
}
