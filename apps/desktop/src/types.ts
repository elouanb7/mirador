// The JSON the Tauri shell sends (src-tauri/src/views.rs): the core's ready-to-draw views.
// Every word below comes from the core; the interface only lays them out.

/** « terminal »: a session Mirador runs waits on a screen of Claude Code in its terminal. */
export type RequestKind = "permission" | "question" | "notice" | "terminal";
export type SessionState = "running" | "waiting" | "review" | "idle" | "error";
export type WorkspaceStatus = "suggested" | "validated" | "ignored";
export type Appearance = "auto" | "light" | "dark";
/** The floating window's: dark by default, whatever the app's; « app »: the same. */
export type NotchAppearance = "dark" | "light" | "app";
export type AllowButtonStyle = "color" | "ink";
/** VS Code and its forks (the Claude Code extension), JetBrains IDEs, terminals. */
export type EditorFamily = "vscode" | "jetbrains" | "terminal";
export type Platform = "windows" | "linux" | "macos";

export interface QuestionView {
  question: string;
  header: string | null;
  /** The labels, in order: what an answer sends back. */
  options: string[];
  multiSelect: boolean;
  /** Each option with its explanation and preview, same order as `options`. */
  details: QuestionOptionView[];
}

/** An option as Claude Code shows it: label, explanation, optional preview (ASCII mockup, code). */
export interface QuestionOptionView {
  label: string;
  description: string | null;
  preview: string | null;
}

export interface RequestView {
  id: number;
  kind: RequestKind;
  /** « Projet · session ». */
  label: string;
  workspaceId: number | null;
  /** The workspace's name, or « Non classé ». */
  project: string;
  session: string | null;
  /** « Claude veut lancer une commande. » */
  sentence: string;
  /** The command, the file, the URL: shown as code, never cut. */
  detail: string | null;
  questions: QuestionView[];
  /** Rules « Toujours » can add: « Bash(npm test) · ce projet ». */
  rules: string[];
  fromSubagent: boolean;
  receivedAt: number;
  /** « il y a 4 min ». */
  receivedLabel: string;
  /** Where « Ouvrir » takes it: its session's app (« Cursor », « Kiro »). */
  opensIn: string;
  /** Its session, to find the session's figures. */
  sessionId: string;
  /** The tool Claude wants to use (« Bash », « Edit »), for a permission. */
  tool: string | null;
  /** « COO·TOURNÉES », or the folder's for « Non classé ». */
  callsign: string;
  /** Its session runs in Mirador (Sessions sans éditeur): « Ouvrir » shows it in the chat. */
  hosted: boolean;
  /**
   * A permission Claude Code shows in the editor, which Mirador cannot give: « Autorisation à
   * donner dans Cursor. » The card offers « Ouvrir dans Cursor » only, never Autoriser.
   */
  editorPrompt: string | null;
  /**
   * For « terminal »: the screen, its words and its buttons (`sentence` is its title, `detail`
   * the command a permission prompt shows). Its id is negative.
   */
  terminal: TerminalDialogView | null;
}

export interface SessionView {
  sessionId: string;
  workspaceId: number | null;
  label: string;
  state: SessionState;
  stateLabel: string;
  summary: string | null;
  lastActivityAt: number;
  /** « il y a 5 min », from the core. */
  lastActivityLabel: string;
  inEditor: boolean;
  /** Where it runs, `~/…` under the home folder. */
  folder: string;
  /** The tokens it used; null before the first answer (or without a transcript). */
  tokens: SessionTokensView | null;
  /** The app it runs in, when the hook told it: « Cursor », « Windsurf ». */
  hostName: string | null;
  /** Where « Ouvrir » takes it: « Kiro » in « Ouvrir dans Kiro ». */
  opensIn: string;
  /** Its workspace's callsign (« COO·TOURNÉES »), or its folder's for « Non classé ». */
  callsign: string;
  /** No workspace covers it and the user set it apart from « Non classé » (« Ponctuelle »). */
  oneOff: boolean;
  /** When it started (ms); 0 when unknown. */
  startedAt: number;
  /** « 1 h 25 »: to now while it works, to its last activity once it rests. */
  durationLabel: string | null;
  /** « 18:20 ». */
  lastActivityClock: string;
  /** Its own name, without its project: the one Claude Code shows, else its first prompt. */
  title: string;
  /** Pinned in Mirador (« Épingler »). */
  pinned: boolean;
  /** Claude Code holds at least one bookmarked answer of it. */
  bookmarked: boolean;
  /** Mirador runs it: a message can be sent from here. */
  hosted: boolean;
  /** How freely it works; null while Claude Code has not said. */
  mode: PermissionMode | null;
  /** « Accès complet »; empty while unknown. */
  modeLabel: string;
  /** « Codex », for a session that is not Claude Code's. */
  agentLabel: string | null;
  /** Mirador only reads it (Codex): nothing can be sent to it. */
  readOnly: boolean;
  /** It works in an isolated copy of its project. */
  inCopy: boolean;
}

/** Claude Code's permission modes, as the user picks them (core `permission_modes`). */
export type PermissionMode = "supervised" | "acceptEdits" | "auto" | "fullAccess" | "plan" | "dontAsk";

export interface SessionTokensView {
  /** Every token of the conversation, subagents included. */
  total: number;
  /** « 1,2 M tokens ». */
  totalLabel: string;
  context: number | null;
  /** « contexte 84 k ». */
  contextLabel: string | null;
  /** The breakdown, as a sentence. */
  detail: string;
  /** « ≈ 412,30 $ au tarif de l'API ». */
  costLabel: string;
  /** Model by model, kind by kind. */
  costLines: TokenCostLineView[];
  /** What the API-equivalent cost means, and the date of the prices. */
  costNote: string;
  /** « Équivalent API », or « Coût estimé » for a session paid with a key. */
  costTitle: string;
  /** « 18,4 M », for a box of figures. */
  totalShort: string;
  /** « 142 k ». */
  contextShort: string | null;
  /** « ≈ 31,20 $ ». */
  costShort: string;
  /** The model that cost the most: « Opus 5.5 ». */
  model: string | null;
}

export interface TokenCostLineView {
  /** « Opus 5.5 · cache lu ». */
  label: string;
  /** « 1,1 M ». */
  amount: string;
  /** « 0,22 $ ». */
  cost: string;
}

/** An editor Mirador knows (Réglages › Éditeurs, first setup). */
export interface EditorView {
  /** `cursor`, `vscode`, `windsurf`…: what `SettingsView.editor` and `editors` hold. */
  id: string;
  /** « Cursor », « VS Code ». */
  name: string;
  family: EditorFamily;
  /** Found on this machine. */
  installed: boolean;
  /** The Claude Code extension is installed in it. */
  claudeExtension: boolean;
  /** New sessions can start there with a prompt filled in. */
  canLaunch: boolean;
  bundleIdentifier: string | null;
}

export interface ProjectStatusView {
  done: string[];
  toValidate: string[];
  next: string[];
  blockers: string[];
  updatedAt: number | null;
  /** « il y a 2 h », from the core. */
  updatedLabel: string | null;
  /** Each « En cours : <tâche> » section, in the file's order, with the session that writes it. */
  tasks: TaskProgressView[];
}

/** « ## En cours : Renommer les sessions » of a STATUS.md and its checklist. */
export interface TaskProgressView {
  /** « Renommer les sessions »; empty when the heading names no task. */
  title: string;
  steps: TaskStepView[];
  doneCount: number;
  totalCount: number;
  /** « 3/7 ». */
  progressLabel: string;
  /** « Renommer les sessions · 3 étapes faites sur 7 », the folder first when there are several. */
  summaryLabel: string;
  /** The session known to write this section; null when none is (by hand, `sed`, before Mirador). */
  sessionId: string | null;
  /** That session's name, as the lists show it; null without one. */
  sessionName: string | null;
}

export interface TaskStepView {
  text: string;
  done: boolean;
  /** The first step not ticked: the one under way. */
  current: boolean;
}

/** The STATUS.md of one folder of a workspace. */
export interface FolderStatusView {
  /** « portail ». */
  name: string;
  /** `~/Code/atelier/portail`. */
  folder: string;
  status: ProjectStatusView;
  /** « 2 à valider · 1 bloquant »; empty when nothing asks for the user. */
  countsLabel: string;
  /** « 2 tâches en cours » when the file has several « En cours » sections. */
  tasksLabel: string | null;
}

export interface WorkspaceView {
  id: number;
  name: string;
  client: string | null;
  /** « COO·TOURNÉES ». */
  callsign: string;
  reposLabel: string;
  /** Its folders' names alone: « portail · studio ». */
  foldersLabel: string;
  /** Place in the sidebar (0 first): by activity, then by name (the core's order). */
  sidebarRank: number;
  folders: string[];
  /** The user's tags (« Freelance »), as given. */
  tags: string[];
  status: WorkspaceStatus;
  statusLabel: string;
  state: SessionState;
  stateLabel: string;
  waitingCount: number;
  runningCount: number;
  /** « 2 demandes », « 2 en cours », or the state's word: the card's badge. */
  badgeLabel: string;
  lastLine: string;
  lastOpenedAt: number | null;
  /** « 18:20 ». */
  lastOpenedClock: string | null;
  /** « 15:07 » today, « hier », « avant-hier », « il y a 3 jours »; « — » when never. */
  activityLabel: string;
  pinned: boolean;
  /** The editor it opens in: its latest session's, else the default one (« Cursor »). */
  editorName: string;
  /** `cursor`, `windsurf`… */
  editorId: string;
  editorBundleIdentifier: string | null;
  /** Where a new session starts (« Lancer dans Cursor »). */
  launchEditorName: string;
  projectStatus: ProjectStatusView | null;
  /** The STATUS.md of each folder that has one, the most recently written first. */
  folderStatuses: FolderStatusView[];
  /** The task under way most recently written to, every folder counted. */
  taskProgress: TaskProgressView | null;
  /** « + 1 autre tâche en cours ». */
  otherTasksLabel: string | null;
  /** How many tasks under way besides `taskProgress` (« +2 »). */
  otherTaskCount: number;
  /** Every task under way, `taskProgress` first: the bubble of the overview's gauge. */
  tasksInProgress: TaskProgressView[];
}

/** A tag in use (src-tauri/src/tags.rs; the Mac's `TagView`), with the workspaces carrying it. */
export interface TagView {
  name: string;
  /** Workspaces carrying it. */
  count: number;
  /** « 1 workspace », « 3 workspaces ». */
  countLabel: string;
  /** The workspaces carrying it (hidden ones aside), by name. */
  workspaces: TagWorkspaceView[];
}

export interface TagWorkspaceView {
  id: number;
  name: string;
  /** « COO·TOURNÉES ». */
  callsign: string;
}

/** The tag picker's list for what is typed in it (core `tags::query`). */
export interface TagQueryView {
  /** The tags matching, those starting with the text first; every tag when nothing is typed. */
  items: TagChoiceView[];
  /** The tag « Créer » would add (the text cleaned), when no tag is the same. */
  create: string | null;
  /** « Créer « Chez moi » », with `create`. */
  createLabel: string | null;
  /** The workspace has the most tags it can have: `create` stays, greyed out. */
  full: boolean;
  /** « 8 tags au plus par workspace », with `full`. */
  fullLabel: string | null;
}

export interface TagChoiceView {
  name: string;
  /** The workspace carries it already: ticked. */
  chosen: boolean;
}

export interface CoreSnapshot {
  pending: RequestView[];
  sessions: SessionView[];
  pendingLabel: string;
  runningCount: number;
  /** « 3 en cours », only when some run. */
  runningLabel: string | null;
  reviewCount: number;
  /** « 1 à relire », only when some wait for a review. */
  reviewLabel: string | null;
}

export interface SettingsView {
  /** « Langue » : `fr`, `en`; null follows the system. */
  language: string | null;
  /** « Monnaie » : `EUR`, `USD`…; null follows the system's country. */
  currency: string | null;
  appearance: Appearance;
  notchAppearance: NotchAppearance;
  signalColor: string | null;
  /** « Couleur d’accent du système » : « Couleur » follows the system's accent; `signalColor` waits aside. */
  followSystemAccent: boolean;
  allowButtonStyle: AllowButtonStyle;
  /** « Verre » : « Aussi le contenu » (true) or « Barres seulement ». */
  glassContent: boolean;
  notchOpenOnHover: boolean;
  notchHoverDelayMs: number;
  notchSound: boolean;
  notchCards: number;
  /** « Ramener l’éditeur quand une autorisation l’attend » : only the window, never an answer. */
  raiseEditorForPrompts: boolean;
  globalShortcut: string;
  /** The editor new sessions open in (`EditorView.id`). */
  editor: string;
  /** The editors chosen at setup; empty: every one found with the Claude Code extension. */
  editors: string[];
  /** The first setup was gone through (or skipped). */
  setupDone: boolean;
  historyDays: number;
  launchAtLogin: boolean;
  showInDock: boolean;
  showInMenuBar: boolean;
  /** « Choix du projet » : the cascade's switches (the keywords are always on). */
  pickerJev: boolean;
  pickerHaiku: boolean;
  pickerOllama: boolean;
  /** « Quotas demandés à Claude Code ». */
  usageFromClaudeCode: boolean;
  /** « Afficher les sessions Codex ». */
  showCodexSessions: boolean;
  /** The AI tools Mirador keeps up to date by itself (`AiToolView.id`). */
  autoUpdatedTools: string[];
  /** « Compte par défaut » : an `ApiKeyView.account`; null for the Claude subscription. */
  sessionAccount: string | null;
  /** « Modèles d’OpenRouter », offered with its key. */
  openrouterModels: OpenRouterModel[];
  /** « Réponse proposée » : at the end of Claude's turn, a reply to send (Jev, Claude Haiku). */
  suggestReplies: boolean;
  /** « Masquer les workspaces au repos » : the sidebar drops them (pinned and open ones stay). */
  sidebarHideIdle: boolean;
  /** « Dictée » : the engine chosen. Apple's is the stored default, offered on the Mac only. */
  dictationEngine: DictationEngine;
  /** « Relecture par Haiku » : Claude Haiku corrects the dictated text (with an Anthropic key). */
  dictationReview: boolean;
  /** « Mises à jour automatiques » : at launch then hourly, a new version is downloaded, installed on a click. */
  checkForUpdates: boolean;
}

/** Mirador's updates (src-tauri `updates::UpdateStatus`). */
export interface UpdateStatus {
  /** This build's version. */
  current: string;
  checking: boolean;
  /** The version found, downloading. */
  downloading: string | null;
  /** The version downloaded, waiting for « Installer et relancer ». */
  ready: string | null;
  /** « Nouveautés » : that version's notes, on GitHub. */
  notesUrl: string | null;
  installing: boolean;
  /** The last check asked for found nothing newer. */
  upToDate: boolean;
  error: string | null;
}

/** « Réponse proposée » in Réglages, in the core's words: what leaves the machine, with which key. */
export interface ReplySuggestionSettingView {
  title: string;
  detail: string;
  /** A TypeSafe or Anthropic key is saved: the switch can be turned on. */
  available: boolean;
}

/** Who turns the chat's dictation into text (core `dictation::Engine`). */
export type DictationEngine = "apple" | "elevenlabs" | "wispr_flow";

/** A key of « Clés API ». */
export type ApiKeyKind =
  | "linear"
  | "anthropic"
  | "typesafe"
  | "elevenlabs"
  | "wisprflow"
  | "deepseek"
  | "kimi"
  | "meta"
  | "zai"
  | "openrouter";

/** A key in « Clés API », in the core's words. Never the key itself: only whether one is saved. */
export interface ApiKeyView {
  kind: ApiKeyKind;
  name: string;
  /** What it is for, in a few words. */
  usage: string;
  saved: boolean;
  /** In the keychain, but the system refused to hand it over: « Réessayer ». */
  locked: boolean;
  /** « Enregistrée dans le trousseau. », « Aucune clé. », or the last failure with it. */
  status: string;
  /** No key, and nothing else to say: « Ajouter la clé » says it. */
  isAbsent: boolean;
  /** The provider's page where a key is created (https only). */
  whereToGet: string | null;
  /** « Créer une clé », « Demander l’accès ». */
  getKeyLabel: string;
  /** A session started in Mirador can be paid with it. */
  runsSessions: boolean;
  /** Its account, for « Compte par défaut » and a launch. */
  account: string;
}

/** A model of OpenRouter kept in the settings. */
export interface OpenRouterModel {
  /** `mistralai/mistral-large-4-0`. */
  id: string;
  name: string;
  /** Its window, in tokens. */
  context: number;
}

/** A line of OpenRouter's list. */
export interface OpenRouterChoice {
  model: OpenRouterModel;
  /** « OpenAI ». */
  maker: string;
  /** « 2 $ / 10 $ » per million tokens, sent then produced; empty when unknown. */
  priceLabel: string;
}

/** A step of « Choix du projet », in the core's words. */
export interface PickerStepView {
  kind: "keywords" | "jev" | "haiku" | "ollama";
  name: string;
  enabled: boolean;
  /** Can answer now: key saved, model present, last call worked. */
  available: boolean;
  /** What it sends where, or why it is unavailable. */
  detail: string;
}

/** A tool of « Outils d’IA » (core `ai_tools`). */
export interface AiToolView {
  /** `claude-code`, `codex`, `gemini-cli`… */
  id: string;
  name: string;
  /** Found on this computer. */
  installed: boolean;
  /** Not followed by Mirador yet. */
  upcoming: boolean;
  /** « Installé », « Non installé », « À venir ». */
  state: string;
  /** `~/.codex`; null for a tool to come. */
  folder: string | null;
}

/** The version of a tool's command line, and its update. */
export interface ToolVersionView {
  /** As in `AiToolView`. */
  id: string;
  /** « unknown »: not read yet, or only the tool can tell. */
  state: "unknown" | "upToDate" | "available" | "updating" | "failed";
  /** « Version 2.1.336, la 2.1.355 est disponible ». */
  label: string;
  /** What the last update said, or why Mirador cannot update this copy. */
  note: string | null;
  error: string | null;
  /** « Mettre à jour » has something to do. */
  canUpdate: boolean;
  /** « Automatique » can be offered. */
  updatable: boolean;
}

/** An engine in « Dictée », in the core's words. */
export interface DictationEngineView {
  engine: DictationEngine;
  name: string;
  /** Where the voice goes, in a few words. */
  summary: string;
  /** Its key is saved. */
  available: boolean;
  /** The key it needs, for « Enregistrer la clé ». */
  key: ApiKeyKind | null;
}

/** « Dictée » in Réglages: the engines this platform offers, then « Relecture par Haiku ». */
export interface DictationSettingView {
  engines: DictationEngineView[];
  /** The engine in use here; null before a cloud engine is chosen (none is chosen for the user). */
  chosen: DictationEngine | null;
  reviewTitle: string;
  /** An Anthropic key is saved. */
  reviewAvailable: boolean;
}

export interface SignalPalette {
  signal: string;
  onSignal: string;
  signalSoft: string;
  signalText: string;
}

/** « Monnaie » : its menu, and the rate in use or why amounts are still in dollars. */
export interface CurrencyMenu {
  /** « Système (EUR) ». */
  systemLabel: string;
  /** « Euro (EUR) », by name. */
  options: { code: string; label: string }[];
  status: string | null;
}

/** A language of « Langue » : `fr`, and its name in itself (« Français »). */
export interface LanguageOption {
  code: string;
  name: string;
}

export interface Swatch {
  name: string;
  hex: string;
}

export interface AppState {
  /** The interface's language (`fr`, `en`): the setting's, or the system's. */
  language: string;
  /** Why the core could not start (another Mirador owns the socket…); nothing else is set then. */
  startError: string | null;
  snapshot: CoreSnapshot;
  /**
   * The session whose conversation the chat shows in the focused main window: its requests are
   * answered there, the floating window leaves them out (and makes no sound for them).
   */
  focusedConversation: string | null;
  /** The floating window's count without them: « Aucune demande », « 2 demandes ». */
  notchPendingLabel: string;
  workspaces: WorkspaceView[];
  settings: SettingsView | null;
  /** `accent`: the accent from the same « Couleur » as the signal, light then dark. */
  palettes: { light: SignalPalette; dark: SignalPalette; accent: [SignalPalette, SignalPalette] | null };
  /** The default editor's name (« Cursor »), for what belongs to no workspace. */
  editorLabel: string;
  /** The global shortcut as this system writes it: « Ctrl + Alt + Espace ». */
  shortcutLabel: string;
  /** Why the global shortcut could not be registered, when it could not. */
  shortcutError: string | null;
  platform: Platform;
  /** « lundi 7 décembre ». */
  dayLabel: string;
  /** « Forfait Claude »; null when the core has no reading. */
  usage: UsageView | null;
}

export interface UsageWindowView {
  /** « 5 heures », « Semaine ». */
  name: string;
  /** 0 to 100. */
  usedPercent: number | null;
  /** « 42 % ». */
  percentLabel: string | null;
  /** « Reprise à 16:00 ». */
  resetLabel: string | null;
  /** « 42 % · reprise à 16:00 », the whole line. */
  detail: string;
}

export interface UsageView {
  windows: UsageWindowView[];
  /** The plan's usage page on claude.ai, opened by a click on the usage. */
  pageUrl: string;
}

export interface WorkspaceChoice {
  id: number;
  name: string;
  client: string | null;
}

export interface ProjectSuggestion {
  chosen: number | null;
  choices: WorkspaceChoice[];
}

/** « Suivi des tâches dans STATUS.md » : Mirador's rule in ~/.claude/CLAUDE.md, in the core's words. */
export type StatusRuleState = "missing" | "upToDate" | "outdated" | "personal" | "unreadable";

/** A rule Mirador can add to ~/.claude/CLAUDE.md. */
export type ClaudeRule = "statusFile" | "closingLines";

/** One rule's state and text. */
export interface ClaudeRuleView {
  state: StatusRuleState;
  /** « Pas encore ajoutée », « Déjà en place », « Règle personnelle détectée »… */
  stateLabel: string;
  detail: string;
  /** The block Mirador writes, markers included. */
  ruleText: string;
  /** « Ajouter à CLAUDE.md », « Mettre à jour »; null when there is nothing to write. */
  installLabel: string | null;
  canRemove: boolean;
}

/** « Règles dans CLAUDE.md » : « Suivi des tâches dans STATUS.md », and the closing lines. */
export interface StatusRuleView extends ClaudeRuleView {
  /** `~/.claude/CLAUDE.md`. */
  path: string;
  backupNote: string;
  /** « Lignes de fin des réponses », the option. */
  closingLines: ClaudeRuleView;
}

/** « Désinstaller Mirador » : what Mirador left in Claude Code's files, in the core's words. */
export interface UninstallView {
  /** What goes, one sentence each; empty when nothing is left. */
  items: string[];
  /** What stays, and what is left to do. */
  note: string;
  /** Files Mirador cannot read: nothing is written there. */
  unreadable: string[];
}

/** A row of « Stockage » (src-tauri/src/storage.rs; the Mac's `StorageItemView`). */
export type StorageKind = "history" | "chatImages" | "cache" | "claudeConversations";

export interface StorageItemView {
  kind: StorageKind;
  /** « Images collées dans le chat ». */
  name: string;
  /** « 12 images ». */
  detail: string;
  /** « 1,9 Mo ». */
  size: string;
  bytes: number;
  /** « Effacées après 7 jours ». */
  purge: string;
  /** After how many days it empties itself; null: never. */
  keepDays: number | null;
  /** « Vider » is offered (the images, the cache). */
  canClear: boolean;
  /** Mirador's own files, not Claude Code's conversations. */
  isMirador: boolean;
}

export interface StorageReport {
  items: StorageItemView[];
  /** What Mirador's own rows take together: « 41 Mo ». */
  miradorTotal: string;
}

/** « Activité » (src-tauri/src/recap.rs; the Mac's `RecapView`): a day, a week (Monday to Sunday) or a month. */
export type RecapKind = "day" | "week" | "month";

/** One figure of the head of the page: « Temps actif », « 23 h 40 ». */
export interface RecapFigureView {
  /** « Tokens », « Équivalent API », « Temps actif », « Sessions », then « Jours actifs » (a week, a month) or « Plage » (a day). */
  label: string;
  /** « 51,2 M », « ≈ 84,70 $ », « 23 h 40 », « 12 », « 5 », « 09:12 – 23:40 ». */
  value: string;
  /** « +12 % par rapport à la semaine précédente », « 1 240 réponses », « sur 7 », « 14 h 28 d'amplitude »; null for the others. */
  detail: string | null;
}

/** The tokens against the period before, over as many days as have passed of this one. */
export interface RecapComparisonView {
  /** Rounded and signed: 12, −8, 0. */
  percent: number;
  /** « +12 % par rapport à la semaine précédente », « Autant que le mois précédent ». */
  label: string;
}

/** One day of the period: a bar of the chart. */
export interface RecapDayView {
  /** `2026-12-07`: stable, for the chart's keys. */
  date: string;
  /** Under the bar: « lun. 7 » in a week, « 7 » in a month. */
  label: string;
  /** « lundi 7 décembre ». */
  longLabel: string;
  tokens: number;
  /** « 4,2 M ». */
  tokensShort: string;
  /** Dollars, API equivalent. */
  cost: number;
  /** « ≈ 7,40 $ ». */
  costShort: string;
  /** Minutes Claude was at work that day, every session together. */
  activeMinutes: number;
  /** « 2 h 10 ». */
  activeLabel: string;
  sessions: number;
  /** Its tokens against the period's busiest day, 0 to 1: the bar's height. */
  ratio: number;
  /** Its active time against the period's most active day, 0 to 1. */
  activeRatio: number;
  isToday: boolean;
  /** A day still to come: shown, empty. */
  isFuture: boolean;
  /** « 4,2 M tokens · ≈ 7,40 $ · actif 2 h 10 », « Pas d'activité », « À venir »: the bar's help. */
  summary: string;
}

/** One hour of a day: a bar of « Tokens par heure ». */
export interface RecapHourView {
  /** 0 to 23, local time: stable, for the chart's keys. */
  hour: number;
  /** Under the bar: « 9 h » (English: "9:00"). */
  label: string;
  /** 0 when the day does not tell its hours (`hasHourTokens`). */
  tokens: number;
  /** « 1,2 M ». */
  tokensShort: string;
  /** Minutes Claude was at work in it, every session together (0 to 60). */
  activeMinutes: number;
  /** « 42 min ». */
  activeLabel: string;
  /** Its tokens against the day's busiest hour, 0 to 1: the bar's height. */
  ratio: number;
  /** Its active time against the day's most active hour, 0 to 1: the bar's height when the day does not tell its hours. */
  activeRatio: number;
  /** Today, the hour now. */
  isNow: boolean;
  /** Today, an hour still to come: shown, empty. */
  isFuture: boolean;
  /** « 14 h – 15 h : 1,2 M tokens · actif 42 min », « 14 h – 15 h : à venir »: the bar's help. */
  summary: string;
}

/** A stretch of a day at work, in local minutes of the day. */
export interface RecapSegmentView {
  /** Its first minute, 0 to 1439. */
  startMinute: number;
  /** The minute after its last one, 1 to 1440. */
  endMinute: number;
  /** « 09:12 – 11:40 »: its help. */
  label: string;
}

/** A line of « Fil de la journée »: a workspace's stretches at work that day. */
export interface RecapTimelineRowView {
  /** `workspace-12`, `unsorted`: as in « Tokens par workspace ». */
  id: string;
  /** « COO·TOURNÉES », « Non classé ». */
  label: string;
  /** The workspace, to open its page; null for `unsorted`. */
  workspaceId: number | null;
  /** Its sessions' minutes together, the silences of 5 min or less filled, in order. */
  segments: RecapSegmentView[];
  tokens: number;
  /** « 4,2 M ». */
  tokensShort: string;
  /** Its sessions' minutes together (without the silences filled), as « Tokens par workspace ». */
  activeMinutes: number;
  /** « 2 h 10 ». */
  activeLabel: string;
}

/** A line of « Tokens par workspace », most tokens first. */
export interface RecapWorkspaceView {
  /** `workspace-12`, `unsorted` (« Non classé »), `others` (the smallest together, last). */
  id: string;
  /** « COO·TOURNÉES », « Non classé », « 4 autres ». */
  label: string;
  /** The workspace, to open its page; null for `unsorted` and `others`. */
  workspaceId: number | null;
  tokens: number;
  tokensShort: string;
  cost: number;
  costShort: string;
  activeMinutes: number;
  /** « 6 h 20 ». */
  activeLabel: string;
  sessions: number;
  /** Its tokens over the first line's, 0 to 1: the length of its bar. */
  share: number;
}

/** A window of the plan: 5 hours, or a week. */
export interface RecapQuotaWindowView {
  /** When it started and when it resets, in milliseconds. */
  start: number;
  end: number;
  /** The highest use read in it, 0 to 100. */
  peak: number;
  /** « 46 % ». */
  percentLabel: string;
  /** « lun. 7 · 09:00–14:00 » (5 hours), « Semaine du 1er déc. » (a week). */
  label: string;
  /** Its peak reached the limit (99.5 % or more). */
  reachedLimit: boolean;
}

/** « Forfait Claude »: known only from the readings Claude Code handed over while it ran. */
export interface RecapQuotaView {
  /** « Forfait Claude ». */
  title: string;
  /** « Fenêtres de 5 heures ». */
  fiveHourTitle: string;
  /** « Quota hebdomadaire ». */
  weeklyTitle: string;
  /** 5-hour windows that started in the period; for a day, those that overlap it. */
  windowsUsed: number;
  /** 0 to 100; null without a window. */
  averagePeak: number | null;
  highestPeak: number | null;
  limitReached: number;
  /** « 14 fenêtres de 5 heures utilisées »; null without a window. */
  windowsLabel: string | null;
  /** « Pic moyen 46 % · plus haut 100 % ». */
  peaksLabel: string | null;
  /** « Limite atteinte dans 2 fenêtres », « Limite jamais atteinte ». */
  limitLabel: string | null;
  /** The 5-hour windows, oldest first. */
  windows: RecapQuotaWindowView[];
  /** The weekly windows overlapping the period, oldest first (for a day, its week). */
  weeks: RecapQuotaWindowView[];
  /** Instead of the 5-hour figures when there is no window (no reading yet, history starting later…). */
  emptyLabel: string | null;
  /** « Historique des quotas depuis le 9 décembre. » when the readings began within the period. */
  sinceLabel: string | null;
  /** Where these figures come from (a footnote). */
  note: string;
}

/** « Activité » for one day, week or month, ready to show: every word comes from the core. */
export interface RecapView {
  kind: RecapKind;
  /** 0: the current period, −1 the one before… (never positive). */
  offset: number;
  /** « Activité ». */
  title: string;
  /** « Jour », « Semaine », « Mois »: the page's choices. */
  dayLabel: string;
  weekLabel: string;
  monthLabel: string;
  /** « Aujourd’hui », « Hier », « Mardi 8 décembre », « Semaine du 1er au 7 décembre », « Décembre 2026 ». */
  label: string;
  /** `2026-12-01`, `2026-12-07` (the same for a day). */
  firstDay: string;
  lastDay: string;
  /** Something is kept before this period: the « previous » arrow is on. */
  hasPrevious: boolean;
  /** A later period exists: the « next » arrow is on. */
  hasNext: boolean;
  /** « Jour précédent », « Semaine précédente », « Mois suivant »: the arrows' help. */
  previousLabel: string;
  nextLabel: string;
  tokens: number;
  /** « 51,2 M ». */
  tokensShort: string;
  cost: number;
  /** « ≈ 84,70 $ », « ≈ 84,70 $ + ? » when a model's prices are unknown. */
  costShort: string;
  /** What the API equivalent means (help on the cost). */
  costNote: string;
  /** Minutes Claude was at work, every session together (two at once count once). */
  activeMinutes: number;
  /** « 23 h 40 ». */
  activeLabel: string;
  sessions: number;
  answers: number;
  activeDays: number;
  /** Days of the period up to today (all of them for a past period). */
  elapsedDays: number;
  /** 1, 7, or 28 to 31. */
  dayCount: number;
  /** The head of the page, in order: tokens, API equivalent, active time, sessions, then active days (a week, a month) or span (a day). */
  figures: RecapFigureView[];
  /** null when the period before used no token. Today is set against the day before up to the same hour. */
  comparison: RecapComparisonView | null;
  /** « Tokens par jour ». */
  daysTitle: string;
  /** Every day of a week or month, in order, those to come included (`isFuture`); empty for a day. */
  days: RecapDayView[];
  /** « Tokens par heure ». */
  hoursTitle: string;
  /** A day's 24 hours, in order, those to come included (`isFuture`); empty for a week or month. */
  hours: RecapHourView[];
  /** Every session of the day tells its tokens hour by hour. False for a day kept before Mirador counted them (its conversation since deleted): draw the hours' `activeRatio` instead. False for a week or month. */
  hasHourTokens: boolean;
  /** « Fil de la journée ». */
  timelineTitle: string;
  /** A day's workspaces at work, in the order they started; empty for a week or month. */
  timeline: RecapTimelineRowView[];
  /** Today: the current local minute of the day (0 to 1439), where « now » stands on the thread; null for another day, a week or a month. */
  nowMinute: number | null;
  /** « Tokens par workspace ». */
  workspacesTitle: string;
  /** At most eight lines, the smallest together on the last one. */
  workspaces: RecapWorkspaceView[];
  quota: RecapQuotaView;
  /** « Historique depuis le 3 novembre : Mirador garde ces chiffres… » (a footnote); null before anything is kept. */
  historyNote: string | null;
  /** Instead of the figures and charts when the period has no activity. */
  emptyLabel: string | null;
  /** Mirador is reading the conversations: the figures may still grow (a refresh follows). */
  syncing: boolean;
}

export interface IntegrationStatus {
  settingsPath: string;
  readable: boolean;
  installed: boolean;
  upToDate: boolean;
  otherApps: string[];
  foreignNotifications: string[];
  label: string;
  /** The `mirador-hook` this app would install; null when it is missing from the install. */
  hookPath: string | null;
}

export interface AllowRuleView {
  rule: string;
  scopeLabel: string;
  project: string | null;
  file: string;
}

/** Where « Ajouter des règles » can write: « Tous les projets », then each workspace. */
export interface RuleTargetView {
  title: string;
  /** To give back to the core. */
  file: string;
  /** The same, for the eye: `~/.claude/settings.json`. */
  fileLabel: string;
}

export interface RuleDraftLine {
  /** The rule as it will be written; the line as typed when invalid. */
  rule: string;
  /** New, already allowed, or ignored by Claude Code (then not written). */
  state: "new" | "present" | "invalid";
  /** Why it is invalid, where it is already, or how far it opens. */
  note: string | null;
}

/** What a typed or pasted text would add. */
export interface RuleDraftView {
  rules: RuleDraftLine[];
  /** How many of them show at first. */
  shown: number;
  newCount: number;
  /** « Ajouter 3 règles ». */
  addLabel: string;
  /** About the whole text: the lists of a settings file that are left out. */
  note: string | null;
}

export interface AddedRulesView {
  /** « 3 règles ajoutées · Portail client »; null when there was nothing to write. */
  message: string | null;
  /** The lines not written, to correct; empty when there is none. */
  left: string;
}

/** What the user asked for on a request card. Mirador never answers without one of these. */
export type RequestAction =
  | { type: "allow" }
  | { type: "always"; rule: number }
  | { type: "deny" }
  | { type: "answer"; answers: Record<string, string> }
  | { type: "open" }
  /** A button of a terminal's screen, by its index: its key goes to the session's terminal. */
  | { type: "terminal"; action: number };

// MARK: - Chat (src-tauri/src/chat.rs)

/** A conversation of the chat's list: a Claude Code session. */
export interface ConversationView {
  sessionId: string;
  workspaceId: number | null;
  /** The workspace's name, « Ponctuelle » or « Non classé ». */
  workspaceName: string;
  /** No workspace covers it and the user set it apart from « Non classé ». */
  oneOff: boolean;
  /** The first prompt, shortened, or « Session sans titre ». */
  title: string;
  state: SessionState;
  stateLabel: string;
  /** The last prompt or answer, one line. */
  lastMessage: string | null;
  lastActivityAt: number;
  /** « il y a 5 min »: when the user last wrote in it, else its last activity. */
  timeLabel: string;
  inEditor: boolean;
  folder: string;
  /** « COO·TOURNÉES », or the folder's for « Non classé ». */
  callsign: string;
  /** It runs in Mirador now (« Sessions sans éditeur ») : the chat is its window. */
  hosted: boolean;
  /** Mirador started it, running or stopped since: « Reprendre dans Cursor » continues it. */
  launchedInMirador: boolean;
  /** Pinned in Mirador: listed under « Épinglées ». */
  pinned: boolean;
  /** Claude Code holds at least one bookmarked answer of it. */
  bookmarked: boolean;
}

/** A request launched from the chat, as the chat noted it (the core follows it). */
export interface LaunchArg {
  text: string;
  /** null for « Sans workspace ». */
  workspaceId: number | null;
  /** The scratch folder (`~/…`) of « Sans workspace ». */
  folder: string | null;
  at: number;
  /** The conversations listed at launch. */
  known: string[];
}

export type LaunchedStatus = { status: "waiting" } | { status: "expired" } | { status: "found"; sessionId: string };

export interface ConversationList {
  /** The core's order: what waits first, then by the user's last message. */
  items: ConversationView[];
  launched: LaunchedStatus | null;
}

export type ChatRole = "user" | "assistant" | "tool";
export type DiffKind = "added" | "removed" | "context" | "hunk";

export interface DiffLineView {
  kind: DiffKind;
  text: string;
  /** In the new file, in the old one for a removed line. */
  number: number | null;
}

export interface ChatMessageView {
  /** Stable from one read to the next. */
  id: string;
  role: ChatRole;
  /** Markdown for the user and Claude; one short line for a tool. */
  text: string;
  /** For a tool: the whole command, the full path. */
  detail: string | null;
  at: number;
  /** For a tool: what it printed (its first lines); null until its result is written. */
  output: string | null;
  outputIsError: boolean;
  diff: DiffLineView[];
  added: number;
  removed: number;
  /** `Read`, `Bash`, `get_issue (linear)`. */
  toolName: string | null;
  /** `src/main.rs`, `npm test`. */
  toolTarget: string | null;
  /** What a command does, in Claude's words; null for the other tools. */
  toolDescription: string | null;
  /** « 182 lignes », « code 0 ». */
  toolMeta: string | null;
  /** « 17:52 »; empty when the transcript does not tell. */
  time: string;
  /** « Aujourd’hui », « Hier », « lundi 7 décembre »: the same words for the messages of a day only. */
  day: string;
  /** For the user: the images joined to the message (pasted in the editor, or joined with `@`). */
  images: ChatImageView[];
  /** For the user: the other files joined to the message. */
  files: ChatFileView[];
}

/** A file of a user's message, other than an image: « contrat.pdf », opened at a click. */
export interface ChatFileView {
  /** Absolute; the file may be gone since. */
  path: string;
  name: string;
}

/** An image of a user's message: « image.png 735×112 », the image itself at a click. */
export interface ChatImageView {
  /** Absolute; read with `attachment_preview`. */
  path: string;
  name: string;
  /** « 735×112 »; null when the file does not tell. */
  sizeLabel: string | null;
}

export type LinkKind = "file" | "image" | "link";
export type LinkFilter = "all" | "files" | "links";

/** One item of « Images et liens »: an image or an address Claude showed. */
export interface ChatLinkView {
  kind: LinkKind;
  sender: "user" | "claude";
  /** Short: a path relative to the session's folder, an address without `https://`. */
  name: string;
  /** The full path, address or query. */
  target: string;
  /** What « Ouvrir » opens; null for a search or a pasted image. */
  open: string | null;
  /** « Lu », « Modifié · +42 −9 », « Lien ». */
  label: string;
  /** « Moi », « Claude ». */
  senderLabel: string;
  at: number;
  /** « 17:52 ». */
  time: string;
  messageId: string;
  /** How many of the last messages the thread must hold to show its message. */
  messagesFromEnd: number;
  count: number;
}

export interface ConversationLinksView {
  items: ChatLinkView[];
  total: number;
  files: number;
  links: number;
  messageCount: number;
  /** False when the transcript was too long to be read from its start. */
  complete: boolean;
}

/** A file Claude changed in the conversation. */
export interface ChangedFileView {
  /** Relative to the session's folder, else `~/…`. */
  name: string;
  path: string;
  /** « Créé », « Modifié 3 fois ». */
  label: string;
  added: number;
  removed: number;
  /** « 17:52 », the latest change. */
  time: string;
  /** The latest change's message in the thread. */
  messageId: string;
  /** Messages from that one to the last, both counted: how many the thread must hold. */
  messagesFromEnd: number;
}

/** « Modifications »: the latest changed first. */
export interface ConversationChangesView {
  files: ChangedFileView[];
  /** « +2,8 k », « −217 »; empty when there is none. */
  addedLabel: string;
  removedLabel: string;
}

/** A message holding the words searched. */
export interface ConversationHit {
  messageId: string;
  messagesFromEnd: number;
}

// MARK: - Agents et tâches (src-tauri/src/session_tasks.rs)

/** An agent's content is its conversation, the others' the end of what they printed. */
export type SessionTaskKind = "agent" | "command" | "monitor" | "other";
/** `lost`: the session ended before it, nothing tells how far it went. */
export type SessionTaskState = "atWork" | "done" | "failed" | "stopped" | "lost";

/** An agent a session started, or what it left running in the background. */
export interface SessionTaskView {
  /** Stable from one read to the next. */
  id: string;
  kind: SessionTaskKind;
  /** What it is for (« Lancer les tests »), else the command; one line. */
  title: string;
  /** « Explore · Opus 5.5 » for an agent, the command's first line for a command. */
  detail: string | null;
  state: SessionTaskState;
  /** « En cours », « Terminé », « Échec · code 1 », « Arrêté », « Interrompu ». */
  stateLabel: string;
  /** Milliseconds; 0 when nothing tells. */
  startedAt: number;
  endedAt: number | null;
  /** « En cours depuis 4 min », « Terminé il y a 12 min, en 3 min ». */
  timeLabel: string;
  /** « 12 s », « 4 min »: how long it lasted, or has lasted so far. */
  durationLabel: string | null;
  tokens: number | null;
  /** « 380 k tokens ». */
  tokensLabel: string | null;
  /** At work only, what it does now: « Lecture · src/main.rs », a monitor's last line. */
  activity: string | null;
  /** The agent that started it; null: the session itself. */
  parentId: string | null;
  /** « Lancé par Revue du cœur ». */
  parentLabel: string | null;
}

/** What a session has at work now. */
export interface TasksAtWorkView {
  agents: number;
  commands: number;
  monitors: number;
  others: number;
  total: number;
  /** « 3 agents, 1 commande »; empty when nothing is at work. */
  label: string;
}

export interface SessionTasksView {
  /** Those at work first, then the ended ones, the latest first. */
  items: SessionTaskView[];
  atWork: TasksAtWorkView;
  /** « 45 plus anciens »; null when every one is listed. */
  olderLabel: string | null;
}

/** One agent or task, and what it did. */
export interface TaskContentView {
  /** As it is now. */
  task: SessionTaskView;
  /** The whole command; null for an agent. */
  command: string | null;
  /** For an agent: its last messages, oldest first. */
  messages: ChatMessageView[];
  /** For the others: the end of what it printed; empty when there is none. */
  output: string;
  /** Said beside the output, or in its place. */
  outputNote: string | null;
}

/** Where a chat message goes: a session, a workspace for a new session, or the scratch folder of « Sans workspace ». */
export type ChatTarget =
  { kind: "session"; sessionId: string } | { kind: "workspace"; workspaceId: number } | { kind: "scratch" };

// MARK: - Sessions sans éditeur (src-tauri/src/hosted.rs)

/** A screen Claude Code shows in its terminal before going on. */
export type TerminalDialogKind =
  | "folderTrust"
  | "theme"
  | "login"
  | "apiKey"
  | "bypassPermissions"
  | "mcpServers"
  | "mcpServer"
  | "permission"
  | "continue";

/** What Claude Code waits for in its terminal, and the buttons that answer it. */
export interface TerminalDialogView {
  kind: TerminalDialogKind;
  title: string;
  detail: string;
  /** The buttons' words, the main one first; empty when it is answered elsewhere (« Arrêter » then). */
  actions: string[];
  /** This screen's number, what `answerHostedDialog` answers (never the next screen). */
  id: number;
  /** A permission prompt's own lines (the tool, the command), shown as code. */
  prompt: string[];
}

/** A session Mirador started in this run. */
export interface HostedSessionView {
  sessionId: string;
  running: boolean;
  /** « Lancée dans Mirador, arrêtée quand Mirador quitte », or how it ended. */
  statusLabel: string;
  dialog: TerminalDialogView | null;
  /** The terminal's last lines, when the session ended on its own. */
  screenTail: string[];
  /** The editor « Reprendre dans … » opens (« Cursor »). */
  editorName: string;
  /** « API · DeepSeek » for a session paid with a key. */
  accountLabel: string | null;
  startedAt: number;
}

// MARK: - Dictée (src-tauri/src/dictation.rs)

/** Where a dictation's issue is fixed: Réglages › Clés API, or › Dictée. */
export type DictationFix = "apiKeys" | "dictation";

/** What a dictation needs before it starts, in the core's words. */
export interface DictationSetupView {
  /** « ElevenLabs Scribe ». */
  engineName: string;
  /** Why it cannot run here; null when it can. */
  unavailable: string | null;
  fix: DictationFix | null;
  /** « Relecture par Haiku » runs after each dictation. */
  reviews: boolean;
  /** The recording stops by itself after this long. */
  maxSeconds: number;
}

/** What a recording gave: the text, or why there is none. */
export type TranscriptView =
  { kind: "text"; text: string } | { kind: "issue"; message: string; fix: DictationFix | null };

/** « Relecture par Haiku » : the corrected text, or the raw one. */
export interface DictationReviewView {
  text: string;
  reviewed: boolean;
}

/** A draft with a dictated text in it; `start..end` (UTF-16) is where it went, spaces included. */
export interface SplicedView {
  draft: string;
  start: number;
  end: number;
}

// MARK: - Ponctuelle (core `one_off`)

/** A folder of « Dossiers ponctuels ». */
export interface OneOffFolderView {
  /** The full path, to hand back to `removeOneOffFolder`. */
  path: string;
  /** `~/…` under the home folder. */
  label: string;
}

/** Réglages › Workspaces › « Dossiers ponctuels », and the folder of « Sans workspace ». */
export interface OneOffSettingsView {
  folders: OneOffFolderView[];
  /** Where « Sans workspace » starts a conversation, `~/…`. */
  scratchFolder: string;
  scratchIsDefault: boolean;
  /** What « Par défaut » goes back to (`~/Mirador`). */
  defaultScratchFolder: string;
  /** The editor « Sans workspace » opens. */
  editorName: string;
}

export interface WorkspaceFileView {
  /** Relative to the project: what goes after `@`. */
  path: string;
  name: string;
  /** The folder, relative; empty at the root. */
  dir: string;
}

export interface SlashCommandView {
  /** `/compact`, `/frontend:component`. */
  name: string;
  detail: string;
  argumentHint: string | null;
  source: "builtin" | "user" | "project";
  isSkill: boolean;
  /** Why it cannot go from here, in a line; null when it can. */
  unavailable: string | null;
}

export interface ModelOptionView {
  /** `opus`, or another provider's id. */
  alias: string;
  /** « Opus 5.5 ». */
  label: string;
  /** « par défaut ». */
  detail: string;
  /** Who pays: goes with the alias in `SessionChoice`; null where only the subscription is offered. */
  account: string | null;
  /** « API · DeepSeek, facturé au token »: the title it goes under, with several accounts. */
  section: string | null;
  /** Paid with a key, by the token. */
  billed: boolean;
}

export interface ComposerInfoView {
  models: ModelOptionView[];
  /** What a new session started in Mirador can run: `models`, then those of each key saved. */
  launchModels: ModelOptionView[];
  /** The one it gets without a pick, when « Compte par défaut » is a key. */
  launchDefault: ModelOptionView | null;
  efforts: Array<{ level: string; label: string; rank: number }>;
  /** « Opus 5.5 »; null for a new session. */
  currentModel: string | null;
  currentModelAlias: string | null;
  /** `xhigh`. */
  currentEffort: string | null;
  /** The model and the effort can be chosen from Mirador. */
  modelAndEffort: boolean;
  modelAndEffortHelp: string;
  /** Ultracode was turned on in the session, as far as its transcript tells. */
  ultracode: boolean;
  /** How they go to a new session started in Mirador, where they always can. */
  launchModelAndEffortHelp: string;
  attachments: boolean;
  attachmentsHelp: string;
  commandsHelp: string;
  folder: string | null;
}

/** The `@…` or leading `/…` word under the caret, in UTF-16 units. */
export interface ComposerToken {
  kind: "mention" | "command";
  query: string;
  start: number;
  end: number;
}

/** A file joined to the next message (dropped, pasted, picked). */
export interface AttachmentView {
  kind: "file" | "image";
  /** Absolute. */
  path: string;
  name: string;
  /** An image's « 1462×682 »; null for a file. */
  sizeLabel: string | null;
}

/** One page of a list, from the core. */
export interface PageSlice {
  page: number;
  pages: number;
  start: number;
  end: number;
  /** « 1–10 sur 43 ». */
  label: string;
  hasPrevious: boolean;
  hasNext: boolean;
}
