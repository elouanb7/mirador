// The search of « Réglages » (the Mac's `SettingsIndex`): every row of the tabs by its title, its
// line below and other words that find it; then what the tabs hold, so a search finds it too:
// each workspace (by its name, client, callsign and folders, hidden ones included) and the rules
// of each project (by its name and the commands they allow). The keys and the dictation take the
// core's words once it has sent them. A result opens its tab, scrolls to its row and lights it up
// a moment.
import { useState, type KeyboardEvent, type RefObject } from "react";
import type {
  AllowRuleView,
  ApiKeyKind,
  ApiKeyView,
  DictationSettingView,
  PickerStepView,
  StorageKind,
  WorkspaceView,
} from "../types";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Group, Row, Section } from "../components/Layout";
import { KeyCap } from "../components/Tower";
import { compareNames, t, tk, tn } from "../i18n";
import type { SettingsTab } from "./SettingsPage";
import { UPDATES_ANCHOR } from "../updates";

/**
 * Where a result leads: a row of a list by its title (as the page shows it), a section by its
 * title, or an element marked `data-settings-anchor` (a workspace, a project's rules).
 */
export type SettingsAnchor = { row: string } | { section: string } | { id: string };

export interface SettingsEntry {
  tab: SettingsTab;
  title: string;
  subtitle?: string | null;
  /** The « ? » of its row: the line under the title in the results, searched too. */
  hint?: string;
  /** Other words that find it. */
  keywords?: string[];
  anchor: SettingsAnchor;
}

/** The mark of a workspace's row, in « Workspaces ». */
export function workspaceAnchor(id: number): string {
  return `workspace-${id}`;
}

/** The mark of a project's rules, in « Règles ». */
export function rulesAnchor(title: string): string {
  return `rules-${title}`;
}

/** The mark of the hidden workspaces' list. */
export const HIDDEN_WORKSPACES_ANCHOR = "workspaces-hidden";

/** The mark of a key's row, in « Clés API ». */
export function apiKeyAnchor(kind: ApiKeyKind): string {
  return `key-${kind}`;
}

/** The mark of the engines' list, in « Dictée ». */
export const DICTATION_ENGINES_ANCHOR = "dictation-engines";

/** The mark of a place's row, in « Stockage ». */
export function storageAnchor(kind: StorageKind): string {
  return `storage-${kind}`;
}

// MARK: - Rule groups

export interface RuleGroup {
  /** « Tous les projets », or the project's name. */
  title: string;
  global: boolean;
  rules: AllowRuleView[];
}

/** The rules by project: every project first, then each project by name; the core's order inside. */
export function ruleGroups(rules: AllowRuleView[]): RuleGroup[] {
  const groups: RuleGroup[] = [];
  for (const rule of rules) {
    const title = rule.project ?? capitalized(rule.scopeLabel);
    const group = groups.find((g) => g.title === title);
    if (group) group.rules.push(rule);
    else groups.push({ title, global: rule.project === null, rules: [rule] });
  }
  return groups.sort((a, b) => (a.global !== b.global ? (a.global ? -1 : 1) : compareNames(a.title, b.title)));
}

/** « tous les projets » → « Tous les projets ». */
function capitalized(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** The mark of a tool's row, in « Outils d’IA ». */
export function aiToolAnchor(id: string): string {
  return `tool-${id}`;
}

/** The mark of a step's row, in « Choix du projet ». */
export function pickerStepAnchor(kind: PickerStepView["kind"]): string {
  return `picker-${kind}`;
}

export const TOOL_UPDATES_ANCHOR = "tool-updates";
export const HOOKS_ANCHOR = "claude-hooks";
export const OTHER_TOOLS_ANCHOR = "tools-other";
export const OPENROUTER_MODELS_ANCHOR = "openrouter-models";
export const ONE_OFF_FOLDERS_ANCHOR = "one-off-folders";

// MARK: - Words the rows and the search share

/** « Thème de la fenêtre flottante » (the Mac's « Thème de l’encoche »). */
export const FLOAT_THEME_TITLE = tk("Thème de la fenêtre flottante");
export const RAISE_EDITOR_TITLE = tk("Ramener l’éditeur quand une autorisation l’attend");
export const RAISE_EDITOR_HINT = tk(
  "Claude Code pose parfois une autorisation dans l’éditeur, où Mirador ne peut pas y répondre : sa fenêtre passe alors devant.",
);
export const SHORTCUT_TITLE = tk("Raccourci pour ouvrir les conversations");
export const DEFAULT_EDITOR_TITLE = tk("Éditeur des nouvelles sessions");
export const DEFAULT_EDITOR_HINT = tk("Un workspace déjà ouvert ailleurs garde son éditeur.");

/** « Outils d’IA ». */
export const TOOL_UPDATES_TITLE = tk("Mises à jour des outils");
export const USAGE_FROM_CLAUDE_TITLE = tk("Quotas demandés à Claude Code");
export const USAGE_FROM_CLAUDE_HINT = tk("Comme « /usage » dans Claude Code : aucun token dépensé.");
export const CODEX_SESSIONS_TITLE = tk("Afficher les sessions Codex");
export const CODEX_SESSIONS_HINT = tk(
  "En lecture seule. Une session qui attend une approbation paraît en cours : Codex ne l’écrit pas.",
);
export const OTHER_TOOLS_TITLE = tk("Autres outils");

/** « Règles dans CLAUDE.md » (Outils d’IA): the section and its rows read their words from here. */
export const CLAUDE_RULES_TITLE = tk("Règles dans CLAUDE.md");
export const STATUS_RULE_TITLE = tk("Suivi des tâches dans STATUS.md");
export const CLOSING_LINES_TITLE = tk("Lignes de fin des réponses");
/** « Désinstaller Mirador » (Général). */
export const UNINSTALL_TITLE = tk("Désinstaller Mirador");

/** « Clés API » : who pays for the sessions, and the models of OpenRouter. */
export const SESSION_ACCOUNT_TITLE = tk("Compte par défaut");
export const OPENROUTER_MODELS_TITLE = tk("Modèles d’OpenRouter");
export const OPENROUTER_MODELS_HINT = tk("Prix par million de tokens, envoyés puis produits.");

/** « Relecture par Haiku », until the core has sent its words. */
export const DICTATION_REVIEW_TITLE = tk("Relecture par Haiku");
export const DICTATION_REVIEW_SUBTITLE = tk("Corrige le texte dicté, qui part chez Anthropic");

// MARK: - Clés API, Choix du projet, Dictée

/** What finds a key that can pay for a session, « Compte par défaut » and OpenRouter's models. */
const SESSION_WORDS = tk("session, abonnement, compte, facturation, token, mode api, modèle");
const OPENROUTER_WORDS = ["openrouter", "openai", "gpt", "mistral", "grok", "xai", "gemini"];

/** The keys of « Clés API » in the core's order, with their name until the core has sent it. */
const API_KEYS: Array<{ kind: ApiKeyKind; name: string; keywords: string[] }> = [
  { kind: "anthropic", name: "Anthropic", keywords: [SESSION_WORDS, "anthropic", "claude", "haiku"] },
  { kind: "deepseek", name: "DeepSeek", keywords: [SESSION_WORDS, "deepseek"] },
  { kind: "kimi", name: "Kimi", keywords: [SESSION_WORDS, "kimi", "moonshot"] },
  { kind: "meta", name: "Meta", keywords: [SESSION_WORDS, "meta", "muse"] },
  { kind: "zai", name: "Z.ai", keywords: [SESSION_WORDS, "z.ai", "zai", "glm", "zhipu"] },
  { kind: "openrouter", name: "OpenRouter", keywords: [SESSION_WORDS, ...OPENROUTER_WORDS] },
  { kind: "linear", name: "Linear", keywords: ["linear", "issues"] },
  { kind: "typesafe", name: "TypeSafe", keywords: ["typesafe", "jev"] },
  {
    kind: "elevenlabs",
    name: "ElevenLabs",
    keywords: ["elevenlabs", "scribe", tk("dictée"), tk("micro"), tk("voix"), "transcription"],
  },
  {
    kind: "wisprflow",
    name: "Wispr Flow",
    keywords: ["wispr", "flow", tk("dictée"), tk("micro"), tk("voix"), "transcription"],
  },
];

/** « Compte par défaut » and OpenRouter's models once a key is saved, as their rows; then each
 *  key, in the core's words when it has sent them. */
function apiKeyEntries(keys: ApiKeyView[]): SettingsEntry[] {
  const common = [t("clé"), t("clés"), "api", "token", t("trousseau"), "secret"];
  const saved = keys.filter((key) => key.runsSessions && key.saved);
  const accounts: SettingsEntry[] = [];
  if (saved.length > 0) {
    accounts.push({
      tab: "keys",
      title: t(SESSION_ACCOUNT_TITLE),
      keywords: [t(SESSION_WORDS)],
      anchor: { row: t(SESSION_ACCOUNT_TITLE) },
    });
  }
  if (saved.some((key) => key.kind === "openrouter")) {
    accounts.push({
      tab: "keys",
      title: t(OPENROUTER_MODELS_TITLE),
      hint: t(OPENROUTER_MODELS_HINT),
      keywords: [t(SESSION_WORDS), ...OPENROUTER_WORDS],
      anchor: { id: OPENROUTER_MODELS_ANCHOR },
    });
  }
  return [
    ...accounts,
    ...API_KEYS.map((known): SettingsEntry => {
      const key = keys.find((k) => k.kind === known.kind);
      return {
        tab: "keys",
        title: t("Clé {0}", key?.name ?? known.name),
        subtitle: key?.usage ?? null,
        keywords: [...common, ...known.keywords.map((word) => t(word))],
        anchor: { id: apiKeyAnchor(known.kind) },
      };
    }),
  ];
}

const STEP_WORDS: Record<PickerStepView["kind"], string[]> = {
  keywords: [tk("mots-clés")],
  jev: ["jev", "typesafe"],
  haiku: ["claude", "haiku", "anthropic"],
  ollama: ["ollama", "local", "llama"],
};

/** « Choix du projet » : each step, in the core's words. */
function pickerEntries(steps: PickerStepView[]): SettingsEntry[] {
  return steps.map((step) => ({
    tab: "picker",
    title: step.name,
    subtitle: step.detail,
    keywords: [t("choix du projet"), "cascade", t("modèle"), ...STEP_WORDS[step.kind].map((word) => t(word))],
    anchor: { id: pickerStepAnchor(step.kind) },
  }));
}

/** « Dictée » : the engines, then the review in the core's words when it has sent them. */
function dictationEntries(setting: DictationSettingView | null): SettingsEntry[] {
  const reviewTitle = setting?.reviewTitle ?? t(DICTATION_REVIEW_TITLE);
  return [
    {
      tab: "dictation",
      title: t("Moteur de dictée"),
      subtitle: t("Le micro du chat : ElevenLabs ou Wispr Flow, avec leur clé"),
      keywords: [
        t("dictée"),
        t("dicter"),
        t("micro"),
        "microphone",
        t("voix"),
        t("parole"),
        "transcription",
        "elevenlabs",
        "scribe",
        "wispr",
        "superwhisper",
      ],
      anchor: { id: DICTATION_ENGINES_ANCHOR },
    },
    {
      tab: "dictation",
      title: reviewTitle,
      subtitle: t(DICTATION_REVIEW_SUBTITLE),
      keywords: [
        t("dictée"),
        t("relecture"),
        "correction",
        t("corriger"),
        "haiku",
        "claude",
        "anthropic",
        t("ponctuation"),
      ],
      anchor: { row: reviewTitle },
    },
  ];
}

// MARK: - Index

/**
 * Every row of the tabs, in the order of the page. Titles are those the rows show. French keys
 * (`tk`): `settingsEntries` gives them in the interface's language.
 */
const SETTINGS: SettingsEntry[] = [
  {
    tab: "general",
    title: tk("Rechercher une mise à jour"),
    keywords: [tk("version"), tk("installer"), tk("télécharger"), "github"],
    anchor: { id: UPDATES_ANCHOR },
  },
  {
    tab: "general",
    title: tk("Mises à jour automatiques"),
    keywords: [tk("version"), tk("automatique"), tk("télécharger"), "github"],
    anchor: { row: tk("Mises à jour automatiques") },
  },
  {
    tab: "general",
    title: tk("Langue de l’interface"),
    // Kept as they are: whoever reads a language they do not know looks for it in their own.
    keywords: ["langue", "language", "francais", "english", "anglais", "traduction", "translation"],
    anchor: { row: tk("Langue de l’interface") },
  },
  {
    tab: "general",
    title: tk("Monnaie"),
    // In both languages, as for « Langue ».
    keywords: ["monnaie", "devise", "currency", "euro", "dollar", "conversion", "taux", "change", "exchange", "prix"],
    anchor: { row: tk("Monnaie") },
  },
  {
    tab: "general",
    title: tk("Thème"),
    keywords: [tk("apparence"), tk("clair"), tk("sombre"), "mode", tk("nuit"), "auto"],
    anchor: { row: tk("Thème") },
  },
  {
    tab: "general",
    title: tk("Verre"),
    keywords: [tk("transparence"), tk("flou"), tk("profondeur"), tk("matériau")],
    anchor: { row: tk("Verre") },
  },
  {
    tab: "general",
    title: tk("Couleur"),
    keywords: [
      "orange",
      tk("teinte"),
      tk("nuancier"),
      "accent",
      "signal",
      tk("thème"),
      tk("personnaliser"),
      tk("système"),
    ],
    anchor: { row: tk("Couleur") },
  },
  {
    tab: "general",
    title: tk("Bouton Autoriser"),
    keywords: ["style", tk("encre"), tk("sobre")],
    anchor: { row: tk("Bouton Autoriser") },
  },
  {
    tab: "general",
    title: tk("Masquer les workspaces au repos"),
    keywords: [tk("inactifs"), tk("barre latérale"), tk("liste"), tk("cacher"), tk("fenêtre"), tk("épinglés")],
    anchor: { row: tk("Masquer les workspaces au repos") },
  },
  {
    tab: "general",
    title: tk("Icône dans la barre des tâches"),
    keywords: ["taskbar", "dock"],
    anchor: { row: tk("Icône dans la barre des tâches") },
  },
  {
    tab: "general",
    title: tk("Icône dans la zone de notification"),
    keywords: [tk("compteur"), "tray", "systray", tk("barre des menus")],
    anchor: { row: tk("Icône dans la zone de notification") },
  },
  {
    tab: "general",
    title: tk("Ouvrir Mirador à la connexion"),
    keywords: [tk("démarrage"), tk("démarrer"), tk("lancement"), "login", "session"],
    anchor: { row: tk("Ouvrir Mirador à la connexion") },
  },
  {
    tab: "general",
    title: SHORTCUT_TITLE,
    keywords: [tk("raccourci global"), tk("clavier"), tk("touche"), tk("barre de commande"), "conversations", "chat"],
    anchor: { row: SHORTCUT_TITLE },
  },
  {
    tab: "general",
    title: UNINSTALL_TITLE,
    keywords: [tk("supprimer"), tk("enlever"), tk("retirer"), tk("nettoyer"), tk("quitter"), "hooks", "claude.md"],
    anchor: { row: UNINSTALL_TITLE },
  },
  {
    tab: "float",
    title: FLOAT_THEME_TITLE,
    keywords: [tk("apparence"), tk("clair"), tk("sombre"), "mode", tk("nuit"), tk("encoche")],
    anchor: { row: FLOAT_THEME_TITLE },
  },
  {
    tab: "float",
    title: tk("Son à l’arrivée d’une demande"),
    keywords: [tk("sonore"), tk("alerte"), "notification", tk("bruit"), tk("encoche")],
    anchor: { row: tk("Son à l’arrivée d’une demande") },
  },
  {
    tab: "float",
    title: tk("Cartes affichées"),
    keywords: [tk("nombre"), tk("aperçu"), tk("encoche")],
    anchor: { row: tk("Cartes affichées") },
  },
  {
    tab: "float",
    title: RAISE_EDITOR_TITLE,
    hint: RAISE_EDITOR_HINT,
    keywords: [
      tk("mode auto"),
      tk("autorisation"),
      "permission",
      "cursor",
      tk("fenêtre"),
      tk("premier plan"),
      tk("devant"),
      "focus",
      tk("encoche"),
    ],
    anchor: { row: RAISE_EDITOR_TITLE },
  },
  {
    tab: "workspaces",
    title: tk("Détecter les workspaces"),
    subtitle: tk("Les dossiers récents des éditeurs et de Claude Code, et les fichiers .code-workspace"),
    keywords: [tk("détection"), tk("projets"), tk("dossiers"), tk("récents")],
    anchor: { section: tk("Workspaces") },
  },
  {
    tab: "workspaces",
    title: tk("Épingler un workspace"),
    subtitle: tk("En tête de la barre latérale"),
    keywords: [tk("épinglés"), tk("désépingler"), tk("barre latérale")],
    anchor: { section: tk("Workspaces") },
  },
  {
    tab: "workspaces",
    title: tk("Masquer un workspace"),
    subtitle: tk("Ses sessions vont au workspace qui le contient"),
    keywords: [tk("cacher"), tk("retirer")],
    anchor: { section: tk("Workspaces") },
  },
  {
    tab: "workspaces",
    title: tk("Workspaces masqués"),
    subtitle: tk("Un workspace affiché de nouveau reprend les sessions de ses dossiers"),
    keywords: [tk("afficher"), tk("rétablir")],
    anchor: { id: HIDDEN_WORKSPACES_ANCHOR },
  },
  {
    tab: "workspaces",
    title: tk("Tags"),
    subtitle: tk("Renommer, supprimer, ajouter à un workspace"),
    keywords: [tk("étiquettes"), tk("catégories"), tk("fusionner")],
    anchor: { section: tk("Tags") },
  },
  {
    tab: "workspaces",
    title: tk("Dossiers ponctuels"),
    subtitle: tk("Les sessions lancées dans ces dossiers quittent « Non classé » sans workspace"),
    keywords: [tk("ponctuel, ponctuelle, ponctuelles, non classé, toujours, dossiers, exclure, ignorer, scripts")],
    anchor: { id: ONE_OFF_FOLDERS_ANCHOR },
  },
  {
    tab: "editors",
    title: DEFAULT_EDITOR_TITLE,
    hint: DEFAULT_EDITOR_HINT,
    keywords: [tk("lancer"), "session", tk("défaut"), tk("par défaut")],
    anchor: { row: DEFAULT_EDITOR_TITLE },
  },
  {
    tab: "editors",
    title: tk("Éditeurs suivis"),
    subtitle: tk("Ceux dont Mirador suit les sessions"),
    keywords: ["cursor", "vs code", "windsurf", "kiro", "antigravity", "extension"],
    anchor: { section: tk("Éditeurs") },
  },
  {
    tab: "editors",
    title: tk("Relancer la configuration"),
    subtitle: tk("La fenêtre du premier lancement"),
    keywords: [tk("bienvenue"), tk("premier lancement"), tk("configuration")],
    anchor: { section: tk("Éditeurs") },
  },
  {
    tab: "tools",
    title: TOOL_UPDATES_TITLE,
    keywords: [
      "claude",
      "codex",
      "opencode",
      "gemini",
      "cursor agent",
      tk("mise à jour, version, automatique, outil, agent, ia"),
    ],
    anchor: { id: TOOL_UPDATES_ANCHOR },
  },
  {
    tab: "tools",
    title: "Claude Code",
    subtitle: tk(
      "Les hooks qui envoient à Mirador les demandes d’autorisation et les questions, et la ligne d’état qui relève l’usage du forfait",
    ),
    keywords: [
      tk("connecter"),
      tk("déconnecter"),
      "hooks",
      "settings.json",
      "notification",
      "usage",
      tk("forfait"),
      tk("ligne d’état"),
      "statusline",
    ],
    anchor: { id: HOOKS_ANCHOR },
  },
  {
    tab: "tools",
    title: USAGE_FROM_CLAUDE_TITLE,
    hint: USAGE_FROM_CLAUDE_HINT,
    keywords: ["quotas", "usage", tk("forfait"), tk("limites"), tk("5 heures"), tk("semaine"), tk("consommation")],
    anchor: { row: USAGE_FROM_CLAUDE_TITLE },
  },
  {
    tab: "tools",
    title: STATUS_RULE_TITLE,
    subtitle: tk(
      "La règle de ~/.claude/CLAUDE.md qui fait tenir à Claude l’état du projet et les étapes de la tâche en cours",
    ),
    keywords: [
      "status.md",
      "claude.md",
      tk("règle"),
      tk("en cours"),
      tk("tâches"),
      tk("étapes"),
      tk("jauge"),
      tk("état du projet"),
      tk("mémoire"),
      tk("ajouter"),
      tk("retirer"),
    ],
    anchor: { row: STATUS_RULE_TITLE },
  },
  {
    tab: "tools",
    title: CLOSING_LINES_TITLE,
    subtitle: tk(
      "En option : Claude finit ses réponses par « Fait — À valider — Suite », d’où viennent le résumé sous la session et « Réponse proposée »",
    ),
    keywords: [
      "claude.md",
      tk("règle"),
      tk("fait"),
      tk("à valider"),
      tk("suite"),
      tk("résumé"),
      tk("réponse proposée"),
      tk("option"),
    ],
    anchor: { row: CLOSING_LINES_TITLE },
  },
  {
    tab: "tools",
    title: "Codex",
    subtitle: tk("Ses sessions à côté de celles de Claude Code, en lecture seule"),
    keywords: ["openai", "chatgpt", "~/.codex", tk("outil, agent, ia")],
    anchor: { id: aiToolAnchor("codex") },
  },
  {
    tab: "tools",
    title: CODEX_SESSIONS_TITLE,
    hint: CODEX_SESSIONS_HINT,
    keywords: ["codex", "openai", tk("masquer, cacher, lecture seule, sessions")],
    anchor: { row: CODEX_SESSIONS_TITLE },
  },
  {
    tab: "tools",
    title: OTHER_TOOLS_TITLE,
    subtitle: tk("OpenCode, Gemini CLI, Cursor Agent, Mistral Vibe et d’autres : à venir"),
    keywords: [
      "opencode",
      "gemini",
      "cursor agent",
      "mistral",
      "vibe",
      "kimi",
      "grok",
      "hermes",
      "muse",
      "devin",
      "fx",
      "antigravity",
      "copilot",
      "github",
      tk("à venir, prochainement, outil, agent, ia"),
    ],
    anchor: { id: OTHER_TOOLS_ANCHOR },
  },
  {
    tab: "integrations",
    title: "Linear",
    subtitle: tk("Les issues de Linear, une colonne par état, lancées avec Claude"),
    keywords: ["issues", "tickets", tk("clé"), "api"],
    anchor: { row: "Linear" },
  },
  // « Stockage » : the rows' names as the core words them (the Mac's `SettingsEntry.storage`).
  {
    tab: "storage",
    title: tk("Historique de Mirador"),
    subtitle: tk("Demandes, sessions, workspaces et réglages"),
    keywords: [
      tk("espace, disque, taille, place, effacer"),
      tk("historique, durée, période, jours, conserver, base de données, demandes réglées"),
    ],
    anchor: { id: storageAnchor("history") },
  },
  {
    tab: "storage",
    title: tk("Images collées dans le chat"),
    keywords: [tk("espace, disque, taille, place, effacer"), tk("images, captures, chat, vider")],
    anchor: { id: storageAnchor("chatImages") },
  },
  {
    tab: "storage",
    title: tk("Cache de l'app"),
    subtitle: tk("Pages et images déjà affichées ; il se reconstruit tout seul"),
    keywords: [tk("espace, disque, taille, place, effacer"), "cache", "webview", "pages", tk("Vider")],
    anchor: { id: storageAnchor("cache") },
  },
  {
    tab: "storage",
    title: tk("Conversations de Claude Code"),
    keywords: [
      tk("espace, disque, taille, place, effacer"),
      "cleanupPeriodDays",
      tk("conversations, transcriptions, claude code, durée, jours"),
    ],
    anchor: { id: storageAnchor("claudeConversations") },
  },
  {
    tab: "rules",
    title: tk("Toujours autorisé"),
    subtitle: tk("Les commandes que Claude Code ne fait plus valider"),
    keywords: [
      tk("règles"),
      tk("autorisations"),
      "permissions",
      tk("commandes"),
      "allow",
      "settings.local.json",
      tk("ajouter, règle"),
    ],
    anchor: { section: tk("Toujours autorisé") },
  },
];

/** A workspace by its name, its client, its callsign and its folders. */
function workspaceEntries(workspaces: WorkspaceView[], hidden: boolean): SettingsEntry[] {
  return workspaces.map((workspace) => {
    const client = workspace.client?.trim() ? workspace.client : null;
    const detail = [client, workspace.foldersLabel || null].filter((part) => part !== null).join(" · ");
    const folders = workspace.folders.map((folder) => folder.split(/[\\/]/).filter(Boolean).pop() ?? folder);
    return {
      tab: "workspaces",
      title: workspace.name,
      subtitle: hidden ? (detail ? t("Masqué · {0}", detail) : t("Masqué")) : detail || null,
      keywords: [...(client ? [client] : []), workspace.callsign, ...folders],
      anchor: { id: workspaceAnchor(workspace.id) },
    };
  });
}

/** The rules of a project (or of every project), by its name and the commands it allows. */
function ruleEntries(rules: AllowRuleView[]): SettingsEntry[] {
  return ruleGroups(rules).map((group) => {
    const commands = [...new Set(group.rules.flatMap((rule) => words(rule.rule)))].sort();
    const count = group.rules.length;
    return {
      tab: "rules",
      title: t("Règles · {0}", group.title),
      subtitle: tn(count, "{0} règle", "{0} règles"),
      keywords: [t("toujours"), t("autorisé"), t("autorisation"), ...commands],
      anchor: { id: rulesAnchor(group.title) },
    };
  });
}

/** An entry of `SETTINGS` in the interface's language, its anchor as the page shows it. */
function translated(entry: SettingsEntry): SettingsEntry {
  const anchor = entry.anchor;
  return {
    ...entry,
    title: t(entry.title),
    subtitle: entry.subtitle ? t(entry.subtitle) : entry.subtitle,
    hint: entry.hint ? t(entry.hint) : undefined,
    keywords: entry.keywords?.map((word) => t(word)),
    anchor: "row" in anchor ? { row: t(anchor.row) } : "section" in anchor ? { section: t(anchor.section) } : anchor,
  };
}

/**
 * Every entry, tab after tab, in the order of the page, with what the tabs hold; in the
 * interface's language, so that a search finds the words shown.
 */
export function settingsEntries(
  workspaces: WorkspaceView[],
  hidden: WorkspaceView[],
  rules: AllowRuleView[],
  keys: ApiKeyView[] = [],
  dictation: DictationSettingView | null = null,
  pickerSteps: PickerStepView[] = [],
): SettingsEntry[] {
  const at = (tab: SettingsTab) => SETTINGS.filter((entry) => entry.tab === tab).map(translated);
  return [
    ...at("general"),
    ...at("float"),
    ...at("workspaces"),
    ...workspaceEntries(workspaces, false),
    ...workspaceEntries(hidden, true),
    ...at("editors"),
    ...at("tools"),
    ...at("integrations"),
    ...apiKeyEntries(keys),
    ...pickerEntries(pickerSteps),
    ...dictationEntries(dictation),
    ...at("storage"),
    ...at("rules"),
    ...ruleEntries(rules),
  ];
}

// MARK: - Search

/**
 * Lower case, without accents, split on anything that is not a letter or a digit (« l’encoche »
 * gives « l » and « encoche »).
 */
function words(text: string): string[] {
  return text
    .normalize("NFD")
    .replace(/\p{M}+/gu, "")
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word !== "");
}

/**
 * The entries whose words all start a word of the entry, case and accents ignored: « son » finds
 * « Son à l’arrivée… », not « personnelle ». Title, keywords and tab always count; the line
 * below only for words of four letters or more, so that « son » does not find « … de son
 * workspace ».
 */
export function searchSettings(
  query: string,
  entries: SettingsEntry[],
  tabLabel: (tab: SettingsTab) => string,
): SettingsEntry[] {
  const needles = words(query);
  if (needles.length === 0) return [];
  return entries.filter((entry) => {
    const names = words([entry.title, tabLabel(entry.tab), ...(entry.keywords ?? [])].join(" "));
    const sentence = words([entry.subtitle, entry.hint].filter(Boolean).join(" "));
    return needles.every(
      (needle) =>
        names.some((word) => word.startsWith(needle)) ||
        (needle.length >= 4 && sentence.some((word) => word.startsWith(needle))),
    );
  });
}

// MARK: - Field and results

/** « Rechercher », at the top of the tabs; Ctrl F puts the caret in it. ↑ ↓ choose, ↩ opens, Échap clears. */
export function SettingsSearchField(props: {
  value: string;
  shortcut: string;
  inputRef: RefObject<HTMLInputElement | null>;
  onChange: (value: string) => void;
  onMove: (delta: number) => void;
  onSubmit: () => void;
}) {
  const [focused, setFocused] = useState(false);
  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (props.value.trim() === "") return;
      event.preventDefault();
      props.onMove(event.key === "ArrowDown" ? 1 : -1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      props.onSubmit();
    } else if (event.key === "Escape") {
      event.preventDefault();
      if (props.value !== "") props.onChange("");
      else event.currentTarget.blur();
    }
  };
  return (
    <label className={cx("mi-settings-search", focused && "is-focused")}>
      <Icon name="search" size={13} />
      <input
        ref={props.inputRef}
        type="text"
        value={props.value}
        placeholder={t("Rechercher")}
        aria-label={t("Rechercher un réglage")}
        spellCheck={false}
        autoComplete="off"
        onChange={(event) => props.onChange(event.target.value)}
        onKeyDown={onKeyDown}
        onFocus={() => setFocused(true)}
        onBlur={() => setFocused(false)}
      />
      {props.value !== "" ? (
        <button
          type="button"
          className="mi-settings-search-clear"
          title={t("Effacer")}
          aria-label={t("Effacer la recherche")}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => props.onChange("")}
        >
          <Icon name="close" size={10} w={2} />
        </button>
      ) : focused ? null : (
        <KeyCap text={props.shortcut} />
      )}
    </label>
  );
}

/** The settings a search found, grouped by tab; a click opens the tab and lights the row up. */
export function SettingsSearchResults(props: {
  results: SettingsEntry[];
  selected: number | null;
  tabs: Array<{ id: SettingsTab; label: string }>;
  onOpen: (entry: SettingsEntry) => void;
}) {
  if (props.results.length === 0) {
    return (
      <Section title={t("Recherche")}>
        <Group>
          <Row>
            <div className="mi-group-sub">{t("Aucun réglage ne correspond.")}</div>
          </Row>
        </Group>
      </Section>
    );
  }
  return (
    <>
      {props.tabs.map((tab) => {
        const inTab = props.results.filter((entry) => entry.tab === tab.id);
        if (inTab.length === 0) return null;
        return (
          <Section key={tab.id} title={tab.label}>
            <Group>
              {inTab.map((entry) => {
                const index = props.results.indexOf(entry);
                return (
                  <button
                    key={`${entry.tab}/${entry.title}/${index}`}
                    type="button"
                    className={cx("mi-group-row", "mi-settings-result", index === props.selected && "is-selected")}
                    aria-label={`${entry.title}, ${tab.label}`}
                    onClick={() => props.onOpen(entry)}
                  >
                    <span className="mi-group-main">
                      <span className="mi-group-title">{entry.title}</span>
                      {entry.subtitle || entry.hint ? (
                        <span className="mi-group-sub mi-ellipsis">{entry.subtitle || entry.hint}</span>
                      ) : null}
                    </span>
                    <Icon name="chevron" size={11} w={2} />
                  </button>
                );
              })}
            </Group>
          </Section>
        );
      })}
    </>
  );
}

// MARK: - Jump

/** The element a result leads to, in the tab shown. */
function anchorElement(body: HTMLElement, anchor: SettingsAnchor): HTMLElement | null {
  if ("id" in anchor) {
    return body.querySelector<HTMLElement>(`[data-settings-anchor="${CSS.escape(anchor.id)}"]`);
  }
  if ("row" in anchor) {
    const rows = Array.from(body.querySelectorAll<HTMLElement>(".mi-group-row"));
    return rows.find((row) => row.querySelector(".mi-group-title")?.textContent?.trim() === anchor.row) ?? null;
  }
  const sections = Array.from(body.querySelectorAll<HTMLElement>(".mi-section"));
  return (
    sections.find((section) => section.querySelector(".mi-section-title")?.textContent?.trim() === anchor.section) ??
    null
  );
}

/**
 * Scrolls the result's row to the middle and lights it up a moment: a row in `run-soft`, a list
 * with a `run-soft` halo (as a card that waits gets its `signal-soft` one).
 */
/** Scrolls to the anchor and lights it up; false when it is not on screen (yet). */
export function revealAnchor(body: HTMLElement, anchor: SettingsAnchor): boolean {
  const target = anchorElement(body, anchor);
  if (!target) return false;
  const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  target.scrollIntoView({ block: "center", behavior: reduce ? "auto" : "smooth" });
  const isRow = target.classList.contains("mi-group-row");
  const lit = isRow ? target : (target.querySelector<HTMLElement>(".mi-group") ?? target);
  const className = isRow ? "is-search-hit" : "is-search-hit-list";
  lit.classList.remove("is-search-hit", "is-search-hit-list");
  // Restarts the animation when the same row is found twice in a row.
  void lit.offsetWidth;
  lit.classList.add(className);
  lit.addEventListener("animationend", () => lit.classList.remove(className), { once: true });
  return true;
}
