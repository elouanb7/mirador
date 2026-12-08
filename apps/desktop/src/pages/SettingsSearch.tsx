// The search of « Réglages » (the Mac's `SettingsIndex`): every row of the tabs by its title, its
// line below and other words that find it; then what the tabs hold, so a search finds it too:
// each workspace (by its name, client, callsign and folders, hidden ones included) and the rules
// of each project (by its name and the commands they allow). The keys and the dictation take the
// core's words once it has sent them. A result opens its tab, scrolls to its row and lights it up
// a moment.
import { useState, type KeyboardEvent, type RefObject } from "react";
import type { AllowRuleView, ApiKeyKind, ApiKeyView, DictationSettingView, WorkspaceView } from "../types";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Group, Row, Section } from "../components/Layout";
import { KeyCap } from "../components/Tower";
import type { SettingsTab } from "./SettingsPage";

/**
 * Where a result leads: a row of a list by its title (as the page shows it), a section by its
 * title, or an element marked `data-settings-anchor` (a workspace, a project's rules).
 */
export type SettingsAnchor = { row: string } | { section: string } | { id: string };

export interface SettingsEntry {
  tab: SettingsTab;
  title: string;
  subtitle?: string | null;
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
  return groups.sort((a, b) => (a.global !== b.global ? (a.global ? -1 : 1) : a.title.localeCompare(b.title, "fr")));
}

/** « tous les projets » → « Tous les projets ». */
function capitalized(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

// MARK: - Clés API, Dictée, Sans éditeur

/** « Sans éditeur » (Éditeurs): the row reads its words from here. */
export const HOSTED_SESSIONS_TITLE = "Sessions sans éditeur (essai)";
export const HOSTED_SESSIONS_SUBTITLE = "Le chat lance Claude Code dans Mirador, sans fenêtre d’éditeur";

/** « Relecture par Haiku », until the core has sent its words. */
export const DICTATION_REVIEW_TITLE = "Relecture par Haiku";
export const DICTATION_REVIEW_SUBTITLE =
  "Corrige les termes techniques, la ponctuation et les erreurs évidentes du texte dicté";

/** The keys of « Clés API » in the core's order, with their name until the core has sent it. */
const API_KEYS: Array<{ kind: ApiKeyKind; name: string; keywords: string[] }> = [
  { kind: "anthropic", name: "Anthropic", keywords: ["anthropic", "claude", "haiku"] },
  { kind: "typesafe", name: "TypeSafe", keywords: ["typesafe", "jev"] },
  {
    kind: "elevenlabs",
    name: "ElevenLabs",
    keywords: ["elevenlabs", "scribe", "dictée", "micro", "voix", "transcription"],
  },
  { kind: "wisprflow", name: "Wispr Flow", keywords: ["wispr", "flow", "dictée", "micro", "voix", "transcription"] },
];

/** Each key, in the core's words when it has sent them. */
function apiKeyEntries(keys: ApiKeyView[]): SettingsEntry[] {
  const common = ["clé", "clés", "api", "token", "trousseau", "secret"];
  return API_KEYS.map((known) => {
    const key = keys.find((k) => k.kind === known.kind);
    return {
      tab: "keys",
      title: `Clé ${key?.name ?? known.name}`,
      subtitle: key?.purpose ?? null,
      keywords: [...common, ...known.keywords],
      anchor: { id: apiKeyAnchor(known.kind) },
    };
  });
}

/** « Dictée » : the engines, then the review in the core's words when it has sent them. */
function dictationEntries(setting: DictationSettingView | null): SettingsEntry[] {
  const reviewTitle = setting?.reviewTitle ?? DICTATION_REVIEW_TITLE;
  return [
    {
      tab: "dictation",
      title: "Moteur de dictée",
      subtitle: "Le micro du chat : ElevenLabs ou Wispr Flow, avec leur clé",
      keywords: [
        "dictée",
        "dicter",
        "micro",
        "microphone",
        "voix",
        "parole",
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
      subtitle: setting?.reviewDetail ?? DICTATION_REVIEW_SUBTITLE,
      keywords: ["dictée", "relecture", "correction", "corriger", "haiku", "claude", "anthropic", "ponctuation"],
      anchor: { row: reviewTitle },
    },
  ];
}

// MARK: - Index

/** Every row of the tabs, in the order of the page. Titles are those the rows show. */
const SETTINGS: SettingsEntry[] = [
  {
    tab: "general",
    title: "Thème",
    subtitle: "Auto suit le réglage du système",
    keywords: ["apparence", "clair", "sombre", "mode", "nuit", "auto"],
    anchor: { row: "Thème" },
  },
  {
    tab: "general",
    title: "Verre",
    subtitle: "Sur le contenu, il donne de la profondeur",
    keywords: ["transparence", "flou", "profondeur", "matériau"],
    anchor: { row: "Verre" },
  },
  {
    tab: "general",
    title: "Couleur",
    subtitle: "Ce qui attend une réponse, « En cours », la sélection et les interrupteurs",
    keywords: ["orange", "teinte", "nuancier", "accent", "signal", "thème", "personnaliser"],
    anchor: { row: "Couleur" },
  },
  {
    tab: "general",
    title: "Bouton Autoriser",
    subtitle: "En couleur, ou à l’encre pour une app plus sobre",
    keywords: ["style", "encre", "sobre"],
    anchor: { row: "Bouton Autoriser" },
  },
  {
    tab: "general",
    title: "Masquer les workspaces au repos",
    subtitle: "Dans la barre latérale ; les épinglés et celui ouvert restent visibles",
    keywords: ["inactifs", "barre latérale", "liste", "cacher", "fenêtre", "épinglés"],
    anchor: { row: "Masquer les workspaces au repos" },
  },
  {
    tab: "general",
    title: "Icône dans la barre des tâches",
    subtitle: "Mirador reste dans la barre des tâches quand sa fenêtre est fermée",
    keywords: ["taskbar", "dock"],
    anchor: { row: "Icône dans la barre des tâches" },
  },
  {
    tab: "general",
    title: "Icône dans la zone de notification",
    subtitle: "Le nombre de demandes en attente, près de l’horloge",
    keywords: ["compteur", "tray", "systray", "barre des menus"],
    anchor: { row: "Icône dans la zone de notification" },
  },
  {
    tab: "general",
    title: "Ouvrir Mirador à la connexion",
    subtitle: "Dans la zone de notification, sans la fenêtre",
    keywords: ["démarrage", "démarrer", "lancement", "login", "session"],
    anchor: { row: "Ouvrir Mirador à la connexion" },
  },
  {
    tab: "general",
    title: "Raccourci global",
    subtitle: "Ouvre les conversations depuis n’importe quelle app",
    keywords: ["clavier", "touche", "barre de commande", "conversations", "chat"],
    anchor: { row: "Raccourci global" },
  },
  {
    tab: "float",
    title: "Son à l’arrivée d’une demande",
    subtitle: "Joué une fois, quand la fenêtre flottante s’ouvre",
    keywords: ["sonore", "alerte", "notification", "bruit", "encoche"],
    anchor: { row: "Son à l’arrivée d’une demande" },
  },
  {
    tab: "float",
    title: "Cartes affichées",
    subtitle: "Les demandes suivantes restent dans la fenêtre",
    keywords: ["nombre", "aperçu", "encoche"],
    anchor: { row: "Cartes affichées" },
  },
  {
    tab: "workspaces",
    title: "Détecter les workspaces",
    subtitle: "Les dossiers récents des éditeurs et de Claude Code, et les fichiers .code-workspace",
    keywords: ["détection", "projets", "dossiers", "récents"],
    anchor: { section: "Workspaces" },
  },
  {
    tab: "workspaces",
    title: "Épingler un workspace",
    subtitle: "En tête de la barre latérale",
    keywords: ["épinglés", "désépingler", "barre latérale"],
    anchor: { section: "Workspaces" },
  },
  {
    tab: "workspaces",
    title: "Masquer un workspace",
    subtitle: "Ses sessions vont au workspace qui le contient",
    keywords: ["cacher", "retirer"],
    anchor: { section: "Workspaces" },
  },
  {
    tab: "workspaces",
    title: "Workspaces masqués",
    subtitle: "Un workspace affiché de nouveau reprend les sessions de ses dossiers",
    keywords: ["afficher", "rétablir"],
    anchor: { id: HIDDEN_WORKSPACES_ANCHOR },
  },
  {
    tab: "editors",
    title: "Éditeur des nouvelles sessions",
    subtitle: "Un workspace déjà ouvert ailleurs garde son éditeur",
    keywords: ["lancer", "session", "défaut", "par défaut"],
    anchor: { row: "Éditeur des nouvelles sessions" },
  },
  {
    tab: "editors",
    title: "Éditeurs suivis",
    subtitle: "Ceux dont Mirador suit les sessions",
    keywords: ["cursor", "vs code", "windsurf", "kiro", "antigravity", "extension"],
    anchor: { section: "Éditeurs" },
  },
  {
    tab: "editors",
    title: "Relancer la configuration",
    subtitle: "La fenêtre du premier lancement",
    keywords: ["bienvenue", "premier lancement", "configuration"],
    anchor: { section: "Éditeurs" },
  },
  {
    tab: "editors",
    title: HOSTED_SESSIONS_TITLE,
    subtitle: HOSTED_SESSIONS_SUBTITLE,
    keywords: ["terminal", "sans cursor", "lancer dans mirador", "essai", "pty", "claude code", "reprendre"],
    anchor: { row: HOSTED_SESSIONS_TITLE },
  },
  {
    tab: "integrations",
    title: "Claude Code",
    subtitle:
      "Les hooks qui envoient à Mirador les demandes d’autorisation et les questions, et la ligne d’état qui relève l’usage du forfait",
    keywords: [
      "connecter",
      "déconnecter",
      "hooks",
      "settings.json",
      "notification",
      "usage",
      "forfait",
      "ligne d’état",
      "statusline",
    ],
    anchor: { row: "Claude Code" },
  },
  {
    tab: "integrations",
    title: "Quotas demandés à Claude Code",
    subtitle: "Claude Code lancé sans message, comme « /usage » : aucun token dépensé",
    keywords: ["quotas", "usage", "forfait", "limites", "5 heures", "semaine", "consommation"],
    anchor: { row: "Quotas demandés à Claude Code" },
  },
  {
    tab: "picker",
    title: "Modèle de secours",
    subtitle: "Quand les mots-clés ne suffisent pas à choisir le projet",
    keywords: ["choix du projet", "cascade", "modèle", "mots-clés", "ollama", "local", "llama", "claude", "haiku"],
    anchor: { row: "Modèle de secours" },
  },
  {
    tab: "rules",
    title: "Toujours autorisé",
    subtitle: "Les commandes que Claude Code ne fait plus valider",
    keywords: ["règles", "autorisations", "permissions", "commandes", "allow", "settings.local.json"],
    anchor: { section: "Toujours autorisé" },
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
      subtitle: hidden ? (detail ? `Masqué · ${detail}` : "Masqué") : detail || null,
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
      title: `Règles · ${group.title}`,
      subtitle: count === 1 ? "1 règle" : `${count} règles`,
      keywords: ["toujours", "autorisé", "autorisation", ...commands],
      anchor: { id: rulesAnchor(group.title) },
    };
  });
}

/** Every entry, tab after tab, in the order of the page, with what the tabs hold. */
export function settingsEntries(
  workspaces: WorkspaceView[],
  hidden: WorkspaceView[],
  rules: AllowRuleView[],
  keys: ApiKeyView[] = [],
  dictation: DictationSettingView | null = null,
): SettingsEntry[] {
  const at = (tab: SettingsTab) => SETTINGS.filter((entry) => entry.tab === tab);
  return [
    ...at("general"),
    ...at("float"),
    ...at("workspaces"),
    ...workspaceEntries(workspaces, false),
    ...workspaceEntries(hidden, true),
    ...at("editors"),
    ...at("integrations"),
    ...apiKeyEntries(keys),
    ...at("picker"),
    ...dictationEntries(dictation),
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
    const sentence = words(entry.subtitle ?? "");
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
        placeholder="Rechercher"
        aria-label="Rechercher un réglage"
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
          title="Effacer"
          aria-label="Effacer la recherche"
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
      <Section title="Recherche">
        <Group>
          <Row>
            <div className="mi-group-sub">Aucun réglage ne correspond.</div>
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
                      {entry.subtitle ? <span className="mi-group-sub mi-ellipsis">{entry.subtitle}</span> : null}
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
export function revealAnchor(body: HTMLElement, anchor: SettingsAnchor): void {
  const target = anchorElement(body, anchor);
  if (!target) return;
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
}
