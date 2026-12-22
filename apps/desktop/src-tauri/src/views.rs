//! The core's views as JSON for the web interface (camelCase, enums in lowercase). Nothing is
//! decided here: every word comes from `mirador-ffi`, only laid out for TypeScript
//! (`src/types.ts`). A few labels the Mac app asks the core for one by one (« il y a 5 min »,
//! « 3 en cours ») are asked here once per state, so the interface never computes words.

use mirador_ffi as ffi;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestKind {
    Permission,
    Question,
    Notice,
    /// A session Mirador runs waits on a screen of Claude Code in its terminal: `terminal` has
    /// its words and its buttons.
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Running,
    Waiting,
    Review,
    Idle,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceStatus {
    Suggested,
    Validated,
    Ignored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Auto,
    Light,
    Dark,
}

/// « Thème de la fenêtre flottante » (the Mac's « Thème de l'encoche »).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotchAppearance {
    Dark,
    Light,
    /// The app's own.
    App,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AllowButtonStyle {
    Color,
    Ink,
}

/// The kind of app a session runs in (`EditorView.family`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EditorFamily {
    /// VS Code and its forks: the Claude Code extension.
    VsCode,
    JetBrains,
    Terminal,
}

/// A model of OpenRouter kept in the settings (`ffi::OpenRouterModelView`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenRouterModel {
    /// `mistralai/mistral-large-4-0`.
    pub id: String,
    /// « Mistral Large 4 ».
    pub name: String,
    /// Its window, in tokens.
    pub context: u64,
}

impl From<ffi::OpenRouterModelView> for OpenRouterModel {
    fn from(model: ffi::OpenRouterModelView) -> Self {
        Self {
            id: model.id,
            name: model.name,
            context: model.context,
        }
    }
}

impl From<OpenRouterModel> for ffi::OpenRouterModelView {
    fn from(model: OpenRouterModel) -> Self {
        Self {
            id: model.id,
            name: model.name,
            context: model.context,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionView {
    pub question: String,
    pub header: Option<String>,
    pub options: Vec<String>,
    pub multi_select: bool,
    /// Each option with its explanation and preview, same order as `options`.
    pub details: Vec<QuestionOptionView>,
}

/// An option as Claude Code shows it: its label, the sentence that explains it, and an
/// optional preview (ASCII mockup, code) for a monospaced box.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOptionView {
    pub label: String,
    pub description: Option<String>,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestView {
    pub id: i64,
    pub kind: RequestKind,
    pub label: String,
    pub workspace_id: Option<i64>,
    pub project: String,
    pub session: Option<String>,
    pub sentence: String,
    pub detail: Option<String>,
    pub questions: Vec<QuestionView>,
    pub rules: Vec<String>,
    pub from_subagent: bool,
    pub received_at: i64,
    /// « il y a 4 min ».
    pub received_label: String,
    /// Where « Ouvrir » takes it: its session's app (« Cursor », « Kiro »).
    pub opens_in: String,
    /// Its session, to find the session's figures (`SessionView.tokens`).
    pub session_id: String,
    /// The tool Claude wants to use (« Bash », « Edit »), for a permission.
    pub tool: Option<String>,
    /// The workspace's callsign (« COO·TOURNÉES »), or the folder's for « Non classé ».
    pub callsign: String,
    /// Its session runs in Mirador now (Sessions sans éditeur): « Ouvrir » shows it in the chat.
    pub hosted: bool,
    /// A permission Claude Code shows in the editor, which Mirador cannot give: « Autorisation à
    /// donner dans Cursor. » The card offers « Ouvrir dans Cursor » only.
    pub editor_prompt: Option<String>,
    /// For `RequestKind::Terminal`: the screen, its words and its buttons (`sentence` is its
    /// title, `detail` the command a permission prompt shows). Its id is negative.
    pub terminal: Option<crate::hosted::TerminalDialogView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub session_id: String,
    pub workspace_id: Option<i64>,
    pub label: String,
    pub state: SessionState,
    pub state_label: String,
    pub summary: Option<String>,
    pub last_activity_at: i64,
    /// « il y a 5 min ».
    pub last_activity_label: String,
    pub in_editor: bool,
    /// Where it runs, `~/…` under the home folder.
    pub folder: String,
    /// The tokens it used; `None` before the first answer (or without a transcript).
    pub tokens: Option<SessionTokensView>,
    /// The app it runs in, when the hook told it: « Cursor », « Windsurf ».
    pub host_name: Option<String>,
    /// Where « Ouvrir » takes it: « Kiro » in « Ouvrir dans Kiro ».
    pub opens_in: String,
    /// Its workspace's callsign (« COO·TOURNÉES »), or its folder's for « Non classé ».
    pub callsign: String,
    /// No workspace covers it and the user set it apart from « Non classé » (« Ponctuelle »).
    pub one_off: bool,
    /// When it started, in milliseconds; 0 when unknown.
    pub started_at: i64,
    /// « 1 h 25 »: from its start to now while it works, to its last activity once it rests.
    pub duration_label: Option<String>,
    /// « 18:20 »: the local time of its last activity.
    pub last_activity_clock: String,
    /// Its own name, without its project: the one Claude Code shows, else its first prompt.
    /// What « Renommer… » starts from.
    pub title: String,
    /// Pinned in Mirador (« Épingler »).
    pub pinned: bool,
    /// Claude Code holds at least one bookmarked answer of it.
    pub bookmarked: bool,
    /// Mirador runs it: a message can be sent from here.
    pub hosted: bool,
    /// How freely it works; `None` while Claude Code has not said.
    pub mode: Option<ffi::PermissionModeKind>,
    /// « Accès complet »; empty while unknown.
    pub mode_label: String,
    /// « Codex », for a session that is not Claude Code's.
    pub agent_label: Option<String>,
    /// Mirador only reads it (Codex): nothing can be sent to it.
    pub read_only: bool,
    /// It works in an isolated copy of its project.
    pub in_copy: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTokensView {
    /// Every token of the conversation, subagents included.
    pub total: u64,
    /// « 1,2 M tokens ».
    pub total_label: String,
    pub context: Option<u64>,
    /// « contexte 84 k ».
    pub context_label: Option<String>,
    /// The breakdown, as a sentence.
    pub detail: String,
    /// « ≈ 412,30 $ au tarif de l'API ».
    pub cost_label: String,
    pub cost_lines: Vec<TokenCostLineView>,
    /// What the API-equivalent cost means, and the date of the prices.
    pub cost_note: String,
    /// « Équivalent API », or « Coût estimé » for a session paid with a key.
    pub cost_title: String,
    /// « 18,4 M », for a box of figures.
    pub total_short: String,
    /// « 142 k ».
    pub context_short: Option<String>,
    /// « ≈ 31,20 $ ».
    pub cost_short: String,
    /// The model that cost the most: « Opus 5.5 ».
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCostLineView {
    /// « Opus 5.5 · cache lu ».
    pub label: String,
    /// « 1,1 M ».
    pub amount: String,
    /// « 0,22 $ ».
    pub cost: String,
}

/// An editor Mirador knows (Réglages › Éditeurs, first setup).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorView {
    /// `cursor`, `vscode`, `windsurf`…: what `SettingsView.editor` and `editors` hold.
    pub id: String,
    /// « Cursor », « VS Code ».
    pub name: String,
    pub family: EditorFamily,
    /// Found on this machine.
    pub installed: bool,
    /// The Claude Code extension is installed in it.
    pub claude_extension: bool,
    /// New sessions can start there with a prompt filled in.
    pub can_launch: bool,
    /// macOS bundle identifier.
    pub bundle_identifier: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectStatusView {
    pub done: Vec<String>,
    pub to_validate: Vec<String>,
    pub next: Vec<String>,
    pub blockers: Vec<String>,
    pub updated_at: Option<i64>,
    /// « il y a 2 h ».
    pub updated_label: Option<String>,
    /// Each « En cours : <tâche> » section, in the file's order, with the session that writes
    /// it (task_progress.rs).
    pub tasks: Vec<crate::task_progress::TaskProgressView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceView {
    pub id: i64,
    pub name: String,
    pub client: Option<String>,
    /// « COO·TOURNÉES » : the client's first letters and the name, in capitals.
    pub callsign: String,
    pub repos_label: String,
    /// Its folders' names alone: « portail · studio · vitrine ».
    pub folders_label: String,
    /// Place in the sidebar (0 first): by activity, then by name (the core's order).
    pub sidebar_rank: u32,
    pub folders: Vec<String>,
    /// The user's tags (« Freelance », « Perso »), as given.
    pub tags: Vec<String>,
    pub status: WorkspaceStatus,
    pub status_label: String,
    pub state: SessionState,
    pub state_label: String,
    pub waiting_count: u32,
    pub running_count: u32,
    /// The card's badge: « 2 demandes », « 2 en cours », or the state's word.
    pub badge_label: String,
    pub last_line: String,
    pub last_opened_at: Option<i64>,
    /// « 18:20 »: the local time of `last_opened_at`.
    pub last_opened_clock: Option<String>,
    /// When something last happened in it: « 15:07 » today, « hier », « il y a 3 jours »; « — ».
    pub activity_label: String,
    pub pinned: bool,
    /// The editor it opens in: its latest session's, else the default one (« Cursor »).
    pub editor_name: String,
    /// `cursor`, `windsurf`…
    pub editor_id: String,
    /// macOS bundle identifier of that editor.
    pub editor_bundle_identifier: Option<String>,
    /// Where a new session starts: its editor when the extension can take a prompt there,
    /// else the default editor.
    pub launch_editor_name: String,
    pub project_status: Option<ProjectStatusView>,
    /// The `STATUS.md` of each folder that has one, the most recently written first.
    pub folder_statuses: Vec<crate::task_progress::FolderStatusView>,
    /// The task under way most recently written to, every folder counted.
    pub task_progress: Option<crate::task_progress::TaskProgressView>,
    /// « + 1 autre tâche en cours ».
    pub other_tasks_label: Option<String>,
    /// How many tasks under way besides `task_progress` (« +2 »).
    pub other_task_count: u32,
    /// Every task under way, `task_progress` first: the bubble of the overview's gauge.
    pub tasks_in_progress: Vec<crate::task_progress::TaskProgressView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreSnapshot {
    pub pending: Vec<RequestView>,
    pub sessions: Vec<SessionView>,
    pub pending_label: String,
    pub running_count: u32,
    /// « 3 en cours », when some run.
    pub running_label: Option<String>,
    pub review_count: u32,
    /// « 1 à relire », when some wait for a review.
    pub review_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    /// « Langue » : `fr`, `en`; `None` follows the system.
    #[serde(default)]
    pub language: Option<String>,
    /// « Monnaie » : `EUR`…; `None` follows the system's country.
    #[serde(default)]
    pub currency: Option<String>,
    pub appearance: Appearance,
    pub notch_appearance: NotchAppearance,
    pub signal_color: Option<String>,
    /// « Couleur d'accent du système » : « Couleur » follows the system's accent (read by
    /// `system_accent`); `signal_color` waits aside.
    #[serde(default)]
    pub follow_system_accent: bool,
    pub allow_button_style: AllowButtonStyle,
    /// « Verre » : the glass also on the content's panels (« Aussi le contenu »).
    pub glass_content: bool,
    pub notch_open_on_hover: bool,
    pub notch_hover_delay_ms: u32,
    pub notch_sound: bool,
    pub notch_cards: u32,
    /// « Ramener l'éditeur quand une autorisation l'attend » (the core decides, the shell shows
    /// the window).
    #[serde(default)]
    pub raise_editor_for_prompts: bool,
    pub global_shortcut: String,
    /// The editor new sessions open in (`EditorView.id`).
    pub editor: String,
    /// The editors chosen at setup; empty: every one found with the Claude Code extension.
    pub editors: Vec<String>,
    /// The first setup was gone through (or skipped).
    pub setup_done: bool,
    pub history_days: u32,
    pub launch_at_login: bool,
    pub show_in_dock: bool,
    pub show_in_menu_bar: bool,
    /// « Choix du projet » : the cascade's switches (the keywords are always on, Apple's model
    /// runs on the Mac only).
    pub picker_jev: bool,
    pub picker_haiku: bool,
    pub picker_ollama: bool,
    /// « Quotas demandés à Claude Code ».
    pub usage_from_claude_code: bool,
    /// « Afficher les sessions Codex ».
    pub show_codex_sessions: bool,
    /// The AI tools Mirador keeps up to date by itself (`AiToolView.id`).
    pub auto_updated_tools: Vec<String>,
    /// « Compte par défaut » : `ApiKeyView.account`; `None` for the Claude subscription.
    #[serde(default)]
    pub session_account: Option<String>,
    /// « Modèles d'OpenRouter », offered with its key.
    pub openrouter_models: Vec<OpenRouterModel>,
    /// « Réponse proposée » : at the end of Claude's turn, a reply to send, from Jev and Claude
    /// Haiku (off by default).
    pub suggest_replies: bool,
    /// « Masquer les workspaces au repos » : the sidebar keeps those with something waiting, at
    /// work or to review; the pinned ones and the one open stay.
    pub sidebar_hide_idle: bool,
    /// « Dictée » : who turns the chat's dictation into text (`apple`, `elevenlabs`,
    /// `wispr_flow`). Apple's is the stored default and does not run here: no engine until a
    /// cloud one is chosen (`dictation_setting`'s `chosen`).
    pub dictation_engine: mirador_core::dictation::Engine,
    /// « Relecture par Haiku » : Claude Haiku corrects the dictated text, with an Anthropic key.
    pub dictation_review: bool,
    /// « Mises à jour automatiques » : at launch then once a day, the app looks for a new
    /// version on GitHub and downloads it; it installs on a click (`updates`).
    pub check_for_updates: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalPalette {
    pub signal: String,
    pub on_signal: String,
    pub signal_soft: String,
    pub signal_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Palettes {
    pub light: SignalPalette,
    pub dark: SignalPalette,
    /// The accent from the same « Couleur » as the signal (`signal`: the fill, `signal_soft`,
    /// `on_signal`), light then dark; `None` keeps the charter's `run`.
    pub accent: Option<(SignalPalette, SignalPalette)>,
}

/// A language of « Langue » : `fr`, and its name in itself (« Français »).
#[derive(Debug, Clone, Serialize)]
pub struct LanguageOption {
    pub code: String,
    pub name: String,
}

/// « Monnaie » : its menu, and the rate in use or why amounts are still in dollars.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrencyMenu {
    /// « Système (EUR) ».
    pub system_label: String,
    pub options: Vec<CurrencyOption>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CurrencyOption {
    pub code: String,
    /// « Euro (EUR) ».
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Swatch {
    pub name: String,
    pub hex: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceChoice {
    pub id: i64,
    pub name: String,
    pub client: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSuggestion {
    pub chosen: Option<i64>,
    pub choices: Vec<WorkspaceChoice>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrationStatus {
    pub settings_path: String,
    pub readable: bool,
    pub installed: bool,
    pub up_to_date: bool,
    pub other_apps: Vec<String>,
    pub foreign_notifications: Vec<String>,
    pub label: String,
    /// The `mirador-hook` « Connecter Claude Code » would install; `None` when it is missing.
    pub hook_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllowRuleView {
    pub rule: String,
    pub scope_label: String,
    pub project: Option<String>,
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTargetView {
    pub title: String,
    pub file: String,
    pub file_label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleDraftLine {
    pub rule: String,
    pub state: &'static str,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleDraftView {
    pub rules: Vec<RuleDraftLine>,
    pub shown: u32,
    pub new_count: u32,
    pub add_label: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddedRulesView {
    pub message: Option<String>,
    pub left: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Windows,
    Linux,
    Macos,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Linux
        }
    }
}

/// Everything the two windows draw, pushed on every change of the core.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    /// The interface's language (`fr`, `en`): the setting's, or the system's. The windows
    /// translate their texts with its catalog (`src/i18n.ts`).
    pub language: String,
    /// Why the core could not start; the rest is empty then.
    pub start_error: Option<String>,
    pub snapshot: CoreSnapshot,
    /// The session whose conversation the chat shows, in the focused main window: its requests
    /// are answered there, the floating window leaves them out and makes no sound for them.
    pub focused_conversation: Option<String>,
    /// The floating window's count without them: « Aucune demande », « 2 demandes ».
    pub notch_pending_label: String,
    pub workspaces: Vec<WorkspaceView>,
    pub settings: Option<SettingsView>,
    pub palettes: Palettes,
    /// The default editor's name (« Cursor »), for what belongs to no workspace.
    pub editor_label: String,
    /// « Ctrl + Alt + Espace ».
    pub shortcut_label: String,
    pub shortcut_error: Option<String>,
    pub platform: Platform,
    /// « lundi 7 décembre », the toolbar's line under « Vue d’ensemble ».
    pub day_label: String,
    /// The plan's usage (« Forfait Claude »); `None` when the core has no reading.
    pub usage: Option<UsageView>,
}

/// One usage window of the plan: « 5 heures », « Semaine ».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindowView {
    pub name: String,
    /// 0 to 100.
    pub used_percent: Option<f64>,
    /// « 42 % ».
    pub percent_label: Option<String>,
    /// « Reprise à 16:00 ».
    pub reset_label: Option<String>,
    /// « 42 % · reprise à 16:00 », the whole line (the chat's tooltip).
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageView {
    pub windows: Vec<UsageWindowView>,
    /// The plan's usage page on claude.ai, opened by a click on the usage.
    pub page_url: String,
}

// MARK: - From the core

pub fn request_kind(kind: ffi::RequestKind) -> RequestKind {
    match kind {
        ffi::RequestKind::Permission => RequestKind::Permission,
        ffi::RequestKind::Question => RequestKind::Question,
        ffi::RequestKind::Notice => RequestKind::Notice,
        ffi::RequestKind::Terminal => RequestKind::Terminal,
    }
}

pub fn session_state(state: ffi::SessionState) -> SessionState {
    match state {
        ffi::SessionState::Running => SessionState::Running,
        ffi::SessionState::Waiting => SessionState::Waiting,
        ffi::SessionState::Review => SessionState::Review,
        ffi::SessionState::Idle => SessionState::Idle,
        ffi::SessionState::Error => SessionState::Error,
    }
}

fn workspace_status(status: ffi::WorkspaceStatus) -> WorkspaceStatus {
    match status {
        ffi::WorkspaceStatus::Suggested => WorkspaceStatus::Suggested,
        ffi::WorkspaceStatus::Validated => WorkspaceStatus::Validated,
        ffi::WorkspaceStatus::Ignored => WorkspaceStatus::Ignored,
    }
}

pub fn request(view: ffi::RequestView, now: i64) -> RequestView {
    RequestView {
        received_label: ffi::time_ago(now, view.received_at),
        id: view.id,
        kind: request_kind(view.kind),
        label: view.label,
        workspace_id: view.workspace_id,
        project: view.project,
        session: view.session,
        sentence: view.sentence,
        detail: view.detail,
        questions: view
            .questions
            .into_iter()
            .map(|q| QuestionView {
                question: q.question,
                header: q.header,
                options: q.options,
                multi_select: q.multi_select,
                details: q
                    .details
                    .into_iter()
                    .map(|o| QuestionOptionView {
                        label: o.label,
                        description: o.description,
                        preview: o.preview,
                    })
                    .collect(),
            })
            .collect(),
        rules: view.rules,
        from_subagent: view.from_subagent,
        received_at: view.received_at,
        opens_in: view.opens_in,
        session_id: view.session_id,
        tool: view.tool,
        callsign: view.callsign,
        hosted: view.hosted,
        editor_prompt: view.editor_prompt,
        terminal: view.terminal.map(crate::hosted::dialog_view),
    }
}

pub fn session(view: ffi::SessionView, now: i64) -> SessionView {
    let state = session_state(view.state);
    SessionView {
        last_activity_label: ffi::time_ago(now, view.last_activity_at),
        last_activity_clock: ffi::clock_label(view.last_activity_at),
        duration_label: session_duration(state, view.started_at, view.last_activity_at, now)
            .map(ffi::duration_label),
        session_id: view.session_id,
        workspace_id: view.workspace_id,
        label: view.label,
        state,
        state_label: view.state_label,
        summary: view.summary,
        last_activity_at: view.last_activity_at,
        in_editor: view.in_editor,
        folder: view.folder,
        tokens: view.tokens.map(|t| SessionTokensView {
            total: t.total,
            total_label: t.total_label,
            context: t.context,
            context_label: t.context_label,
            detail: t.detail,
            cost_label: t.cost_label,
            cost_lines: t
                .cost_lines
                .into_iter()
                .map(|line| TokenCostLineView {
                    label: line.label,
                    amount: line.amount,
                    cost: line.cost,
                })
                .collect(),
            cost_note: t.cost_note,
            cost_title: t.cost_title,
            total_short: t.total_short,
            context_short: t.context_short,
            cost_short: t.cost_short,
            model: t.model,
        }),
        host_name: view.host_name,
        opens_in: view.opens_in,
        callsign: view.callsign,
        one_off: view.one_off,
        started_at: view.started_at,
        title: view.title,
        pinned: view.pinned,
        bookmarked: view.bookmarked,
        hosted: view.hosted,
        mode: view.mode,
        mode_label: view.mode_label,
        agent_label: view.agent_label,
        read_only: view.read_only,
        in_copy: view.in_copy,
    }
}

/// A folder of « Dossiers ponctuels ».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OneOffFolderView {
    /// The full path, to hand back to `remove_one_off_folder`.
    pub path: String,
    /// `~/…` under the home folder.
    pub label: String,
}

/// Réglages › Workspaces › « Dossiers ponctuels », and the folder of « Sans workspace ».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OneOffSettingsView {
    pub folders: Vec<OneOffFolderView>,
    /// Where « Sans workspace » starts a conversation, `~/…`.
    pub scratch_folder: String,
    pub scratch_is_default: bool,
    /// What « Par défaut » goes back to (`~/Mirador`).
    pub default_scratch_folder: String,
    /// The editor « Sans workspace » opens.
    pub editor_name: String,
}

/// How long a session has run, in milliseconds: from its start to now while it works or waits,
/// to its last activity once it rests. `None` when its start is unknown.
pub fn session_duration(
    state: SessionState,
    started_at: i64,
    last_activity_at: i64,
    now: i64,
) -> Option<i64> {
    if started_at <= 0 {
        return None;
    }
    let live = matches!(state, SessionState::Running | SessionState::Waiting);
    let end = if live {
        now.max(last_activity_at)
    } else {
        last_activity_at
    };
    Some((end - started_at).max(0))
}

pub fn editor(view: ffi::EditorView) -> EditorView {
    EditorView {
        id: view.id,
        name: view.name,
        family: match view.family {
            ffi::EditorFamily::VsCode => EditorFamily::VsCode,
            ffi::EditorFamily::JetBrains => EditorFamily::JetBrains,
            ffi::EditorFamily::Terminal => EditorFamily::Terminal,
        },
        installed: view.installed,
        claude_extension: view.claude_extension,
        can_launch: view.can_launch,
        bundle_identifier: view.bundle_identifier,
    }
}

pub fn workspace(view: ffi::WorkspaceView, now: i64) -> WorkspaceView {
    let badge_label = match view.state {
        ffi::SessionState::Waiting if view.waiting_count > 0 => {
            ffi::state_count_label(ffi::SessionState::Waiting, view.waiting_count)
        }
        ffi::SessionState::Running if view.running_count > 0 => {
            ffi::state_count_label(ffi::SessionState::Running, view.running_count)
        }
        _ => view.state_label.clone(),
    };
    WorkspaceView {
        id: view.id,
        name: view.name,
        client: view.client,
        callsign: view.callsign,
        repos_label: view.repos_label,
        folders_label: view.folders_label,
        sidebar_rank: view.sidebar_rank,
        folders: view.folders,
        tags: view.tags,
        status: workspace_status(view.status),
        status_label: view.status_label,
        state: session_state(view.state),
        state_label: view.state_label,
        waiting_count: view.waiting_count,
        running_count: view.running_count,
        badge_label,
        last_line: view.last_line,
        last_opened_clock: view.last_opened_at.map(ffi::clock_label),
        activity_label: view.activity_label.clone(),
        last_opened_at: view.last_opened_at,
        pinned: view.pinned,
        editor_name: view.editor_name,
        editor_id: view.editor_id,
        editor_bundle_identifier: view.editor_bundle_identifier,
        launch_editor_name: view.launch_editor_name,
        project_status: view
            .project_status
            .map(|status| crate::task_progress::project_status(status, now)),
        folder_statuses: view
            .folder_statuses
            .into_iter()
            .map(|folder| crate::task_progress::folder_status(folder, now))
            .collect(),
        task_progress: view.task_progress.map(crate::task_progress::task),
        other_tasks_label: view.other_tasks_label,
        other_task_count: view.other_task_count,
        tasks_in_progress: view
            .tasks_in_progress
            .into_iter()
            .map(crate::task_progress::task)
            .collect(),
    }
}

pub fn snapshot(view: ffi::CoreSnapshot, now: i64) -> CoreSnapshot {
    let review_count = view
        .sessions
        .iter()
        .filter(|s| s.state == ffi::SessionState::Review)
        .count() as u32;
    CoreSnapshot {
        running_label: (view.running_count > 0)
            .then(|| ffi::state_count_label(ffi::SessionState::Running, view.running_count)),
        review_label: (review_count > 0)
            .then(|| ffi::state_count_label(ffi::SessionState::Review, review_count)),
        review_count,
        pending: view.pending.into_iter().map(|r| request(r, now)).collect(),
        sessions: view.sessions.into_iter().map(|s| session(s, now)).collect(),
        pending_label: view.pending_label,
        running_count: view.running_count,
    }
}

/// The empty state, before the core starts or when it cannot.
pub fn empty_snapshot() -> CoreSnapshot {
    CoreSnapshot {
        pending: Vec::new(),
        sessions: Vec::new(),
        // « Aucune demande », as the core says it.
        pending_label: mirador_core::present::pending_count(0),
        running_count: 0,
        running_label: None,
        review_count: 0,
        review_label: None,
    }
}

pub fn settings(view: ffi::SettingsView) -> SettingsView {
    SettingsView {
        language: view.language,
        currency: view.currency,
        appearance: match view.appearance {
            ffi::Appearance::Auto => Appearance::Auto,
            ffi::Appearance::Light => Appearance::Light,
            ffi::Appearance::Dark => Appearance::Dark,
        },
        notch_appearance: match view.notch_appearance {
            ffi::NotchAppearance::Dark => NotchAppearance::Dark,
            ffi::NotchAppearance::Light => NotchAppearance::Light,
            ffi::NotchAppearance::App => NotchAppearance::App,
        },
        signal_color: view.signal_color,
        follow_system_accent: view.follow_system_accent,
        allow_button_style: match view.allow_button_style {
            ffi::AllowButtonStyle::Color => AllowButtonStyle::Color,
            ffi::AllowButtonStyle::Ink => AllowButtonStyle::Ink,
        },
        glass_content: view.glass_content,
        notch_open_on_hover: view.notch_open_on_hover,
        notch_hover_delay_ms: view.notch_hover_delay_ms,
        notch_sound: view.notch_sound,
        notch_cards: view.notch_cards,
        raise_editor_for_prompts: view.raise_editor_for_prompts,
        global_shortcut: view.global_shortcut,
        editor: view.editor,
        editors: view.editors,
        setup_done: view.setup_done,
        history_days: view.history_days,
        launch_at_login: view.launch_at_login,
        show_in_dock: view.show_in_dock,
        show_in_menu_bar: view.show_in_menu_bar,
        picker_jev: view.picker_jev,
        picker_haiku: view.picker_haiku,
        picker_ollama: view.picker_ollama,
        usage_from_claude_code: view.usage_from_claude_code,
        show_codex_sessions: view.show_codex_sessions,
        auto_updated_tools: view.auto_updated_tools,
        session_account: view.session_account,
        openrouter_models: view
            .openrouter_models
            .into_iter()
            .map(OpenRouterModel::from)
            .collect(),
        suggest_replies: view.suggest_replies,
        sidebar_hide_idle: view.sidebar_hide_idle,
        dictation_engine: crate::dictation_settings::engine(view.dictation_engine),
        dictation_review: view.dictation_review,
        check_for_updates: view.check_for_updates,
    }
}

/// Writes the interface's settings over the core's current ones: the fields the core may have
/// added since (and this interface does not know) keep their value.
pub fn apply_settings(target: &mut ffi::SettingsView, from: SettingsView) {
    target.language = from.language;
    target.currency = from.currency;
    target.appearance = match from.appearance {
        Appearance::Auto => ffi::Appearance::Auto,
        Appearance::Light => ffi::Appearance::Light,
        Appearance::Dark => ffi::Appearance::Dark,
    };
    target.notch_appearance = match from.notch_appearance {
        NotchAppearance::Dark => ffi::NotchAppearance::Dark,
        NotchAppearance::Light => ffi::NotchAppearance::Light,
        NotchAppearance::App => ffi::NotchAppearance::App,
    };
    target.signal_color = from.signal_color;
    target.follow_system_accent = from.follow_system_accent;
    target.allow_button_style = match from.allow_button_style {
        AllowButtonStyle::Color => ffi::AllowButtonStyle::Color,
        AllowButtonStyle::Ink => ffi::AllowButtonStyle::Ink,
    };
    target.glass_content = from.glass_content;
    target.notch_open_on_hover = from.notch_open_on_hover;
    target.notch_hover_delay_ms = from.notch_hover_delay_ms;
    target.notch_sound = from.notch_sound;
    target.notch_cards = from.notch_cards;
    target.raise_editor_for_prompts = from.raise_editor_for_prompts;
    target.global_shortcut = from.global_shortcut;
    target.editor = from.editor;
    target.editors = from.editors;
    target.setup_done = from.setup_done;
    target.history_days = from.history_days;
    target.launch_at_login = from.launch_at_login;
    target.show_in_dock = from.show_in_dock;
    target.show_in_menu_bar = from.show_in_menu_bar;
    target.picker_jev = from.picker_jev;
    target.picker_haiku = from.picker_haiku;
    target.picker_ollama = from.picker_ollama;
    target.usage_from_claude_code = from.usage_from_claude_code;
    target.show_codex_sessions = from.show_codex_sessions;
    target.auto_updated_tools = from.auto_updated_tools;
    target.session_account = from.session_account;
    target.openrouter_models = from
        .openrouter_models
        .into_iter()
        .map(ffi::OpenRouterModelView::from)
        .collect();
    target.suggest_replies = from.suggest_replies;
    target.sidebar_hide_idle = from.sidebar_hide_idle;
    target.dictation_engine = crate::dictation_settings::ffi_engine(from.dictation_engine);
    target.dictation_review = from.dictation_review;
    target.check_for_updates = from.check_for_updates;
}

pub fn palette(p: ffi::SignalPalette) -> SignalPalette {
    SignalPalette {
        signal: p.signal,
        on_signal: p.on_signal,
        signal_soft: p.signal_soft,
        signal_text: p.signal_text,
    }
}

/// The plan's usage, in the core's words; `None` without a window to show. (`mirador-ffi` does
/// not export its `UsageView` by name: `desktop.rs` reads its fields into `UsageWindowView`.)
pub fn usage(windows: Vec<UsageWindowView>, page_url: String) -> Option<UsageView> {
    (!windows.is_empty()).then_some(UsageView { windows, page_url })
}

/// The charter's own palettes, from the core (before it starts, or when it cannot).
pub fn default_palettes() -> Palettes {
    let charter = |dark| {
        let p = mirador_core::palette::charter_palette(dark);
        SignalPalette {
            signal: p.signal,
            on_signal: p.on_signal,
            signal_soft: p.signal_soft,
            signal_text: p.signal_text,
        }
    };
    Palettes {
        light: charter(false),
        dark: charter(true),
        accent: None,
    }
}

/// The core's name for an editor id: « Cursor », « VS Code ». The built-in table first (no
/// scan); a fork found at runtime is looked up among the installed apps; an unknown id is the
/// default editor, as the core treats it.
pub fn editor_label(id: &str) -> String {
    use mirador_core::editors;
    editors::known(id)
        .or_else(|| editors::by_id(&mirador_core::paths::home(), id))
        .or_else(|| editors::known(editors::DEFAULT_EDITOR))
        .map(|e| e.name)
        .unwrap_or_default()
}

pub fn swatch(s: ffi::Swatch) -> Swatch {
    Swatch {
        name: s.name,
        hex: s.hex,
    }
}

pub fn suggestion(s: ffi::ProjectSuggestion) -> ProjectSuggestion {
    ProjectSuggestion {
        chosen: s.chosen,
        choices: s
            .choices
            .into_iter()
            .map(|c| WorkspaceChoice {
                id: c.id,
                name: c.name,
                client: c.client,
            })
            .collect(),
    }
}

pub fn integration(s: ffi::IntegrationStatus, hook_path: Option<String>) -> IntegrationStatus {
    IntegrationStatus {
        settings_path: s.settings_path,
        readable: s.readable,
        installed: s.installed,
        up_to_date: s.up_to_date,
        other_apps: s.other_apps,
        foreign_notifications: s.foreign_notifications,
        label: s.label,
        hook_path,
    }
}

pub fn allow_rule(r: ffi::AllowRuleView) -> AllowRuleView {
    AllowRuleView {
        rule: r.rule,
        scope_label: r.scope_label,
        project: r.project,
        file: r.file,
    }
}

pub fn rule_target(t: ffi::RuleTargetView) -> RuleTargetView {
    RuleTargetView {
        title: t.title,
        file: t.file,
        file_label: t.file_label,
    }
}

pub fn rule_draft(d: ffi::RuleDraftView) -> RuleDraftView {
    RuleDraftView {
        rules: d
            .rules
            .into_iter()
            .map(|line| RuleDraftLine {
                rule: line.rule,
                state: match line.state {
                    ffi::RuleDraftState::New => "new",
                    ffi::RuleDraftState::Present => "present",
                    ffi::RuleDraftState::Invalid => "invalid",
                },
                note: line.note,
            })
            .collect(),
        shown: d.shown,
        new_count: d.new_count,
        add_label: d.add_label,
        note: d.note,
    }
}

/// Question text → chosen label, as the core takes it.
pub type Answers = HashMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60_000;

    #[test]
    fn a_working_session_runs_until_now() {
        let duration =
            session_duration(SessionState::Running, 10 * MINUTE, 40 * MINUTE, 95 * MINUTE);
        assert_eq!(duration, Some(85 * MINUTE));
        let waiting =
            session_duration(SessionState::Waiting, 10 * MINUTE, 40 * MINUTE, 95 * MINUTE);
        assert_eq!(waiting, Some(85 * MINUTE));
    }

    #[test]
    fn a_resting_session_stops_at_its_last_activity() {
        let duration = session_duration(SessionState::Idle, 10 * MINUTE, 40 * MINUTE, 95 * MINUTE);
        assert_eq!(duration, Some(30 * MINUTE));
        let review = session_duration(SessionState::Review, 10 * MINUTE, 40 * MINUTE, 95 * MINUTE);
        assert_eq!(review, Some(30 * MINUTE));
    }

    #[test]
    fn an_unknown_start_has_no_duration() {
        assert_eq!(
            session_duration(SessionState::Running, 0, 40 * MINUTE, 95 * MINUTE),
            None
        );
    }

    #[test]
    fn a_clock_behind_the_start_is_no_negative_duration() {
        assert_eq!(
            session_duration(SessionState::Idle, 50 * MINUTE, 40 * MINUTE, 95 * MINUTE),
            Some(0)
        );
    }
}
