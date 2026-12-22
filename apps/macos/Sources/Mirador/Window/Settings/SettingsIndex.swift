import Foundation
import MiradorCore
import SwiftUI

// MARK: - Tabs

/// The tabs of Réglages, in the order of the tab bar.
enum SettingsTab: String, CaseIterable, Identifiable {
    case general
    case notch
    case workspaces
    case cursor
    case aiTools
    case integrations
    case apiKeys
    case picker
    case dictation
    case storage
    case rules

    var id: String { rawValue }

    var title: String {
        switch self {
        case .general: tr("Général")
        case .notch: tr("Encoche")
        case .workspaces: tr("Workspaces")
        case .cursor: tr("Éditeurs")
        case .aiTools: tr("Outils d’IA")
        case .integrations: tr("Intégrations")
        case .apiKeys: tr("Clés API")
        case .picker: tr("Choix du projet")
        case .dictation: tr("Dictée")
        case .storage: tr("Stockage")
        case .rules: tr("Règles")
        }
    }

    var symbol: String {
        switch self {
        case .general: "gearshape"
        case .notch: "rectangle.topthird.inset.filled"
        case .workspaces: "folder"
        case .cursor: "macwindow.on.rectangle"
        case .aiTools: "cpu"
        case .integrations: "puzzlepiece.extension"
        case .apiKeys: "key"
        case .picker: "arrow.triangle.branch"
        case .dictation: "mic"
        case .storage: "internaldrive"
        case .rules: "checkmark.shield"
        }
    }
}

// MARK: - Rows

/// What a search result scrolls to and lights up: one row, or one list.
enum SettingsRowID: Hashable {
    case language, currency, appearance, signalColor, glass, allowButtonStyle
    case sidebarHideIdle
    case dockIcon, menuBarIcon, launchAtLogin, globalShortcut, updateCheck, checkForUpdates, uninstall
    case notchAppearance, notchHover, notchDelay, notchClose, notchCloseDelay, notchSound, notchCards, notchWindow, notchRaiseEditor
    case workspacesShown, workspacesHidden, workspaceTags
    /// One workspace's row, shown or hidden.
    case workspace(Int64)
    case oneOffFolders, scratchFolder
    /// One folder of « Dossiers ponctuels » (its full path).
    case oneOffFolder(String)
    case editorList, defaultEditor, setupAgain
    case liveThumbnails, followUp, hostedSessions
    case claudeCode, usageFromClaudeCode, statusRule, closingLinesRule, linearConnection
    /// One tool of « Outils d’IA », by its core id (`codex`), and the list of those to come.
    case aiTool(String)
    case codexSessions, upcomingTools, updateTools
    case apiKey(ApiKeyKind)
    case pickerStep(PickerStepKind)
    case replySuggestion
    case dictationEngine, dictationReview
    /// One row of « Stockage ».
    case storage(StorageKind)
    case allowRules
    /// The rules of one project, below those of every project.
    case allowRulesGroup(String)
}

/// The steps of « Choix du projet » (the core's `PickerStepKind`, carried by each
/// `PickerStepView`).
extension PickerStepKind {
    /// The cascade's order, for the search entries before the core has answered.
    static let ordered: [PickerStepKind] = [.keywords, .apple, .jev, .haiku, .ollama]

    /// The key a step needs, to point at it when the step is unavailable.
    var key: ApiKeyKind? {
        switch self {
        case .jev: .typeSafe
        case .haiku: .anthropic
        case .keywords, .apple, .ollama: nil
        }
    }
}

/// One searchable setting: where it lives, the words shown in the results, and other words
/// that find it.
struct SettingsEntry: Identifiable, Hashable {
    let anchor: SettingsRowID
    let tab: SettingsTab
    let title: String
    var subtitle: String?
    var keywords: [String] = []

    var id: String { "\(tab.rawValue)/\(title)" }
}

// MARK: - Registry

/// Every searchable setting, in one place. The rows of the page read their title and line
/// below from here, so a search finds what the page shows. Keys and cascade steps take the
/// core's words when it has sent them.
enum SettingsIndex {
    // Computed each time, in the interface's language: the rows and the search read the words
    // shown. The keywords of an entry are one translated list, split into words by `words(of:)`.
    static var language: SettingsEntry { SettingsEntry(
        anchor: .language, tab: .general, title: tr("Langue de l’interface"),
        subtitle: tr("Système : la langue du Mac, l’anglais si Mirador ne la parle pas."),
        keywords: [tr("langue, langage, français, anglais, english, traduction, système")]) }
    static var currency: SettingsEntry { SettingsEntry(
        anchor: .currency, tab: .general, title: tr("Monnaie"),
        subtitle: tr("Pour l’équivalent API des tokens. Système : celle de la région réglée sur le Mac."),
        keywords: [tr("monnaie, devise, euro, dollar, livre, franc, conversion, taux, change, coût, prix, API")]) }
    static var appearance: SettingsEntry { SettingsEntry(
        anchor: .appearance, tab: .general, title: tr("Thème"), subtitle: tr("Auto suit le réglage du Mac"),
        keywords: [tr("apparence, clair, sombre, mode, nuit, auto")]) }
    static var signalColor: SettingsEntry { SettingsEntry(
        anchor: .signalColor, tab: .general, title: tr("Couleur"),
        subtitle: tr("Ce qui attend une réponse, « En cours », la sélection et les interrupteurs"),
        keywords: [tr("orange, teinte, nuancier, accent, signal, thème, personnaliser, système, mac, multicolore")]) }
    static var glass: SettingsEntry { SettingsEntry(
        anchor: .glass, tab: .general, title: tr("Verre"),
        subtitle: tr("Sur le contenu, il donne de la profondeur. « Réduire la transparence » du Mac le remplace par des fonds pleins."),
        keywords: [tr("transparence, flou, profondeur, matériau, liquid glass")]) }
    static var allowButtonStyle: SettingsEntry { SettingsEntry(
        anchor: .allowButtonStyle, tab: .general, title: tr("Bouton Autoriser"),
        subtitle: tr("En couleur, ou à l’encre pour une app plus sobre"),
        keywords: [tr("style, encre, sobre")]) }
    static var sidebarHideIdle: SettingsEntry { SettingsEntry(
        anchor: .sidebarHideIdle, tab: .general, title: tr("Masquer les workspaces au repos"),
        subtitle: tr("Dans la barre latérale ; les épinglés et celui ouvert restent visibles"),
        keywords: [tr("inactifs, barre latérale, liste, cacher, fenêtre, épinglés")]) }
    static var dockIcon: SettingsEntry { SettingsEntry(
        anchor: .dockIcon, tab: .general, title: tr("Icône dans le Dock"),
        subtitle: tr("Mirador reste dans le Dock quand sa fenêtre est fermée")) }
    static var menuBarIcon: SettingsEntry { SettingsEntry(
        anchor: .menuBarIcon, tab: .general, title: tr("Icône dans la barre des menus"),
        subtitle: tr("Le nombre de demandes en attente, en haut de l’écran"),
        keywords: [tr("compteur")]) }
    static var launchAtLogin: SettingsEntry { SettingsEntry(
        anchor: .launchAtLogin, tab: .general, title: tr("Ouvrir Mirador à la connexion"),
        subtitle: tr("Les demandes arrivent même avant la première ouverture"),
        keywords: [tr("démarrage, démarrer, lancement, login, session")]) }
    static var updateCheck: SettingsEntry { SettingsEntry(
        anchor: .updateCheck, tab: .general, title: tr("Rechercher une mise à jour"),
        subtitle: tr("Les nouvelles versions viennent de GitHub, vérifiées par la signature de Mirador avant l’installation"),
        keywords: [tr("version, nouvelle, installer, télécharger, à propos, github")]) }
    static var checkForUpdates: SettingsEntry { SettingsEntry(
        anchor: .checkForUpdates, tab: .general, title: tr("Mises à jour automatiques"),
        subtitle: tr("À l’ouverture puis toutes les heures, Mirador cherche une nouvelle version sur GitHub et la télécharge. Elle s’installe sur un clic, ou en quittant Mirador"),
        keywords: [tr("version, automatique, toutes les heures, télécharger, réseau, github")]) }
    static var uninstall: SettingsEntry { SettingsEntry(
        anchor: .uninstall, tab: .general, title: tr("Désinstaller Mirador"),
        subtitle: tr("Retire de Claude Code ce que Mirador y a ajouté (hooks, ligne d’état, règles de CLAUDE.md) et l’ouverture à la connexion, chaque fichier copié d’abord, puis quitte"),
        keywords: [tr("supprimer, enlever, retirer, nettoyer, quitter, corbeille, hooks, claude.md")]) }
    static var globalShortcut: SettingsEntry { SettingsEntry(
        anchor: .globalShortcut, tab: .general, title: tr("Raccourci global"),
        subtitle: tr("Ouvre les conversations depuis n’importe quelle app"),
        keywords: [tr("clavier, touche, barre de commande, conversations, chat")]) }

    static var notchAppearance: SettingsEntry { SettingsEntry(
        anchor: .notchAppearance, tab: .notch, title: tr("Thème de l’encoche"),
        subtitle: tr("Sombre par défaut ; « Comme l’app » suit le thème de Général"),
        keywords: [tr("apparence, clair, sombre, mode, nuit, couleur")]) }
    static var notchHover: SettingsEntry { SettingsEntry(
        anchor: .notchHover, tab: .notch, title: tr("Ouvrir au survol"),
        subtitle: tr("Sinon, un clic sur l’encoche l’ouvre"),
        keywords: [tr("pointeur, souris")]) }
    static var notchDelay: SettingsEntry { SettingsEntry(
        anchor: .notchDelay, tab: .notch, title: tr("Délai avant ouverture"),
        subtitle: tr("Le temps que le pointeur reste sur l’encoche"),
        keywords: [tr("survol, secondes, attente")]) }
    static var notchClose: SettingsEntry { SettingsEntry(
        anchor: .notchClose, tab: .notch, title: tr("Refermer après une réponse"),
        subtitle: tr("Quand il ne reste rien à répondre, même si le pointeur est encore dessus"),
        keywords: [tr("fermer, fermeture, replier, rentrer, autoriser, accepter")]) }
    static var notchCloseDelay: SettingsEntry { SettingsEntry(
        anchor: .notchCloseDelay, tab: .notch, title: tr("Délai avant fermeture"),
        subtitle: tr("Le temps entre la dernière réponse et la fermeture"),
        keywords: [tr("fermer, replier, secondes, attente")]) }
    static var notchSound: SettingsEntry { SettingsEntry(
        anchor: .notchSound, tab: .notch, title: tr("Son à l’arrivée d’une demande"),
        subtitle: tr("Joué une fois, même si l’encoche est déjà ouverte"),
        keywords: [tr("sonore, alerte, notification, bruit, tink, glass")]) }
    static var notchCards: SettingsEntry { SettingsEntry(
        anchor: .notchCards, tab: .notch, title: tr("Cartes affichées"),
        subtitle: tr("Les demandes suivantes restent dans la fenêtre"),
        keywords: [tr("nombre, aperçu")]) }
    static var notchWindow: SettingsEntry { SettingsEntry(
        anchor: .notchWindow, tab: .notch, title: tr("Encoche détachée"),
        subtitle: tr("Les mêmes demandes dans une petite fenêtre au premier plan, à poser où l’on veut. Aussi depuis l’encoche ouverte : « Détacher », ou la tirer vers le bas"),
        keywords: [tr("détacher, petite fenêtre flottante, écran, moniteur, externe, deuxième, au premier plan")]) }
    static var notchRaiseEditor: SettingsEntry { SettingsEntry(
        anchor: .notchRaiseEditor, tab: .notch, title: tr("Ramener l’éditeur quand une autorisation l’attend"),
        subtitle: tr("La fenêtre de la session passe devant, sans rien répondre"),
        keywords: [tr("mode auto, autorisation, permission, cursor, fenêtre, premier plan, devant, focus")]) }

    static var detectWorkspaces: SettingsEntry { SettingsEntry(
        anchor: .workspacesShown, tab: .workspaces, title: tr("Détecter les workspaces"),
        subtitle: tr("Les dossiers récents de Cursor et de Claude Code, et les fichiers .code-workspace"),
        keywords: [tr("détection, projets, dossiers, récents")]) }
    static var pinWorkspace: SettingsEntry { SettingsEntry(
        anchor: .workspacesShown, tab: .workspaces, title: tr("Épingler un workspace"),
        subtitle: tr("En tête de la barre latérale"),
        keywords: [tr("épinglés, désépingler, barre latérale")]) }
    static var hideWorkspace: SettingsEntry { SettingsEntry(
        anchor: .workspacesShown, tab: .workspaces, title: tr("Masquer un workspace"),
        subtitle: tr("Ses sessions vont au workspace qui le contient"),
        keywords: [tr("cacher, retirer")]) }
    static var hiddenWorkspaces: SettingsEntry { SettingsEntry(
        anchor: .workspacesHidden, tab: .workspaces, title: tr("Workspaces masqués"),
        subtitle: tr("Un workspace affiché de nouveau reprend les sessions de ses dossiers"),
        keywords: [tr("afficher, rétablir")]) }
    static var workspaceTags: SettingsEntry { SettingsEntry(
        anchor: .workspaceTags, tab: .workspaces, title: tr("Tags des workspaces"),
        subtitle: tr("Renommer un tag, le supprimer, l’ajouter à un workspace ou l’en retirer"),
        keywords: [tr("tag, étiquettes, catégories, ranger, trier, filtrer, freelance, perso")]) }
    static var oneOffFolders: SettingsEntry { SettingsEntry(
        anchor: .oneOffFolders, tab: .workspaces, title: tr("Dossiers ponctuels"),
        subtitle: tr("Les sessions lancées dans ces dossiers quittent « Non classé » sans workspace"),
        keywords: [tr("ponctuel, ponctuelle, ponctuelles, non classé, toujours, dossiers, exclure, ignorer, scripts")]) }
    static var scratchFolder: SettingsEntry { SettingsEntry(
        anchor: .scratchFolder, tab: .workspaces, title: tr("Dossier des sessions sans workspace"),
        subtitle: tr("Où « Sans workspace » lance une nouvelle conversation ; créé au besoin"),
        keywords: [tr("sans workspace, brouillon, libre, ponctuel, ponctuelle, nouvelle conversation, chat, mirador")]) }

    static var editorList: SettingsEntry { SettingsEntry(
        anchor: .editorList, tab: .cursor, title: tr("Éditeurs suivis"),
        subtitle: tr("Leurs fenêtres ont leur vignette et passent devant sur « Ouvrir »"),
        keywords: ["cursor", "vs code", "windsurf", "kiro", "antigravity", "extension"]) }
    static var defaultEditor: SettingsEntry { SettingsEntry(
        anchor: .defaultEditor, tab: .cursor, title: tr("Éditeur des nouvelles sessions"),
        subtitle: tr("Un workspace déjà ouvert ailleurs garde son éditeur"),
        keywords: [tr("lancer, session, défaut, par défaut")]) }
    static var setupAgain: SettingsEntry { SettingsEntry(
        anchor: .setupAgain, tab: .cursor, title: tr("Relancer la configuration"),
        subtitle: tr("La fenêtre du premier lancement"),
        keywords: [tr("bienvenue, premier lancement, configuration")]) }
    static var liveThumbnails: SettingsEntry { SettingsEntry(
        anchor: .liveThumbnails, tab: .cursor, title: tr("Vignettes en direct"),
        subtitle: tr("Un aperçu de chaque fenêtre de l’éditeur sur la carte de son workspace"),
        keywords: [tr("aperçu, capture, écran, enregistrement, fenêtres")]) }
    static var followUp: SettingsEntry { SettingsEntry(
        anchor: .followUp, tab: .cursor, title: tr("Message de suivi depuis Mirador"),
        subtitle: tr("Fragile : dépend de la mise en page de l’extension Claude Code"),
        keywords: [tr("message à claude, envoyer, accessibilité, fenêtres")]) }
    static var hostedSessions: SettingsEntry { SettingsEntry(
        anchor: .hostedSessions, tab: .cursor, title: tr("Sessions sans éditeur"),
        subtitle: tr("« Lancer » démarre Claude Code dans Mirador ; son menu ouvre l’éditeur à la place"),
        keywords: [tr("terminal, sans cursor, lancer dans mirador, pty, claude code, reprendre, éditeur")]) }

    static var usageFromClaudeCode: SettingsEntry { SettingsEntry(
        anchor: .usageFromClaudeCode, tab: .aiTools, title: tr("Quotas demandés à Claude Code"),
        subtitle: tr("Claude Code lancé sans message, comme « /usage » : aucun token dépensé"),
        keywords: [tr("quotas, usage, forfait, limites, 5 heures, semaine, consommation")]) }

    static var claudeCode: SettingsEntry { SettingsEntry(
        anchor: .claudeCode, tab: .aiTools, title: "Claude Code",
        subtitle: tr("Les hooks qui envoient à Mirador les demandes d’autorisation et les questions, et la ligne d’état qui relève l’usage du forfait"),
        keywords: [tr("connecter, déconnecter, hooks, settings.json, notification, usage, forfait, ligne d’état, statusline")]) }
    static var statusRule: SettingsEntry { SettingsEntry(
        anchor: .statusRule, tab: .aiTools, title: tr("Suivi des tâches dans STATUS.md"),
        subtitle: tr("La règle de ~/.claude/CLAUDE.md qui fait tenir à Claude l’état du projet et les étapes de la tâche en cours"),
        keywords: ["claude.md", "status.md", tr("règle, en cours, jauge, tâches, étapes, état du projet, instructions, mémoire")]) }
    static var closingLinesRule: SettingsEntry { SettingsEntry(
        anchor: .closingLinesRule, tab: .aiTools, title: tr("Lignes de fin des réponses"),
        subtitle: tr("En option : Claude finit ses réponses par « Fait — À valider — Suite », d’où viennent le résumé sous la session et « Réponse proposée »"),
        keywords: ["claude.md", tr("règle, fait, à valider, suite, résumé, réponse proposée, option")]) }
    static var codex: SettingsEntry { SettingsEntry(
        anchor: .aiTool("codex"), tab: .aiTools, title: "Codex",
        subtitle: tr("Ses sessions à côté de celles de Claude Code, en lecture seule"),
        keywords: ["openai", "chatgpt", "~/.codex", tr("outil, agent, ia")]) }
    static var codexSessions: SettingsEntry { SettingsEntry(
        anchor: .codexSessions, tab: .aiTools, title: tr("Afficher les sessions Codex"),
        subtitle: tr("Dans la vue d’ensemble, les workspaces et le chat ; rien n’est envoyé à Codex"),
        keywords: ["codex", "openai", tr("masquer, cacher, lecture seule, sessions")]) }
    static var updateTools: SettingsEntry { SettingsEntry(
        anchor: .updateTools, tab: .aiTools, title: tr("Mettre à jour les outils tout seul"),
        subtitle: tr("Claude Code, Codex et les autres outils d’IA de ce Mac, dès qu’une nouvelle version sort"),
        keywords: ["claude", "codex", "opencode", "gemini", "cursor agent", tr("mise à jour, version, automatique, outil, agent, ia")]) }
    static var upcomingTools: SettingsEntry { SettingsEntry(
        anchor: .upcomingTools, tab: .aiTools, title: tr("Autres outils"),
        subtitle: tr("OpenCode, Gemini CLI, Cursor Agent, Mistral Vibe et d’autres : à venir"),
        keywords: ["opencode", "gemini", "cursor agent", "mistral", "vibe", "kimi", "grok", "hermes", "muse", "devin", "fx",
                   "antigravity", "copilot", "github", tr("à venir, prochainement, outil, agent, ia")]) }

    static var linearConnection: SettingsEntry { SettingsEntry(
        anchor: .linearConnection, tab: .integrations, title: "Linear",
        subtitle: tr("Les issues de Linear, une colonne par état, lancées avec Claude"),
        keywords: ["issues", "tickets"]) }

    /// The core's title and words replace these once it has sent them.
    static var replySuggestion: SettingsEntry { SettingsEntry(
        anchor: .replySuggestion, tab: .picker, title: tr("Réponse proposée"),
        subtitle: tr("Dans le chat, une réponse courte quand Claude finit par « Fait, À valider, Suite »"),
        keywords: [tr("suggestion, proposer, répondre, tab, chat, jev, haiku, fait, suite, valider")]) }

    /// The core's words replace these once it has sent them.
    static var dictationEngine: SettingsEntry { SettingsEntry(
        anchor: .dictationEngine, tab: .dictation, title: tr("Moteur de dictée"),
        subtitle: tr("Le micro du chat (⇧⌘D) : Apple sur le Mac, ou ElevenLabs et Wispr Flow avec leur clé"),
        keywords: [tr("dictée, dicter, micro, microphone, voix, parole, transcription, apple, elevenlabs, scribe, wispr, superwhisper")]) }
    static var dictationReview: SettingsEntry { SettingsEntry(
        anchor: .dictationReview, tab: .dictation, title: tr("Relecture par Haiku"),
        subtitle: tr("Corrige les termes techniques, la ponctuation et les erreurs évidentes du texte dicté"),
        keywords: [tr("dictée, relecture, correction, corriger, haiku, claude, anthropic, ponctuation")]) }

    /// « Stockage », one row per place; the core's words replace these once it has measured.
    static func storage(_ kind: StorageKind) -> SettingsEntry {
        let common = tr("espace, disque, taille, place, effacer")
        switch kind {
        case .history: return SettingsEntry(
            anchor: .storage(kind), tab: .storage, title: tr("Historique de Mirador"),
            subtitle: tr("Demandes, sessions, workspaces et réglages"),
            keywords: [common, tr("historique, durée, période, jours, conserver, base de données, demandes réglées")])
        case .chatImages: return SettingsEntry(
            anchor: .storage(kind), tab: .storage, title: tr("Images collées dans le chat"),
            keywords: [common, tr("images, captures, chat, vider")])
        case .cache: return SettingsEntry(
            anchor: .storage(kind), tab: .storage, title: tr("Cache de l'app"),
            subtitle: tr("Pages et images déjà affichées ; il se reconstruit tout seul"),
            keywords: [common, tr("cache, pages, linear, webkit, vider")])
        case .claudeConversations: return SettingsEntry(
            anchor: .storage(kind), tab: .storage, title: tr("Conversations de Claude Code"),
            keywords: [common, "cleanupPeriodDays", tr("conversations, transcriptions, claude code, durée, jours")])
        }
    }

    static var allowRules: SettingsEntry { SettingsEntry(
        anchor: .allowRules, tab: .rules, title: tr("Toujours autorisé"),
        subtitle: tr("Les commandes que Claude Code ne fait plus valider"),
        keywords: [tr("règles, autorisations, permissions, commandes, allow, settings.local.json"), tr("ajouter, règle")]) }

    /// Words that find a key besides its name and purpose.
    static func keywords(for kind: ApiKeyKind) -> [String] {
        let common = [tr("clé, clés, api, token, trousseau, secret")]
        let dictation = tr("dictée, micro, voix, transcription")
        switch kind {
        case .linear: return common + ["linear", "issues"]
        case .anthropic: return common + ["anthropic", "claude", "haiku"]
        case .typeSafe: return common + ["typesafe", "jev"]
        case .elevenLabs: return common + ["elevenlabs", "scribe", dictation]
        case .wisprFlow: return common + ["wispr", "flow", dictation]
        }
    }

    /// Used until the core has sent its words.
    static func fallbackTitle(for kind: ApiKeyKind) -> String {
        switch kind {
        case .linear: "Linear"
        case .anthropic: "Anthropic"
        case .typeSafe: "TypeSafe"
        case .elevenLabs: "ElevenLabs"
        case .wisprFlow: "Wispr Flow"
        }
    }

    static func keywords(for step: PickerStepKind) -> [String] {
        let common = [tr("choix du projet, cascade, modèle")]
        switch step {
        case .keywords: return common + [tr("mots-clés, mots, clés")]
        case .apple: return common + ["apple", "intelligence", "local", "foundation"]
        case .jev: return common + ["jev", "typesafe"]
        case .haiku: return common + ["claude", "haiku", "anthropic"]
        case .ollama: return common + ["ollama", "local", "llama"]
        }
    }

    static func fallbackTitle(for step: PickerStepKind) -> String {
        switch step {
        case .keywords: tr("Mots-clés")
        case .apple: tr("Modèle d’Apple")
        case .jev: "Jev (TypeSafe)"
        case .haiku: "Claude Haiku"
        case .ollama: "Ollama"
        }
    }

    /// Every entry, tab after tab, in the order of the page; then what the tabs hold, so a
    /// search finds it too: each workspace, and the rules of each project (found by their
    /// commands as well).
    static func entries(
        keys: [ApiKeyView], steps: [PickerStepView], replySuggestion: ReplySuggestionSettingView? = nil,
        dictation: DictationSettingView? = nil, storage: [StorageItemView] = [],
        workspaces: [WorkspaceView] = [], setAside: [WorkspaceView] = [], rules: [AllowRuleView] = [],
        oneOffFolders: [OneOffFolderView] = []
    ) -> [SettingsEntry] {
        let keyKinds: [ApiKeyKind] = [.linear, .anthropic, .typeSafe, .elevenLabs, .wisprFlow]
        let keyEntries = keyKinds.map { kind -> SettingsEntry in
            let key = keys.first { $0.kind == kind }
            return SettingsEntry(
                anchor: .apiKey(kind), tab: .apiKeys,
                title: tr("Clé \(key?.name ?? fallbackTitle(for: kind))"),
                subtitle: key?.purpose,
                keywords: keywords(for: kind))
        }
        let stepEntries = PickerStepKind.ordered.map { kind -> SettingsEntry in
            let step = steps.first { $0.kind == kind }
            return SettingsEntry(
                anchor: .pickerStep(kind), tab: .picker,
                title: step?.name ?? fallbackTitle(for: kind),
                subtitle: step?.detail,
                keywords: keywords(for: kind))
        }
        let workspacesTab: [SettingsEntry] = [detectWorkspaces, pinWorkspace, hideWorkspace, hiddenWorkspaces]
            + workspaceEntries(workspaces, hidden: false) + workspaceEntries(setAside, hidden: true)
            + [workspaceTags, Self.oneOffFolders, scratchFolder] + oneOffFolders.map(oneOffFolderEntry)
        let firstTabs: [SettingsEntry] = [
            updateCheck, checkForUpdates, language, currency, appearance, signalColor, glass, allowButtonStyle, sidebarHideIdle, dockIcon, menuBarIcon,
            launchAtLogin, globalShortcut, uninstall, notchAppearance, notchHover, notchDelay, notchClose, notchCloseDelay, notchSound, notchCards, notchWindow, notchRaiseEditor,
        ]
        let lastTabs: [SettingsEntry] = [
            editorList, defaultEditor, setupAgain, liveThumbnails, followUp, hostedSessions,
            updateTools, claudeCode, usageFromClaudeCode, statusRule, closingLinesRule, codex, codexSessions, upcomingTools,
            linearConnection,
        ]
        return firstTabs + workspacesTab + lastTabs + keyEntries + stepEntries
            + [replySuggestionEntry(replySuggestion)] + dictationEntries(dictation) + storageEntries(storage)
            + [allowRules] + ruleEntries(rules)
    }

    /// « Dictée », the review in the core's words when it has sent them.
    private static func dictationEntries(_ view: DictationSettingView?) -> [SettingsEntry] {
        var review = dictationReview
        if let view {
            review = SettingsEntry(
                anchor: review.anchor, tab: review.tab, title: view.reviewTitle, subtitle: view.reviewDetail,
                keywords: review.keywords)
        }
        return [dictationEngine, review]
    }

    /// « Stockage », in the core's words once it has measured: only the rows it sent (no cache
    /// row without a cache folder).
    private static func storageEntries(_ items: [StorageItemView]) -> [SettingsEntry] {
        guard !items.isEmpty else {
            return [StorageKind.history, .chatImages, .cache, .claudeConversations].map(storage)
        }
        return items.map { item in
            let entry = storage(item.kind)
            return SettingsEntry(
                anchor: entry.anchor, tab: entry.tab, title: item.name, subtitle: item.detail,
                keywords: entry.keywords + [item.purge])
        }
    }

    /// « Réponse proposée », in the core's words when it has sent them.
    private static func replySuggestionEntry(_ view: ReplySuggestionSettingView?) -> SettingsEntry {
        var entry = replySuggestion
        if let view {
            entry = SettingsEntry(
                anchor: entry.anchor, tab: entry.tab, title: view.title, subtitle: view.detail, keywords: entry.keywords)
        }
        return entry
    }

    /// A workspace by its name, its client, its callsign and its folders.
    private static func workspaceEntries(_ workspaces: [WorkspaceView], hidden: Bool) -> [SettingsEntry] {
        workspaces.map { workspace in
            let client = workspace.client.flatMap { $0.isEmpty ? nil : $0 }
            let folders = workspace.folders.map { ($0 as NSString).lastPathComponent }
            let detail = ([client] + [workspace.foldersLabel.isEmpty ? nil : workspace.foldersLabel])
                .compactMap { $0 }
                .joined(separator: " · ")
            return SettingsEntry(
                anchor: .workspace(workspace.id), tab: .workspaces,
                title: workspace.name,
                subtitle: hidden ? (detail.isEmpty ? tr("Masqué") : tr("Masqué · \(detail)")) : (detail.isEmpty ? nil : detail),
                keywords: [client, workspace.callsign].compactMap { $0 } + folders)
        }
    }

    /// A folder of « Dossiers ponctuels », by its path's words.
    private static func oneOffFolderEntry(_ folder: OneOffFolderView) -> SettingsEntry {
        SettingsEntry(
            anchor: .oneOffFolder(folder.path), tab: .workspaces,
            title: folder.label,
            subtitle: tr("Dossier ponctuel"),
            keywords: [tr("ponctuel, ponctuelle, dossier")])
    }

    /// The rules of a project (or of every project), by its name and the commands it allows.
    private static func ruleEntries(_ rules: [AllowRuleView]) -> [SettingsEntry] {
        AllowRulesTab.groups(of: rules, filter: "").enumerated().map { index, group in
            let commands = Set(group.rules.flatMap { words(of: $0.rule) })
            return SettingsEntry(
                // The first card answers to the list's own anchor (see `AllowRulesTab`).
                anchor: index == 0 ? .allowRules : .allowRulesGroup(group.title), tab: .rules,
                title: tr("Règles · \(group.title)"),
                subtitle: tr(group.total, one: "\(group.total) règle", other: "\(group.total) règles"),
                keywords: [tr("toujours, autorisé, autorisation")] + commands.sorted())
        }
    }

    // MARK: Search

    /// The entries whose words all start a word of the entry, case and accents ignored: « son »
    /// finds « Son à l’arrivée… », not « personnelle ». Title, keywords and tab always count;
    /// the line below only for words of four letters or more, so that « son » does not find
    /// « … de son workspace ».
    static func search(_ query: String, in entries: [SettingsEntry]) -> [SettingsEntry] {
        let needles = words(of: query)
        guard !needles.isEmpty else { return [] }
        return entries.filter { entry in
            let names = words(of: ([entry.title, entry.tab.title] + entry.keywords).joined(separator: " "))
            let sentence = words(of: entry.subtitle ?? "")
            return needles.allSatisfy { needle in
                names.contains { $0.hasPrefix(needle) }
                    || (needle.count >= 4 && sentence.contains { $0.hasPrefix(needle) })
            }
        }
    }

    /// The results grouped by tab, in the order of the tab bar.
    static func grouped(_ entries: [SettingsEntry]) -> [(tab: SettingsTab, entries: [SettingsEntry])] {
        SettingsTab.allCases.compactMap { tab in
            let inTab = entries.filter { $0.tab == tab }
            return inTab.isEmpty ? nil : (tab, inTab)
        }
    }

    /// Lower case, without accents, split on anything that is not a letter or a digit
    /// (« l’encoche » gives « l » and « encoche »), in the interface's language.
    static func words(of text: String) -> [String] {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: Localizer.shared.locale)
            .components(separatedBy: CharacterSet.alphanumerics.inverted)
            .filter { !$0.isEmpty }
    }
}

// MARK: - Navigation

/// Opens Réglages on a given tab from elsewhere (the Linear page's « Ouvrir les réglages »):
/// the tab is remembered, the row lights up once the page shows.
@MainActor
enum SettingsNavigation {
    static let tabKey = "settings.tab"

    /// Read and cleared by the page when it appears.
    static var pendingHighlight: SettingsRowID?

    static var storedTab: SettingsTab {
        UserDefaults.standard.string(forKey: tabKey).flatMap(SettingsTab.init(rawValue:)) ?? .general
    }

    static func remember(_ tab: SettingsTab) {
        UserDefaults.standard.set(tab.rawValue, forKey: tabKey)
    }

    /// Posted by `prepare`: a Réglages page already on screen follows it at once.
    static let requested = Notification.Name("app.mirador.settings-navigation")

    /// Call before showing Réglages.
    static func prepare(_ tab: SettingsTab, highlight: SettingsRowID? = nil) {
        remember(tab)
        pendingHighlight = highlight
        NotificationCenter.default.post(name: requested, object: nil)
    }
}

// MARK: - Highlight

extension EnvironmentValues {
    /// The row a search result just jumped to, lit up for a moment.
    @Entry var settingsHighlight: SettingsRowID? = nil
    /// Previews: ImageRenderer cannot draw AppKit text fields, the fields draw their text instead.
    @Entry var drawsFieldsAsText = false
}

extension View {
    /// Marks a row (or a whole list) as a place a search result can scroll to and light up.
    func settingsAnchor(_ id: SettingsRowID, isList: Bool = false) -> some View {
        modifier(SettingsAnchor(id: id, isList: isList))
    }
}

/// A row lights up in `run-soft`; a list gets a `run-soft` halo around it, like a card that
/// waits gets its `signal-soft` one.
private struct SettingsAnchor: ViewModifier {
    let id: SettingsRowID
    let isList: Bool

    @Environment(\.settingsHighlight) private var highlight
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        let isLit = highlight == id
        content
            .background {
                if isLit {
                    if isList {
                        RoundedRectangle(cornerRadius: Theme.Radius.lg + 5, style: .continuous)
                            .fill(Palette.runSoft)
                            .padding(-5)
                    } else {
                        Rectangle().fill(Palette.runSoft)
                    }
                }
            }
            .animation(reduceMotion ? nil : .easeOut(duration: isLit ? 0.15 : 0.8), value: isLit)
            .id(id)
    }
}
