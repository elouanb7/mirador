// The Tauri commands (src-tauri/src/commands.rs). Each one is called after a click or a key
// press: nothing here answers a request on its own.
import { invoke } from "@tauri-apps/api/core";
import type {
  AiToolView,
  OpenRouterChoice,
  PickerStepView,
  ToolVersionView,
  UpdateStatus,
  AddedRulesView,
  AllowRuleView,
  ApiKeyKind,
  ApiKeyView,
  AppState,
  AttachmentView,
  ChatMessageView,
  ChatTarget,
  ComposerInfoView,
  ComposerToken,
  ConversationChangesView,
  ConversationHit,
  ConversationLinksView,
  ConversationList,
  CurrencyMenu,
  DictationReviewView,
  DictationSettingView,
  DictationSetupView,
  EditorView,
  HostedSessionView,
  IntegrationStatus,
  LanguageOption,
  LaunchArg,
  OneOffSettingsView,
  PageSlice,
  ProjectSuggestion,
  ReplySuggestionSettingView,
  RuleDraftView,
  RuleTargetView,
  RequestAction,
  RequestView,
  SessionTasksView,
  SessionView,
  SettingsView,
  SlashCommandView,
  SplicedView,
  Swatch,
  TaskContentView,
  TaskProgressView,
  TasksAtWorkView,
  TranscriptView,
  WorkspaceFileView,
  WorkspaceView,
  StatusRuleView,
  UninstallView,
  ClaudeRule,
  StorageReport,
  RecapKind,
  RecapView,
  TagQueryView,
  TagView,
} from "./types";
import type { SessionChoice } from "./chat/launch/types";

export const api = {
  state: () => invoke<AppState>("get_state"),

  // Requests
  allow: (id: number) => invoke<void>("allow", { id }),
  allowAlways: (id: number, ruleIndex: number) => invoke<void>("allow_always", { id, ruleIndex }),
  deny: (id: number) => invoke<void>("deny", { id }),
  answerQuestions: (id: number, answers: Record<string, string>) => invoke<void>("answer_questions", { id, answers }),
  /** « Ouvrir » on a request: its editor, or the chat when Mirador runs its session (decided in Rust). */
  openInEditor: (id: number) => invoke<void>("open_in_editor", { id }),

  // Workspaces
  workspaceRequests: (workspaceId: number) => invoke<RequestView[]>("workspace_requests", { workspaceId }),
  workspaceSessions: (workspaceId: number) => invoke<SessionView[]>("workspace_sessions", { workspaceId }),
  allWorkspaces: () => invoke<WorkspaceView[]>("all_workspaces"),
  validateWorkspace: (id: number) => invoke<void>("validate_workspace", { id }),
  ignoreWorkspace: (id: number) => invoke<void>("ignore_workspace", { id }),
  restoreWorkspace: (id: number) => invoke<void>("restore_workspace", { id }),
  createWorkspaceForSession: (sessionId: string) => invoke<number>("create_workspace_for_session", { sessionId }),
  /** The STATUS.md sections a session writes, else the only one nobody is known to write. */
  sessionTasks: (workspaceId: number, sessionId: string, folder: string) =>
    invoke<TaskProgressView[]>("session_tasks", { workspaceId, sessionId, folder }),
  // « Ponctuelle » (core `one_off`)
  setSessionOneOff: (sessionId: string, oneOff: boolean) => invoke<void>("set_session_one_off", { sessionId, oneOff }),
  keepFolderOneOff: (sessionId: string) => invoke<string>("keep_folder_one_off", { sessionId }),
  removeOneOffFolder: (path: string) => invoke<void>("remove_one_off_folder", { path }),
  oneOffSettings: () => invoke<OneOffSettingsView>("one_off_settings"),
  setScratchFolder: (path: string | null) => invoke<void>("set_scratch_folder", { path }),
  normalizeShortcut: (text: string) => invoke<string>("normalize_shortcut", { text }),
  refresh: () => invoke<void>("refresh"),
  pinWorkspace: (id: number, pinned: boolean) => invoke<void>("pin_workspace", { id, pinned }),
  openWorkspace: (workspaceId: number) => invoke<void>("open_workspace", { workspaceId }),
  detectWorkspaces: () => invoke<void>("detect_workspaces"),
  revealFolder: (folder: string) => invoke<void>("reveal_folder", { folder }),
  // Tags (src-tauri/src/tags.rs): each write after a click or ↩.
  /** Every tag on a workspace not hidden, by name, with the workspaces carrying it. */
  workspaceTags: () => invoke<TagView[]>("workspace_tags"),
  /** Cleaned by the core (8 at most); tagging a hidden workspace shows it again. */
  setWorkspaceTags: (id: number, tags: string[]) => invoke<void>("set_workspace_tags", { id, tags }),
  /** On every workspace carrying it; an empty name rejects with the core's sentence. */
  renameTag: (from: string, to: string) => invoke<void>("rename_tag", { from, to }),
  /** Off every workspace, which stay. */
  deleteTag: (name: string) => invoke<void>("delete_tag", { name }),
  /** The tag picker's list: `all` the tags known, `chosen` the workspace's own. Quick: call it at each key. */
  tagQuery: (query: string, all: string[], chosen: string[]) =>
    invoke<TagQueryView>("tag_query", { query, all, chosen }),
  // « Renommer… » and « Épingler » (src-tauri/src/session_naming.rs): each after a click or ↩.
  /** The name goes into the transcript as Claude Code writes it; the name as written, or the refusal's sentence. */
  renameSession: (sessionId: string, name: string) => invoke<string>("rename_session", { sessionId, name }),
  setSessionPinned: (sessionId: string, pinned: boolean) => invoke<void>("set_session_pinned", { sessionId, pinned }),

  // Command bar
  suggestProject: (text: string) => invoke<ProjectSuggestion>("suggest_project", { text }),
  pickProject: (text: string) => invoke<ProjectSuggestion>("pick_project", { text }),
  /** `editorId`: another editor than the project's. */
  launch: (workspaceId: number, text: string, suggestedId: number | null, editorId: string | null = null) =>
    invoke<void>("launch", { workspaceId, text, suggestedId, editorId }),
  launchWithoutWorkspace: (text: string, editorId: string | null = null) =>
    invoke<void>("launch_without_workspace", { text, editorId }),
  /** « Ouvrir » on a session: its editor, or the chat when Mirador runs it (decided in Rust). */
  openSession: (sessionId: string) => invoke<void>("open_session", { sessionId }),

  // Réglages
  updateSettings: (settings: SettingsView) => invoke<void>("update_settings", { settings }),
  swatches: () => invoke<Swatch[]>("signal_swatches"),
  /** « Langue » : the languages after « Système » (`SettingsView.language` null). */
  languages: () => invoke<LanguageOption[]>("interface_languages"),
  /** « Monnaie » : the currencies after « Système » (`SettingsView.currency` null), and the rate. */
  currencyMenu: () => invoke<CurrencyMenu>("currency_menu"),
  /** « Mises à jour » (src-tauri/src/updates.rs): the status, a check, the install. */
  updateStatus: () => invoke<UpdateStatus>("update_status"),
  checkForUpdate: () => invoke<void>("check_for_update"),
  installUpdate: () => invoke<void>("install_update"),
  /** « Quitter quand même » ; `stopping`: with every session Mirador runs. */
  quit: (stopping: boolean) => invoke<void>("quit", { stopping }),
  editors: () => invoke<EditorView[]>("editors"),
  claudeIntegration: () => invoke<IntegrationStatus>("claude_integration"),
  connectClaudeCode: (replaceNotifications: boolean, removeOtherApps: boolean) =>
    invoke<void>("connect_claude_code", { replaceNotifications, removeOtherApps }),
  disconnectClaudeCode: () => invoke<void>("disconnect_claude_code"),
  /** « Règles dans CLAUDE.md » : reads ~/.claude/CLAUDE.md. */
  statusRule: () => invoke<StatusRuleView>("status_rule"),
  /** Writes Mirador's `rules` (a dated copy first): only after a click and its confirmation. */
  installClaudeRules: (rules: ClaudeRule[]) => invoke<StatusRuleView>("install_claude_rules", { rules }),
  removeClaudeRules: (rules: ClaudeRule[]) => invoke<StatusRuleView>("remove_claude_rules", { rules }),
  /** « Désinstaller Mirador » : reads Claude Code's files. */
  uninstallView: () => invoke<UninstallView>("uninstall_view"),
  /** Takes Mirador out of Claude Code's files and the login items, then quits: only after the dialog. */
  uninstall: () => invoke<void>("uninstall"),
  allowRules: () => invoke<AllowRuleView[]>("allow_rules"),
  removeAllowRule: (file: string, rule: string) => invoke<void>("remove_allow_rule", { file, rule }),
  allowRuleTargets: () => invoke<RuleTargetView[]>("allow_rule_targets"),
  /** What `text` would add to `file`: nothing is written. */
  draftAllowRules: (file: string, text: string) => invoke<RuleDraftView>("draft_allow_rules", { file, text }),
  /** Writes the new rules of `text` (after a copy of the file): only on a click. */
  addAllowRules: (file: string, text: string) => invoke<AddedRulesView>("add_allow_rules", { file, text }),
  replySuggestionSetting: () => invoke<ReplySuggestionSettingView>("reply_suggestion_setting"),
  // « Clés API » : a key goes to the core once, to be checked and saved; it never comes back.
  apiKeys: () => invoke<ApiKeyView[]>("api_keys"),
  /** Checked with its provider before it is saved: waits on the network; rejects with the reason. */
  saveApiKey: (kind: ApiKeyKind, key: string) => invoke<void>("save_api_key", { kind, key }),
  removeApiKey: (kind: ApiKeyKind) => invoke<void>("remove_api_key", { kind }),
  /** « Réessayer » after the system refused the keychain; true when the key could be read. */
  retryApiKey: (kind: ApiKeyKind) => invoke<boolean>("retry_api_key", { kind }),
  /** OpenRouter's public list, by maker: waits on the network; nothing about the user is sent. */
  openrouterModels: () => invoke<OpenRouterChoice[]>("openrouter_models"),
  openrouterModelsLimit: () => invoke<number>("openrouter_models_limit"),
  /** « Choix du projet » : the cascade, in its order. */
  pickerSteps: () => invoke<PickerStepView[]>("picker_steps"),
  // « Outils d’IA » (src-tauri/src/ai_tools.rs)
  aiTools: () => invoke<AiToolView[]>("ai_tools"),
  /** As last read: quick. */
  toolVersions: () => invoke<ToolVersionView[]>("tool_versions"),
  /** Reads them again: starts the tools with `--version`, may ask where they are published. */
  checkToolUpdates: () => invoke<void>("check_tool_updates"),
  /** The tool's own update, in the background: a new state tells when it starts and ends. */
  updateTool: (id: string) => invoke<void>("update_tool", { id }),
  /** « Dictée » : the engines this platform offers, in the core's words. */
  dictationSetting: () => invoke<DictationSettingView>("dictation_setting"),
  // « Stockage » (src-tauri/src/storage.rs): each « Vider » only after a click and its confirmation.
  /** Every row, measured now: walks folders (Claude Code's conversations weigh gigabytes). */
  storageReport: () => invoke<StorageReport>("storage_report"),
  clearChatImages: () => invoke<void>("clear_chat_images"),
  /** The web view empties its data on its own time, after this returns, its local storage included. */
  clearWebviewCache: () => invoke<void>("clear_webview_cache"),

  // « Activité » (src-tauri/src/recap.rs): reads Mirador's history only, nothing is sent anywhere.
  /** The day, week or month `offset` steps back (0: today, the current one). Quick: call it at each arrow. */
  recap: (kind: RecapKind, offset: number) => invoke<RecapView>("recap", { kind, offset }),
  /** Reads the conversations that changed into the history, in the background: call it when the page opens.
   * Returns at once; the usual refresh follows when the history grew (then call `recap` again). */
  refreshRecap: () => invoke<void>("refresh_recap"),

  // Chat
  conversations: (launched: LaunchArg | null) => invoke<ConversationList>("chat_conversations", { launched }),
  messages: (sessionId: string, limit: number) => invoke<ChatMessageView[]>("chat_messages", { sessionId, limit }),
  conversationModel: (sessionId: string) => invoke<string | null>("chat_model", { sessionId }),
  /**
   * « Réponse proposée » : the reply to propose once Claude's turn is over (null when off, while
   * Claude works, or on any failure). Waits a few seconds at most; nothing is sent to Claude.
   */
  replySuggestion: (sessionId: string) => invoke<string | null>("reply_suggestion", { sessionId }),
  usageMissingLabel: () => invoke<string>("usage_missing_label"),
  markSessionRead: (sessionId: string) => invoke<void>("mark_session_read", { sessionId }),
  /** The conversation the chat shows in the focused window (null: none): the floating window leaves its requests out. */
  setFocusedConversation: (sessionId: string | null) => invoke<void>("set_focused_conversation", { sessionId }),
  links: (sessionId: string) => invoke<ConversationLinksView>("chat_links", { sessionId }),
  changes: (sessionId: string) => invoke<ConversationChangesView>("chat_changes", { sessionId }),
  /** « Agents et tâches » of a session. Reads files: every 3 s, while they are on screen. */
  tasks: (sessionId: string) => invoke<SessionTasksView>("chat_tasks", { sessionId }),
  /** One of them: an agent's last `limit` messages, or the end of a command's output. Reads files. */
  taskContent: (sessionId: string, taskId: string, limit: number) =>
    invoke<TaskContentView>("chat_task_content", { sessionId, taskId, limit }),
  /** What the live sessions have at work, by session; from memory. */
  tasksAtWork: () => invoke<Record<string, TasksAtWorkView>>("chat_tasks_at_work"),
  searchConversation: (sessionId: string, query: string) =>
    invoke<ConversationHit[]>("chat_search", { sessionId, query }),
  composerInfo: (target: ChatTarget) => invoke<ComposerInfoView>("chat_composer_info", { target }),
  chatFiles: (target: ChatTarget, query: string) => invoke<WorkspaceFileView[]>("chat_files", { target, query }),
  chatCommands: (target: ChatTarget, query: string) => invoke<SlashCommandView[]>("chat_commands", { target, query }),
  composeMessage: (target: ChatTarget, text: string, mentions: string[], attachments: string[]) =>
    invoke<string>("compose_chat_message", { target, text, mentions, attachments }),
  composerToken: (text: string, caret: number) => invoke<ComposerToken | null>("composer_token", { text, caret }),
  inspectAttachments: (paths: string[]) => invoke<AttachmentView[]>("inspect_attachments", { paths }),
  /** A pasted or picked file (the web view only gives its bytes): written in the temporary folder. */
  saveAttachment: async (file: File) =>
    invoke<AttachmentView>("save_attachment", new Uint8Array(await file.arrayBuffer()), {
      headers: { "x-file-name": encodeURIComponent(file.name) },
    }),
  /** An image's bytes (a chip's thumbnail, its preview); images only. */
  attachmentPreview: (path: string) => invoke<ArrayBuffer>("attachment_preview", { path }),
  /** A web page in the browser, or a file still there in its app. */
  openLink: (target: string) => invoke<void>("open_link", { target }),
  requestContext: (sessionId: string, receivedAt: number) =>
    invoke<string | null>("request_context", { sessionId, receivedAt }),
  pageSlice: (total: number, pageSize: number, page: number) =>
    invoke<PageSlice>("page_slice", { total, pageSize, page }),
  /**
   * « Workspaces » on « Vue d’ensemble »: what waits, then what runs, then what has an editor window
   * open, then the rest (core `present::overview_order`); the indexes, in that order.
   */
  overviewOrder: (items: Array<{ waits: boolean; runs: boolean; open: boolean }>) =>
    invoke<number[]>("overview_order", { items }),

  // Sessions sans éditeur (src-tauri/src/hosted.rs): each after a click or ↩, nothing on its own.
  /** « Lancer dans Mirador » : Claude Code in the project, the request as its first message; the session id. */
  launchHosted: (target: ChatTarget, text: string, suggestedId: number | null, choice: SessionChoice) =>
    invoke<string>("launch_hosted", { target, text, suggestedId, choice }),
  /** « API · DeepSeek » for a session of Mirador's paid with a key, of a previous run too. */
  sessionAccountLabel: (sessionId: string) => invoke<string | null>("session_account_label", { sessionId }),
  hostedSession: (sessionId: string) => invoke<HostedSessionView | null>("hosted_session", { sessionId }),
  /** `pasted`: the texts the user pasted in the message. */
  sendToHosted: (sessionId: string, text: string, pasted: string[]) =>
    invoke<void>("send_to_hosted", { sessionId, text, pasted }),
  interruptHosted: (sessionId: string) => invoke<void>("interrupt_hosted", { sessionId }),
  /** A button of a terminal's screen: its key, if the screen `dialogId` still waits, once. */
  answerHostedDialog: (sessionId: string, dialogId: number, action: number) =>
    invoke<void>("answer_hosted_dialog", { sessionId, dialogId, action }),
  stopHosted: (sessionId: string) => invoke<void>("stop_hosted", { sessionId }),
  resumeHostedInEditor: (sessionId: string) => invoke<void>("resume_hosted_in_editor", { sessionId }),
  /** « Continuer dans Mirador » : the editor's conversation goes on in a terminal Mirador owns. */
  continueInMirador: (sessionId: string) => invoke<void>("continue_in_mirador", { sessionId }),

  // Dictée (src-tauri/src/dictation.rs): the text goes into the field, never sent.
  dictationSetup: () => invoke<DictationSetupView>("dictation_setup"),
  dictationStart: () => invoke<void>("dictation_start"),
  dictationLevel: () => invoke<number>("dictation_level"),
  /** The microphone stops; the engine's text, or why there is none. Waits on the network. */
  dictationStop: (language: string) => invoke<TranscriptView>("dictation_stop", { language }),
  dictationCancel: () => invoke<void>("dictation_cancel"),
  dictationReview: (text: string) => invoke<DictationReviewView>("dictation_review", { text }),
  dictationInsert: (draft: string, start: number, end: number, text: string) =>
    invoke<SplicedView>("dictation_insert", { draft, start, end, text }),
  dictationAppend: (draft: string, text: string) => invoke<string>("dictation_append", { draft, text }),
  dictationReplace: (draft: string, start: number, end: number, expected: string, text: string) =>
    invoke<SplicedView | null>("dictation_replace", { draft, start, end, expected, text }),

  // Windows
  showMain: () => invoke<void>("show_main"),
  hideFloat: () => invoke<void>("hide_float"),
  fitFloat: (height: number) => invoke<void>("fit_float", { height }),
};

/** Sends what the user clicked on a request card. */
export function performRequest(request: RequestView, action: RequestAction): Promise<void> {
  switch (action.type) {
    case "allow":
      return api.allow(request.id);
    case "always":
      return api.allowAlways(request.id, action.rule);
    case "deny":
      return api.deny(request.id);
    case "answer":
      return api.answerQuestions(request.id, action.answers);
    case "open":
      return api.openInEditor(request.id);
    case "terminal":
      return request.terminal
        ? api.answerHostedDialog(request.sessionId, request.terminal.id, action.action)
        : Promise.resolve();
  }
}

/** A command's error as a sentence: the core's errors are already written for the user. */
export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
