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
    case integrations
    case apiKeys
    case picker
    case dictation
    case rules

    var id: String { rawValue }

    var title: String {
        switch self {
        case .general: "Général"
        case .notch: "Encoche"
        case .workspaces: "Workspaces"
        case .cursor: "Éditeurs"
        case .integrations: "Intégrations"
        case .apiKeys: "Clés API"
        case .picker: "Choix du projet"
        case .dictation: "Dictée"
        case .rules: "Règles"
        }
    }

    var symbol: String {
        switch self {
        case .general: "gearshape"
        case .notch: "rectangle.topthird.inset.filled"
        case .workspaces: "folder"
        case .cursor: "macwindow.on.rectangle"
        case .integrations: "puzzlepiece.extension"
        case .apiKeys: "key"
        case .picker: "arrow.triangle.branch"
        case .dictation: "mic"
        case .rules: "checkmark.shield"
        }
    }
}

// MARK: - Rows

/// What a search result scrolls to and lights up: one row, or one list.
enum SettingsRowID: Hashable {
    case appearance, signalColor, glass, allowButtonStyle
    case sidebarHideIdle
    case dockIcon, menuBarIcon, launchAtLogin, globalShortcut
    case notchHover, notchDelay, notchSound, notchCards
    case workspacesShown, workspacesHidden
    /// One workspace's row, shown or hidden.
    case workspace(Int64)
    case oneOffFolders, scratchFolder
    /// One folder of « Dossiers ponctuels » (its full path).
    case oneOffFolder(String)
    case editorList, defaultEditor, setupAgain
    case liveThumbnails, followUp, hostedSessions
    case claudeCode, usageFromClaudeCode, linearConnection
    case apiKey(ApiKeyKind)
    case pickerStep(PickerStepKind)
    case replySuggestion
    case dictationEngine, dictationReview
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
    static let appearance = SettingsEntry(
        anchor: .appearance, tab: .general, title: "Thème", subtitle: "Auto suit le réglage du Mac",
        keywords: ["apparence", "clair", "sombre", "mode", "nuit", "auto"])
    static let signalColor = SettingsEntry(
        anchor: .signalColor, tab: .general, title: "Couleur",
        subtitle: "Ce qui attend une réponse, « En cours », la sélection et les interrupteurs",
        keywords: ["orange", "teinte", "nuancier", "accent", "signal", "thème", "personnaliser"])
    static let glass = SettingsEntry(
        anchor: .glass, tab: .general, title: "Verre",
        subtitle: "Sur le contenu, il donne de la profondeur. « Réduire la transparence » du Mac le remplace par des fonds pleins.",
        keywords: ["transparence", "flou", "profondeur", "matériau", "liquid glass"])
    static let allowButtonStyle = SettingsEntry(
        anchor: .allowButtonStyle, tab: .general, title: "Bouton Autoriser",
        subtitle: "En couleur, ou à l’encre pour une app plus sobre",
        keywords: ["style", "encre", "sobre"])
    static let sidebarHideIdle = SettingsEntry(
        anchor: .sidebarHideIdle, tab: .general, title: "Masquer les workspaces au repos",
        subtitle: "Dans la barre latérale ; les épinglés et celui ouvert restent visibles",
        keywords: ["inactifs", "barre latérale", "liste", "cacher", "fenêtre", "épinglés"])
    static let dockIcon = SettingsEntry(
        anchor: .dockIcon, tab: .general, title: "Icône dans le Dock",
        subtitle: "Mirador reste dans le Dock quand sa fenêtre est fermée")
    static let menuBarIcon = SettingsEntry(
        anchor: .menuBarIcon, tab: .general, title: "Icône dans la barre des menus",
        subtitle: "Le nombre de demandes en attente, en haut de l’écran",
        keywords: ["compteur"])
    static let launchAtLogin = SettingsEntry(
        anchor: .launchAtLogin, tab: .general, title: "Ouvrir Mirador à la connexion",
        subtitle: "Les demandes arrivent même avant la première ouverture",
        keywords: ["démarrage", "démarrer", "lancement", "login", "session"])
    static let globalShortcut = SettingsEntry(
        anchor: .globalShortcut, tab: .general, title: "Raccourci global",
        subtitle: "Ouvre les conversations depuis n’importe quelle app",
        keywords: ["clavier", "touche", "barre de commande", "conversations", "chat"])

    static let notchHover = SettingsEntry(
        anchor: .notchHover, tab: .notch, title: "Ouvrir au survol",
        subtitle: "Sinon, un clic sur l’encoche l’ouvre",
        keywords: ["pointeur", "souris"])
    static let notchDelay = SettingsEntry(
        anchor: .notchDelay, tab: .notch, title: "Délai avant ouverture",
        subtitle: "Le temps que le pointeur reste sur l’encoche",
        keywords: ["survol", "secondes", "attente"])
    static let notchSound = SettingsEntry(
        anchor: .notchSound, tab: .notch, title: "Son à l’arrivée d’une demande",
        subtitle: "Joué une fois, même si l’encoche est déjà ouverte",
        keywords: ["sonore", "alerte", "notification", "bruit", "tink", "glass"])
    static let notchCards = SettingsEntry(
        anchor: .notchCards, tab: .notch, title: "Cartes affichées",
        subtitle: "Les demandes suivantes restent dans la fenêtre",
        keywords: ["nombre", "aperçu"])

    static let detectWorkspaces = SettingsEntry(
        anchor: .workspacesShown, tab: .workspaces, title: "Détecter les workspaces",
        subtitle: "Les dossiers récents de Cursor et de Claude Code, et les fichiers .code-workspace",
        keywords: ["détection", "projets", "dossiers", "récents"])
    static let pinWorkspace = SettingsEntry(
        anchor: .workspacesShown, tab: .workspaces, title: "Épingler un workspace",
        subtitle: "En tête de la barre latérale",
        keywords: ["épinglés", "désépingler", "barre latérale"])
    static let hideWorkspace = SettingsEntry(
        anchor: .workspacesShown, tab: .workspaces, title: "Masquer un workspace",
        subtitle: "Ses sessions vont au workspace qui le contient",
        keywords: ["cacher", "retirer"])
    static let hiddenWorkspaces = SettingsEntry(
        anchor: .workspacesHidden, tab: .workspaces, title: "Workspaces masqués",
        subtitle: "Un workspace affiché de nouveau reprend les sessions de ses dossiers",
        keywords: ["afficher", "rétablir"])
    static let oneOffFolders = SettingsEntry(
        anchor: .oneOffFolders, tab: .workspaces, title: "Dossiers ponctuels",
        subtitle: "Les sessions lancées dans ces dossiers quittent « Non classé » sans workspace",
        keywords: ["ponctuel", "ponctuelle", "ponctuelles", "non classé", "toujours", "dossiers", "exclure", "ignorer", "scripts"])
    static let scratchFolder = SettingsEntry(
        anchor: .scratchFolder, tab: .workspaces, title: "Dossier des sessions sans workspace",
        subtitle: "Où « Sans workspace » lance une nouvelle conversation ; créé au besoin",
        keywords: ["sans workspace", "brouillon", "libre", "ponctuel", "ponctuelle", "nouvelle conversation", "chat", "mirador"])

    static let editorList = SettingsEntry(
        anchor: .editorList, tab: .cursor, title: "Éditeurs suivis",
        subtitle: "Leurs fenêtres ont leur vignette et passent devant sur « Ouvrir »",
        keywords: ["cursor", "vs code", "windsurf", "kiro", "antigravity", "extension"])
    static let defaultEditor = SettingsEntry(
        anchor: .defaultEditor, tab: .cursor, title: "Éditeur des nouvelles sessions",
        subtitle: "Un workspace déjà ouvert ailleurs garde son éditeur",
        keywords: ["lancer", "session", "défaut", "par défaut"])
    static let setupAgain = SettingsEntry(
        anchor: .setupAgain, tab: .cursor, title: "Relancer la configuration",
        subtitle: "La fenêtre du premier lancement",
        keywords: ["bienvenue", "premier lancement", "configuration"])
    static let liveThumbnails = SettingsEntry(
        anchor: .liveThumbnails, tab: .cursor, title: "Vignettes en direct",
        subtitle: "Un aperçu de chaque fenêtre de l’éditeur sur la carte de son workspace",
        keywords: ["aperçu", "capture", "écran", "enregistrement", "fenêtres"])
    static let followUp = SettingsEntry(
        anchor: .followUp, tab: .cursor, title: "Message de suivi depuis Mirador",
        subtitle: "Fragile : dépend de la mise en page de l’extension Claude Code",
        keywords: ["message à claude", "envoyer", "accessibilité", "fenêtres"])
    static let hostedSessions = SettingsEntry(
        anchor: .hostedSessions, tab: .cursor, title: "Sessions sans éditeur (essai)",
        subtitle: "Le chat lance Claude Code dans Mirador, sans fenêtre d’éditeur",
        keywords: ["terminal", "sans cursor", "lancer dans mirador", "essai", "pty", "claude code", "reprendre"])

    static let usageFromClaudeCode = SettingsEntry(
        anchor: .usageFromClaudeCode, tab: .integrations, title: "Quotas demandés à Claude Code",
        subtitle: "Claude Code lancé sans message, comme « /usage » : aucun token dépensé",
        keywords: ["quotas", "usage", "forfait", "limites", "5 heures", "semaine", "consommation"])

    static let claudeCode = SettingsEntry(
        anchor: .claudeCode, tab: .integrations, title: "Claude Code",
        subtitle: "Les hooks qui envoient à Mirador les demandes d’autorisation et les questions, et la ligne d’état qui relève l’usage du forfait",
        keywords: ["connecter", "déconnecter", "hooks", "settings.json", "notification", "usage", "forfait", "ligne d’état", "statusline"])
    static let linearConnection = SettingsEntry(
        anchor: .linearConnection, tab: .integrations, title: "Linear",
        subtitle: "Les issues au label « claude », lancées avec Claude",
        keywords: ["issues", "tickets"])

    /// The core's title and words replace these once it has sent them.
    static let replySuggestion = SettingsEntry(
        anchor: .replySuggestion, tab: .picker, title: "Réponse proposée",
        subtitle: "Dans le chat, une réponse courte quand Claude finit par « Fait, À valider, Suite »",
        keywords: ["suggestion", "proposer", "répondre", "tab", "chat", "jev", "haiku", "fait", "suite", "valider"])

    /// The core's words replace these once it has sent them.
    static let dictationEngine = SettingsEntry(
        anchor: .dictationEngine, tab: .dictation, title: "Moteur de dictée",
        subtitle: "Le micro du chat (⇧⌘D) : Apple sur le Mac, ou ElevenLabs et Wispr Flow avec leur clé",
        keywords: ["dictée", "dicter", "micro", "microphone", "voix", "parole", "transcription", "apple", "elevenlabs", "scribe", "wispr", "superwhisper"])
    static let dictationReview = SettingsEntry(
        anchor: .dictationReview, tab: .dictation, title: "Relecture par Haiku",
        subtitle: "Corrige les termes techniques, la ponctuation et les erreurs évidentes du texte dicté",
        keywords: ["dictée", "relecture", "correction", "corriger", "haiku", "claude", "anthropic", "ponctuation"])

    static let allowRules = SettingsEntry(
        anchor: .allowRules, tab: .rules, title: "Toujours autorisé",
        subtitle: "Les commandes que Claude Code ne fait plus valider",
        keywords: ["règles", "autorisations", "permissions", "commandes", "allow", "settings.local.json"])

    /// Words that find a key besides its name and purpose.
    static func keywords(for kind: ApiKeyKind) -> [String] {
        let common = ["clé", "clés", "api", "token", "trousseau", "secret"]
        switch kind {
        case .linear: return common + ["linear", "issues"]
        case .anthropic: return common + ["anthropic", "claude", "haiku"]
        case .typeSafe: return common + ["typesafe", "jev"]
        case .elevenLabs: return common + ["elevenlabs", "scribe", "dictée", "micro", "voix", "transcription"]
        case .wisprFlow: return common + ["wispr", "flow", "dictée", "micro", "voix", "transcription"]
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
        let common = ["choix du projet", "cascade", "modèle"]
        switch step {
        case .keywords: return common + ["mots-clés", "mots", "clés"]
        case .apple: return common + ["apple", "intelligence", "local", "foundation"]
        case .jev: return common + ["jev", "typesafe"]
        case .haiku: return common + ["claude", "haiku", "anthropic"]
        case .ollama: return common + ["ollama", "local", "llama"]
        }
    }

    static func fallbackTitle(for step: PickerStepKind) -> String {
        switch step {
        case .keywords: "Mots-clés"
        case .apple: "Modèle d’Apple"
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
        dictation: DictationSettingView? = nil,
        workspaces: [WorkspaceView] = [], setAside: [WorkspaceView] = [], rules: [AllowRuleView] = [],
        oneOffFolders: [OneOffFolderView] = []
    ) -> [SettingsEntry] {
        let keyKinds: [ApiKeyKind] = [.linear, .anthropic, .typeSafe, .elevenLabs, .wisprFlow]
        let keyEntries = keyKinds.map { kind -> SettingsEntry in
            let key = keys.first { $0.kind == kind }
            return SettingsEntry(
                anchor: .apiKey(kind), tab: .apiKeys,
                title: "Clé \(key?.name ?? fallbackTitle(for: kind))",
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
            + [Self.oneOffFolders, scratchFolder] + oneOffFolders.map(oneOffFolderEntry)
        let firstTabs: [SettingsEntry] = [
            appearance, signalColor, glass, allowButtonStyle, sidebarHideIdle, dockIcon, menuBarIcon, launchAtLogin, globalShortcut,
            notchHover, notchDelay, notchSound, notchCards,
        ]
        let lastTabs: [SettingsEntry] = [
            editorList, defaultEditor, setupAgain, liveThumbnails, followUp, hostedSessions,
            claudeCode, usageFromClaudeCode, linearConnection,
        ]
        return firstTabs + workspacesTab + lastTabs + keyEntries + stepEntries
            + [replySuggestionEntry(replySuggestion)] + dictationEntries(dictation)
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
                subtitle: hidden ? (detail.isEmpty ? "Masqué" : "Masqué · \(detail)") : (detail.isEmpty ? nil : detail),
                keywords: [client, workspace.callsign].compactMap { $0 } + folders)
        }
    }

    /// A folder of « Dossiers ponctuels », by its path's words.
    private static func oneOffFolderEntry(_ folder: OneOffFolderView) -> SettingsEntry {
        SettingsEntry(
            anchor: .oneOffFolder(folder.path), tab: .workspaces,
            title: folder.label,
            subtitle: "Dossier ponctuel",
            keywords: ["ponctuel", "ponctuelle", "dossier"])
    }

    /// The rules of a project (or of every project), by its name and the commands it allows.
    private static func ruleEntries(_ rules: [AllowRuleView]) -> [SettingsEntry] {
        AllowRulesTab.groups(of: rules, filter: "").enumerated().map { index, group in
            let commands = Set(group.rules.flatMap { words(of: $0.rule) })
            return SettingsEntry(
                // The first card answers to the list's own anchor (see `AllowRulesTab`).
                anchor: index == 0 ? .allowRules : .allowRulesGroup(group.title), tab: .rules,
                title: "Règles · \(group.title)",
                subtitle: group.total == 1 ? "1 règle" : "\(group.total) règles",
                keywords: ["toujours", "autorisé", "autorisation"] + commands.sorted())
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
    /// (« l’encoche » gives « l » and « encoche »).
    static func words(of text: String) -> [String] {
        text.folding(options: [.caseInsensitive, .diacriticInsensitive], locale: Locale(identifier: "fr_FR"))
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

    /// Call before showing Réglages.
    static func prepare(_ tab: SettingsTab, highlight: SettingsRowID? = nil) {
        remember(tab)
        pendingHighlight = highlight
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
