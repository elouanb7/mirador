//! The Mirador core as Swift sees it (UniFFI).
//!
//! The app starts the core once, listens for changes, and reads ready-to-draw views: every
//! word comes from the core, so the Windows and Linux interface will show the same ones.

uniffi::setup_scaffolding!();

mod ai_tools;
mod alerts;
mod app_links;
mod chat_tools;
mod conversation;
mod currency;
mod dictation;
mod editor_windows;
mod hosted;
mod i18n;
mod isolation;
mod keys;
mod linear;
mod linear_edit;
mod one_off;
mod overview;
mod paging;
mod publish;
mod recap;
mod reply_suggestion;
mod request_context;
mod review;
mod review_sheet;
mod session_names;
mod session_tasks;
mod status_rule;
mod storage;
mod system_accent;
mod tags;
mod task_progress;
mod task_queue;
mod terminals;
mod timeline;
mod uninstall;
mod wrap_up;

// The Tauri shell (apps/desktop) takes this crate as a Rust library: what it builds or matches.
pub use chat_tools::{
    ChatLinkFilter, ChatLinkKind, ChatLinkSender, ChatModelOption, ChatSessionChoice, ChatTarget,
    PermissionModeKind, SlashCommandSource,
};
pub use conversation::{ChatMessageView, ChatRole, DiffKind};
pub use dictation::{
    DictationEngine, DictationEngineView, DictationReviewView, DictationSettingView,
};
// « Langue » : the Tauri shell hands the language to its windows, which carry the catalogs.
pub use currency::{
    CurrencyMenu, CurrencyOption, currency_menu, set_system_currency, shown_currency,
};
pub use i18n::{
    LanguageOption, interface_catalog, interface_language, interface_languages,
    set_system_languages,
};
// Réglages › Outils d'IA: the Tauri shell hands these views over as they are.
pub use ai_tools::{AiToolView, ToolUpdateState, ToolVersionView};
pub use keys::{
    ApiKeyKind, ApiKeyView, OpenRouterChoice, OpenRouterModelView, PickerStepKind, PickerStepView,
};
// The Linear page: the Tauri shell's commands hand these views over as they are.
pub use linear::{
    LinearAttachment, LinearBoardView, LinearColumnOption, LinearColumnView, LinearComment,
    LinearConnectionView, LinearFacet, LinearFacetKind, LinearFacetOption, LinearIssueDetail,
    LinearIssueView, LinearKeyState, LinearKeyStatus, LinearLabel, LinearLinkOption, LinearPerson,
    LinearPriority, LinearProjectOption, LinearRelatedIssue, LinearShown, LinearSort,
    LinearSortOption, LinearStateKind, LinearWorkspaceSettings,
};
pub use linear_edit::{LinearIssueChoices, LinearIssueTask, LinearNewIssue, LinearNewIssueChoices};
// « Activité » : the Tauri shell lays the recap out as JSON.
pub use recap::{
    RecapComparisonView, RecapDayView, RecapFigureView, RecapHourView, RecapKind, RecapQuotaView,
    RecapQuotaWindowView, RecapSegmentView, RecapTimelineRowView, RecapView, RecapWorkspaceView,
};
pub use reply_suggestion::ReplySuggestionSettingView;
// « Sessions sans éditeur » : the Tauri shell answers a dialog by its kind.
pub use hosted::{HostedSessionView, TerminalDialogKind, TerminalDialogView};
// A new task: where it starts, in a copy or not (`src-tauri/src/launching.rs`).
pub use chat_tools::{PermissionModeOption, full_access_notice, permission_mode_options};
pub use isolation::{
    CopyChoice, CopyCommandsView, CopyForTask, CopyLaunch, CopyLossView, CopyPlace,
    CopyPreparationState, CopyPreparationView, CopySessionView, CopySettingsView, CopySourceView,
    CopyTask, CopyView,
};
pub use linear_edit::{LinearAgentTools, linear_agent_tools};
// « En cours » of a STATUS.md: the Tauri shell words its own view from it.
pub use status_rule::{
    ClaudeRule, ClaudeRuleView, StatusRuleState, StatusRuleView, status_rule_at,
};
// « À relire » and « Publier »: the Tauri shell hands their views to the interface as they are.
pub use conversation::DiffLineView;
pub use linear_edit::{LinearIssueDraft, linear_draft_from_review};
pub use publish::{
    CopyPublicationView, CopyPullRequestView, MergeMethodKind, MergeView, PublishChoiceView,
    PublishOrder, PublishProgressView, PublishStepState, PublishStepView, PublishTextView,
    PullRequestStage, publish_choices, publish_text_request,
};
pub use review_sheet::{
    CheckResult, ReviewCheckView, ReviewCommentView, ReviewFileView, ReviewScope, ReviewSheetView,
    ReviewSummaryView, review_comments_message,
};
// Tags: the Tauri shell lays the tag views out as JSON.
pub use tags::{TagChoiceView, TagQueryView, TagView, TagWorkspaceView, tag_query};
// « Désinstaller Mirador ».
pub use task_progress::{FolderStatusView, TaskProgressView, TaskStepView, tasks_for_session};
pub use uninstall::UninstallView;
// « Suivi », the queue of tasks and the alerts: the Tauri shell hands these views on as they are.
pub use alerts::AlertView;
pub use linear_edit::{linear_draft_from_alert, linear_draft_from_validation};
pub use task_queue::{QueuedTaskView, TaskProposalView};
// The agents and the background tasks of a session: the Tauri shell hands these views on as they
// are, but a task's content (its messages are `ChatMessageView`s, which it words its own way).
pub use session_tasks::{
    SessionTaskContentView, SessionTaskKind, SessionTaskState, SessionTaskView, SessionTasksView,
    TasksAtWorkView,
};
pub use wrap_up::{
    PullRequestView, PullRequestsView, ValidationGroupView, ValidationItemView, WorkLeftView,
    WorkLineView, validation_reply_draft,
};

use mirador_core::answer::{self, Answer};
use mirador_core::model::{self, AgentKind, Channel, Request, Session, Snapshot, Workspace};
use mirador_core::present;
use mirador_core::project_status::ProjectStatus;
use mirador_core::server::{ChangeListener, Server, ServerConfig, ServerError, ServerHandle};
use mirador_core::settings::{self, AppSettings};
use mirador_core::transport::ListenError;
use mirador_core::{allow_rules, claude_settings, integration, palette, paths, picker};
use mirador_core::{editors, launcher, tr, trn};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum CoreError {
    #[error("{message}")]
    Failed { message: String },
}

fn failed(message: impl Into<String>) -> CoreError {
    CoreError::Failed {
        message: message.into(),
    }
}

/// Implemented by the app: told that the state changed (from any thread).
#[uniffi::export(with_foreign)]
pub trait CoreListener: Send + Sync {
    fn state_changed(&self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RequestKind {
    Permission,
    Question,
    Notice,
    /// A session Mirador runs waits on a screen of Claude Code in its terminal (folder trust,
    /// a permission asked there…): `RequestView.terminal` has its words and its buttons.
    Terminal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SessionState {
    Running,
    Waiting,
    Review,
    Idle,
    Error,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct QuestionView {
    pub question: String,
    pub header: Option<String>,
    /// The labels, in order: what an answer sends back.
    pub options: Vec<String>,
    pub multi_select: bool,
    /// Each option with its explanation and preview, same order as `options`.
    #[uniffi(default = [])]
    pub details: Vec<QuestionOptionView>,
}

/// An option of a question as Claude Code shows it: the label, the sentence that explains it,
/// and an optional preview (ASCII mockup, code) to show in a monospaced box.
#[derive(Debug, Clone, uniffi::Record)]
pub struct QuestionOptionView {
    pub label: String,
    pub description: Option<String>,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RequestView {
    /// The request's number; negative for a terminal's screen (`terminal`), which no answer of
    /// a request settles: its buttons go through `answer_hosted_dialog`.
    pub id: i64,
    pub kind: RequestKind,
    /// « Projet · session ».
    pub label: String,
    /// The workspace of the request's session; `None` when no workspace shown covers it.
    pub workspace_id: Option<i64>,
    /// The workspace's name, « Ponctuelle » or « Non classé ».
    pub project: String,
    /// The session's title, when it has one.
    pub session: Option<String>,
    /// What Claude waits for: « Claude veut lancer une commande. »
    pub sentence: String,
    /// Shown as code: the command, the file, the URL.
    pub detail: Option<String>,
    pub questions: Vec<QuestionView>,
    /// Rules « Toujours » can add, worded: « Bash(npm test) · ce projet ».
    pub rules: Vec<String>,
    pub from_subagent: bool,
    pub received_at: i64,
    /// The app its session runs in, where « Ouvrir » takes it (« Cursor », « Kiro »).
    #[uniffi(default = "Cursor")]
    pub opens_in: String,
    /// Its session, to find the session's tokens.
    #[uniffi(default = "")]
    pub session_id: String,
    /// The tool Claude wants to use (« Bash », « Edit »), for a permission.
    #[uniffi(default = None)]
    pub tool: Option<String>,
    /// The workspace's callsign (« COO·TOURNÉES »), or the folder's for « Non classé ».
    #[uniffi(default = "")]
    pub callsign: String,
    /// Its session runs in Mirador now (« Sessions sans éditeur ») : `opens_in` says
    /// « Mirador », and « Ouvrir » shows its conversation in the chat.
    #[uniffi(default = false)]
    pub hosted: bool,
    /// Set on a notice for a permission Claude Code shows in the editor while its hook has left
    /// (Claude Code took it back): « Autorisation à donner dans Cursor. » Mirador cannot give it. The card
    /// shows these words, the command when known (`sentence`, `detail`, `tool` as for a
    /// permission), and « Ouvrir dans Cursor » as its one filled button; no Autoriser nor
    /// Refuser.
    #[uniffi(default = None)]
    pub editor_prompt: Option<String>,
    /// For `RequestKind::Terminal`: the screen, its words and its buttons. `sentence` is its
    /// title, `detail` the command a permission prompt shows.
    #[uniffi(default = None)]
    pub terminal: Option<TerminalDialogView>,
    /// Its session has « Accès complet » : what still asks is worth a look.
    #[uniffi(default = false)]
    pub full_access: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SessionView {
    pub session_id: String,
    /// The workspace the session belongs to; `None` when no workspace shown covers it.
    pub workspace_id: Option<i64>,
    pub label: String,
    pub state: SessionState,
    /// « En cours », « En attente », « À relire », « Au repos », « Erreur ».
    pub state_label: String,
    pub summary: Option<String>,
    pub last_activity_at: i64,
    pub in_editor: bool,
    /// Where it runs, `~/…` under the home folder.
    pub folder: String,
    /// The tokens it used, read live from its transcripts; `None` before the first answer
    /// (or without a transcript).
    #[uniffi(default = None)]
    pub tokens: Option<SessionTokensView>,
    /// The app it runs in, when the hook told it: « Cursor », « Windsurf », « iTerm ».
    #[uniffi(default = None)]
    pub host_name: Option<String>,
    /// Where « Ouvrir » takes it: its app, else its workspace's editor (« Ouvrir dans Kiro »).
    #[uniffi(default = "Cursor")]
    pub opens_in: String,
    /// The macOS bundle identifier of that app, for its icon; `None` for Mirador itself (the
    /// app knows its own) or an app without one.
    #[uniffi(default = None)]
    pub opens_in_bundle_identifier: Option<String>,
    /// Its workspace's callsign (« COO·TOURNÉES »), or its folder's for « Non classé ».
    #[uniffi(default = "")]
    pub callsign: String,
    /// When it started, in milliseconds since the epoch.
    #[uniffi(default = 0)]
    pub started_at: i64,
    /// No workspace covers it and the user set it apart from « Non classé » (« Ponctuelle »):
    /// its label says « Ponctuelle », and « Non classé » leaves it out.
    #[uniffi(default = false)]
    pub one_off: bool,
    /// It runs in Mirador now (« Sessions sans éditeur ») : `host_name` and `opens_in` say
    /// « Mirador », and « Ouvrir » shows it in the chat.
    #[uniffi(default = false)]
    pub hosted: bool,
    /// The session's own name, without its project: the one Claude Code shows (given by the
    /// user, else Claude's), else the first prompt, else « Session sans titre ». What
    /// « Renommer… » starts from.
    #[uniffi(default = "")]
    pub title: String,
    /// How freely it works, as Claude Code last told; `None` until it does.
    #[uniffi(default = None)]
    pub mode: Option<PermissionModeKind>,
    /// « Accès complet », « Auto »; empty without a mode.
    #[uniffi(default = "")]
    pub mode_label: String,
    /// Pinned in Mirador (« Épingler »).
    #[uniffi(default = false)]
    pub pinned: bool,
    /// An answer of it is bookmarked, in Mirador or in Claude Code.
    #[uniffi(default = false)]
    pub bookmarked: bool,
    /// The tool it is held with, for the small label naming it: « Codex »; `None` for Claude
    /// Code.
    #[uniffi(default = None)]
    pub agent_label: Option<String>,
    /// Mirador only shows it: no message, no name goes back to its tool.
    #[uniffi(default = false)]
    pub read_only: bool,
    /// It works in one of Mirador's isolated copies.
    #[uniffi(default = false)]
    pub in_copy: bool,
}

/// An editor or app Mirador knows (Réglages › Éditeurs, first setup).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EditorView {
    /// `cursor`, `vscode`, `windsurf`…
    pub id: String,
    /// « Cursor », « VS Code ».
    pub name: String,
    pub family: EditorFamily,
    /// Found on this machine.
    pub installed: bool,
    /// The Claude Code extension is installed in it.
    pub claude_extension: bool,
    /// New sessions can start there with a prompt filled in (VS Code family).
    pub can_launch: bool,
    /// macOS bundle identifier.
    pub bundle_identifier: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum EditorFamily {
    /// VS Code and its forks: the Claude Code extension.
    VsCode,
    JetBrains,
    Terminal,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SessionTokensView {
    /// Every token of the conversation, subagents included.
    pub total: u64,
    /// « 1,2 M tokens ».
    pub total_label: String,
    /// What the latest answer read: the conversation's context.
    pub context: Option<u64>,
    /// « contexte 84 k ».
    pub context_label: Option<String>,
    /// « 1,1 M lus en cache · 60 k écrits en cache · 45 k produits · 2 k envoyés · 120 réponses ».
    pub detail: String,
    /// « ≈ 412,30 $ au tarif de l'API ».
    pub cost_label: String,
    /// Model by model, kind by kind.
    pub cost_lines: Vec<TokenCostLineView>,
    /// What the figure means, and the date of the prices.
    pub cost_note: String,
    /// « Équivalent API », or « Coût estimé » for a session paid with a key.
    #[uniffi(default = "")]
    pub cost_title: String,
    /// « 18,4 M », for a box of figures.
    #[uniffi(default = "")]
    pub total_short: String,
    /// « 142 k ».
    #[uniffi(default = None)]
    pub context_short: Option<String>,
    /// « ≈ 31,20 $ ».
    #[uniffi(default = "")]
    pub cost_short: String,
    /// The model that cost the most: « Opus 5.5 ».
    #[uniffi(default = None)]
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TokenCostLineView {
    /// « Opus 5.5 · cache lu ».
    pub label: String,
    /// « 1,1 M ».
    pub amount: String,
    /// « 0,22 $ ».
    pub cost: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CoreSnapshot {
    /// What waits for the user, most recent first: the requests and the screens the sessions
    /// Mirador runs show in their terminal (`RequestKind::Terminal`), in one queue.
    pub pending: Vec<RequestView>,
    pub sessions: Vec<SessionView>,
    /// « Aucune demande », « 1 demande », « 2 demandes » (a terminal's screen counts as one).
    pub pending_label: String,
    pub running_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WorkspaceStatus {
    /// Found by detection, not confirmed yet.
    Suggested,
    Validated,
    Ignored,
}

/// A project's `STATUS.md`, section by section.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProjectStatusView {
    /// « Fait récemment ».
    pub done: Vec<String>,
    /// « À valider ».
    pub to_validate: Vec<String>,
    /// « Prochaine étape ».
    pub next: Vec<String>,
    /// « Bloquants ».
    pub blockers: Vec<String>,
    /// When the file was last written.
    pub updated_at: Option<i64>,
    /// Each « En cours : <tâche> » section, in the file's order: the tasks under way, each
    /// with its checklist and the session that writes it.
    #[uniffi(default = [])]
    pub tasks: Vec<TaskProgressView>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WorkspaceView {
    pub id: i64,
    pub name: String,
    pub client: Option<String>,
    /// « COO·TOURNÉES » : the client's first letters and the name, in capitals.
    #[uniffi(default = "")]
    pub callsign: String,
    /// Client then folder names: « Atelier Nord · portail · studio ».
    pub repos_label: String,
    /// Its folders' names alone: « portail · studio · vitrine ».
    #[uniffi(default = "")]
    pub folders_label: String,
    /// Place in the sidebar (0 first): by activity, then by name. The list itself comes most
    /// urgent first, for the overview.
    #[uniffi(default = 0)]
    pub sidebar_rank: u32,
    /// Full folder paths, `~/…` under the home folder.
    pub folders: Vec<String>,
    pub status: WorkspaceStatus,
    /// « Suggéré », « Validé », « Masqué ».
    pub status_label: String,
    /// Kept first in the sidebar, and right after what waits in the overview.
    pub pinned: bool,
    /// The user's tags (« Freelance », « Perso »), as given.
    pub tags: Vec<String>,
    /// The most urgent state among the open sessions, `Idle` when none is open.
    pub state: SessionState,
    /// « En attente », « Erreur », « En cours », « À relire », « Au repos ».
    pub state_label: String,
    /// What waits from this workspace's sessions: requests and terminals' screens.
    pub waiting_count: u32,
    /// Open sessions in the running state.
    pub running_count: u32,
    /// « titre — résumé » of the most recent open session, or « Aucune session ouverte. ».
    pub last_line: String,
    pub last_opened_at: Option<i64>,
    /// When something last happened in it (a session's activity, its last opening):
    /// « 15:07 » today, « hier », « avant-hier », « il y a 3 jours »; « — » when never.
    #[uniffi(default = "—")]
    pub activity_label: String,
    /// The editor it opens in: its latest session's, else the default one (« Cursor »).
    #[uniffi(default = "Cursor")]
    pub editor_name: String,
    /// `cursor`, `windsurf`…
    #[uniffi(default = "cursor")]
    pub editor_id: String,
    /// macOS bundle identifier of that editor (windows put in front, thumbnails).
    #[uniffi(default = None)]
    pub editor_bundle_identifier: Option<String>,
    /// Where a new session of it starts: its editor when the Claude Code extension can take a
    /// prompt there, else the default editor (« Lancer dans Cursor »).
    #[uniffi(default = "Cursor")]
    pub launch_editor_name: String,
    /// The `STATUS.md` of each folder that has one, the most recently written first (a
    /// `.code-workspace` may hold one repository per folder).
    #[uniffi(default = [])]
    pub folder_statuses: Vec<FolderStatusView>,
    /// The task under way most recently written to, every folder's `STATUS.md` counted.
    #[uniffi(default = None)]
    pub task_progress: Option<TaskProgressView>,
    /// « + 1 autre tâche en cours » when there are others (another session's, another
    /// folder's).
    #[uniffi(default = None)]
    pub other_tasks_label: Option<String>,
    /// How many tasks under way besides `task_progress` (« +2 »).
    #[uniffi(default = 0)]
    pub other_task_count: u32,
    /// Every task under way, `task_progress` first, then by last write: the bubble of the
    /// gauge in « Vue d’ensemble ».
    #[uniffi(default = [])]
    pub tasks_in_progress: Vec<TaskProgressView>,
    /// Read from `STATUS.md` in the first folder; `None` when there is no such file.
    pub project_status: Option<ProjectStatusView>,
}

#[derive(uniffi::Object)]
pub struct MiradorCore {
    handle: ServerHandle,
    address: String,
}

#[uniffi::export]
impl MiradorCore {
    /// Opens the base and listens for Claude Code's hooks. Fails when another Mirador runs.
    #[uniffi::constructor]
    pub fn start(listener: Arc<dyn CoreListener>) -> Result<Arc<Self>, CoreError> {
        let on_change: ChangeListener = Arc::new(move || listener.state_changed());
        let config = ServerConfig {
            on_change: Some(on_change),
            ..ServerConfig::for_current_user()
        };
        let address = config.address.clone();
        let server = Server::bind(config).map_err(|error| match error {
            ServerError::Listen(ListenError::AlreadyRunning(_)) => failed(tr!(
                "Mirador est déjà lancé ailleurs (socket {0}) : quitter l'autre instance, ou arrêter `mirador serve`.",
                address
            )),
            other => failed(tr!("Mirador n'a pas pu démarrer : {0}", other)),
        })?;
        let handle = server.handle();
        std::thread::Builder::new()
            .name("mirador-server".into())
            .spawn(move || server.run())
            .map_err(|e| failed(tr!("Mirador n'a pas pu démarrer : {0}", e)))?;
        let core = Arc::new(Self { handle, address });
        // `mirador pick`: the cascade of this app, with its keys.
        let weak = Arc::downgrade(&core);
        core.handle.set_pick_handler(Arc::new(move |text| {
            let core = weak.upgrade().ok_or(tr!("Mirador s'arrête."))?;
            core.pick_report(text)
        }));
        Ok(core)
    }

    pub fn snapshot(&self) -> Result<CoreSnapshot, CoreError> {
        let core = self.handle.snapshot().map_err(failed)?;
        let mut snapshot = view(core.clone());
        // What waits first, then by the user's last message (not Claude's activity).
        let mut ordered: Vec<Option<SessionView>> = snapshot.sessions.drain(..).map(Some).collect();
        snapshot.sessions = present::session_order(&core.sessions)
            .into_iter()
            .filter_map(|i| ordered[i].take())
            .collect();
        self.fill_tokens(&mut snapshot.sessions);
        self.fill_hosts(&core, &mut snapshot.sessions);
        self.fill_request_hosts(&core, &mut snapshot.pending);
        Ok(snapshot)
    }

    pub fn allow(&self, request_id: i64) -> Result<(), CoreError> {
        self.answer_with(request_id, Answer::Allow)
    }

    /// `rule_index`: position in `RequestView.rules`.
    pub fn allow_always(&self, request_id: i64, rule_index: u32) -> Result<(), CoreError> {
        self.answer_with(
            request_id,
            Answer::AllowAlways {
                suggestion: rule_index as usize,
            },
        )
    }

    pub fn deny(&self, request_id: i64) -> Result<(), CoreError> {
        self.answer_with(request_id, Answer::Deny { message: None })
    }

    /// Question text → chosen label (several labels joined by ", "), or free text.
    pub fn answer_questions(
        &self,
        request_id: i64,
        answers: HashMap<String, String>,
    ) -> Result<(), CoreError> {
        let answers: BTreeMap<String, String> = answers.into_iter().collect();
        self.answer_with(request_id, Answer::Answers { answers })
    }

    /// « Ouvrir dans Cursor » : hands the request back to the editor and opens the workspace.
    pub fn open_in_editor(&self, request_id: i64) -> Result<(), CoreError> {
        self.handle
            .open_in_editor(request_id, Channel::Notch)
            .map_err(failed)
    }

    /// « Ramener l'éditeur quand une autorisation l'attend » : the requests (permissions shown
    /// in the editor) whose editor window should come to the front now, each given once. The
    /// core decided; the app brings the window up (Accessibility on the Mac), else calls
    /// `show_request_editor`. Never an answer.
    pub fn take_editor_raises(&self) -> Vec<i64> {
        self.handle.take_editor_raises()
    }

    /// The editor of the request's session in front, on its workspace, the way « Ouvrir » opens
    /// it; the request stays as it is (nothing is answered nor handed back).
    pub fn show_request_editor(&self, request_id: i64) -> Result<(), CoreError> {
        self.handle.show_request_editor(request_id).map_err(failed)
    }

    pub fn socket_address(&self) -> String {
        self.address.clone()
    }

    /// The workspaces not ignored, most urgent first: waiting, error, running, review, idle;
    /// then the most recently active or opened.
    pub fn workspaces(&self) -> Result<Vec<WorkspaceView>, CoreError> {
        let snapshot = self.handle.snapshot().map_err(failed)?;
        // Each STATUS.md as the core keeps it: read again when its date changed.
        let mut views = workspace_views(&snapshot, |folder| self.handle.project_status(folder));
        self.fill_editors(&snapshot, &mut views);
        Ok(views)
    }

    /// Every workspace, the ignored ones too (« Écartés » in Réglages), in the same order as
    /// `workspaces`. Reads each first folder's `STATUS.md`.
    pub fn all_workspaces(&self) -> Result<Vec<WorkspaceView>, CoreError> {
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let all = self.handle.all_workspaces().map_err(failed)?;
        let mut views =
            all_workspace_views(&snapshot, &all, |folder| self.handle.project_status(folder));
        self.fill_editors(&snapshot, &mut views);
        Ok(views)
    }

    /// What waits in a workspace (its requests and its terminals' screens), most recent first.
    pub fn workspace_requests(&self, workspace_id: i64) -> Result<Vec<RequestView>, CoreError> {
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let mut requests = workspace_request_views(&snapshot, workspace_id);
        self.fill_request_hosts(&snapshot, &mut requests);
        Ok(requests)
    }

    /// A workspace's sessions of the last days, most recently active first.
    pub fn workspace_sessions(&self, workspace_id: i64) -> Result<Vec<SessionView>, CoreError> {
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let mut sessions = workspace_session_views(&snapshot, workspace_id);
        self.fill_tokens(&mut sessions);
        self.fill_hosts(&snapshot, &mut sessions);
        Ok(sessions)
    }

    /// Confirms a suggested workspace (or brings back an ignored one).
    pub fn validate_workspace(&self, id: i64) -> Result<(), CoreError> {
        self.handle
            .set_workspace_status(id, model::WorkspaceStatus::Validated)
            .map_err(failed)
    }

    /// « Masquer » : out of the lists, its sessions go to the workspace around it (`Commissions`
    /// for `Commissions/frontend`); detection will not suggest it again.
    pub fn ignore_workspace(&self, id: i64) -> Result<(), CoreError> {
        self.handle
            .set_workspace_status(id, model::WorkspaceStatus::Ignored)
            .map_err(failed)
    }

    /// « Afficher » : shows a hidden workspace again, as a validated one (the user wants it).
    pub fn restore_workspace(&self, id: i64) -> Result<(), CoreError> {
        self.handle
            .set_workspace_status(id, model::WorkspaceStatus::Validated)
            .map_err(failed)
    }

    /// « Créer un workspace pour ce dossier » on a session in « Non classé »: its repository
    /// becomes a validated workspace and takes the session. Returns the new workspace's id.
    pub fn create_workspace_for_session(&self, session_id: String) -> Result<i64, CoreError> {
        self.handle
            .create_workspace_for_session(&session_id)
            .map_err(failed)
    }

    /// « Épingler » : first in the sidebar; pinning also validates the workspace.
    pub fn set_workspace_pinned(&self, id: i64, pinned: bool) -> Result<(), CoreError> {
        self.handle.set_workspace_pinned(id, pinned).map_err(failed)
    }

    /// The workspaces an editor window shows now, and those it stopped showing since the last
    /// call: seen open now, so a workspace just closed stays among the recent ones rather than
    /// going back to its old place.
    pub fn mark_workspaces_seen_open(&self, ids: Vec<i64>) -> Result<(), CoreError> {
        self.handle.mark_workspaces_seen_open(&ids).map_err(failed)
    }

    /// « Ouvrir dans Cursor » on a workspace: its `.code-workspace`, else its first folder, in
    /// the editor chosen in Réglages. Waits for the editor: call it off the main thread.
    pub fn open_workspace(&self, workspace_id: i64) -> Result<(), CoreError> {
        self.handle.open_workspace(workspace_id).map_err(failed)
    }

    /// Reads the editors' and Claude Code's recent folders again and stores new suggestions.
    /// Reads files: call it off the main thread. The listener is told when it is done.
    pub fn detect_workspaces(&self) -> Result<(), CoreError> {
        self.handle.detect().map(|_| ()).map_err(failed)
    }

    /// The command bar's first guess, by keywords, with what the small model needs when the
    /// keywords are not clear (`model_*` fields). Empty below 4 characters.
    pub fn suggest_project(&self, text: String) -> Result<ProjectSuggestion, CoreError> {
        let workspaces = self.registry()?;
        let keywords = picker::suggest_by_keywords(&text, &workspaces);
        self.project_suggestion(&text, &workspaces, &keywords)
    }

    /// Merges the small model's answer (an identifier such as `w3`, or nothing) with the
    /// keywords: preselected only when both agree, otherwise three choices.
    pub fn settle_project(
        &self,
        text: String,
        model_answer: Option<String>,
    ) -> Result<ProjectSuggestion, CoreError> {
        let workspaces = self.registry()?;
        let keywords = picker::suggest_by_keywords(&text, &workspaces);
        let model_pick = model_answer
            .as_deref()
            .and_then(picker::parse_model_id)
            .filter(|id| workspaces.iter().any(|w| w.id == *id));
        let combined = picker::combine(&keywords, model_pick);
        self.project_suggestion(&text, &workspaces, &combined)
    }

    /// « Lancer » : opens the workspace in its editor (or `editor_id`, picked in « Lancer »'s
    /// menu), then the extension with the request filled in (not sent: the user sends it, the
    /// session stays interactive). When the user picked another workspace than the suggested
    /// one, the choice is kept as an example for next time. Waits for the editor: call it off
    /// the main thread.
    pub fn launch(
        &self,
        workspace_id: i64,
        text: String,
        suggested_id: Option<i64>,
        editor_id: Option<String>,
    ) -> Result<(), CoreError> {
        let workspaces = self.registry()?;
        let workspace = workspaces
            .iter()
            .find(|w| w.id == workspace_id)
            .ok_or_else(|| failed(tr!("Workspace n° {0} introuvable.", workspace_id)))?;
        let editor = self.chosen_launch_editor(Some(workspace_id), editor_id.as_deref())?;
        self.open_prefilled(&editor, &workspace.open_target(), &text)?;
        if suggested_id != Some(workspace_id) {
            self.remember_example(&text, workspace_id)?;
        }
        Ok(())
    }

    /// « Ouvrir dans Cursor » on a session: its workspace, then its conversation. A session
    /// Mirador runs is shown in the chat instead (« Reprendre dans Cursor » moves it).
    pub fn open_session(&self, session_id: String) -> Result<(), CoreError> {
        if self.handle.hosted().is_running(&session_id) {
            return Err(failed(hosted::runs_in_mirador()));
        }
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let session = snapshot
            .session(&session_id)
            .ok_or_else(|| failed(tr!("Session introuvable.")))?;
        let target = self.session_target(&snapshot, session);
        let editor = self.handle.editor_for_session(&session_id);
        if !editor.can_launch() || session.agent.is_read_only() {
            // A JetBrains IDE opens the folder; a terminal comes back to the front. Another
            // tool's session has no link of its own: its project opens.
            return launcher::open_workspace(&editor, &target).map_err(|e| failed(e.to_string()));
        }
        let link = launcher::extension_link(&editor, None, Some(&session_id))
            .map_err(|e| failed(e.to_string()))?;
        open_then_link(&editor, &target, &link)
    }

    /// « Ouvrir dans Cursor » on a file of a session's changes, or on one of its lines: the
    /// file in the window of the session's project or copy. `position` and `text` are the
    /// line's in the diff; the file may have moved on since. Waits for the editor: call it off
    /// the main thread.
    pub fn open_session_file(
        &self,
        session_id: String,
        path: String,
        position: Option<u64>,
        text: Option<String>,
    ) -> Result<(), CoreError> {
        let file = PathBuf::from(path);
        if !file.is_file() {
            return Err(failed(tr!("{0} n'existe plus.", file.display())));
        }
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let session = snapshot
            .session(&session_id)
            .ok_or_else(|| failed(tr!("Session introuvable.")))?;
        let target = self.session_target(&snapshot, session);
        let editor = self.handle.editor_for_files(&session_id);
        let line = launcher::line_of(&file, position, text.as_deref());
        launcher::open_file(&editor, Some(&target), &file, line).map_err(|e| failed(e.to_string()))
    }

    /// The message de suivi, its window already in front: the extension's link alone brings the
    /// conversation's tab (no folder to open, no wait).
    pub fn open_session_link(&self, session_id: String) -> Result<(), CoreError> {
        let editor = self.handle.editor_for_session(&session_id);
        let link = launcher::extension_link(&editor, None, Some(&session_id))
            .map_err(|e| failed(e.to_string()))?;
        launcher::open_link(&link).map_err(|e| failed(e.to_string()))
    }

    /// The message de suivi, its window closed: the session's workspace opens in its editor;
    /// the interface waits for the window, then brings the conversation.
    pub fn open_session_workspace(&self, session_id: String) -> Result<(), CoreError> {
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let session = snapshot
            .session(&session_id)
            .ok_or_else(|| failed(tr!("Session introuvable.")))?;
        let target = self.session_target(&snapshot, session);
        let editor = self.handle.editor_for_session(&session_id);
        launcher::open_workspace(&editor, &target).map_err(|e| failed(e.to_string()))
    }

    /// The editors of the VS Code family Mirador knows, installed first (Réglages › Éditeurs,
    /// first setup). Scans the apps folders: call it off the main thread.
    pub fn editors(&self) -> Vec<EditorView> {
        let home = paths::home();
        let mut list: Vec<EditorView> = self
            .handle
            .editors()
            .iter()
            .filter(|e| e.family == editors::Family::VsCode)
            .map(|e| editor_view(e, &home))
            .collect();
        list.sort_by_key(|e| (!e.installed, !e.claude_extension));
        list
    }

    /// The editors « Lancer »'s menu offers for a new conversation, after « Dans Mirador »: the
    /// project's editor first (the one of Réglages without a project), then the other editors
    /// chosen in Réglages › Éditeurs whose Claude Code extension can receive the request. No
    /// scan: cheap enough for every refresh.
    pub fn launch_editors(&self, workspace_id: Option<i64>) -> Vec<EditorView> {
        let home = paths::home();
        let first = match workspace_id {
            Some(id) => self.launch_editor(id),
            None => self.editor(),
        };
        self.handle
            .launch_editors(first)
            .iter()
            .map(|e| editor_view(e, &home))
            .collect()
    }

    /// The editors whose windows Mirador watches (thumbnails, putting a window in front): the
    /// chosen ones, the default first. No scan: cheap enough for every refresh.
    pub fn watched_editors(&self) -> Vec<EditorView> {
        let home = paths::home();
        self.handle
            .chosen_editors()
            .iter()
            .map(|e| editor_view(e, &home))
            .collect()
    }

    /// The bundle identifiers of the editors whose windows Mirador watches (thumbnails,
    /// putting a window in front): the chosen ones, the default first.
    pub fn watched_editor_bundle_identifiers(&self) -> Vec<String> {
        self.handle
            .chosen_editors()
            .iter()
            .filter_map(|e| e.bundle_id().map(str::to_string))
            .collect()
    }

    /// The workspace of a request's session (pending or answered); `None` when the session is
    /// not attached to a workspace, or the request is unknown.
    pub fn request_workspace(&self, request_id: i64) -> Option<i64> {
        if request_id < 0 {
            // A terminal's screen: its session's workspace.
            let snapshot = self.handle.snapshot().ok()?;
            let dialog = snapshot
                .terminal_dialogs
                .iter()
                .find(|d| hosted::terminal_request_id(d.id) == request_id)?;
            return request_workspace_of(&snapshot, &dialog.session_id);
        }
        self.handle.request_workspace(request_id).ok().flatten()
    }

    // Réglages

    pub fn settings(&self) -> Result<SettingsView, CoreError> {
        self.handle
            .app_settings()
            .map(settings_view)
            .map_err(failed)
    }

    /// Checks and saves the settings (numbers are brought back into range, the charter's orange
    /// is stored as no color), then the listener is told.
    pub fn update_settings(&self, settings: SettingsView) -> Result<(), CoreError> {
        let previous = self.handle.app_settings().map_err(failed)?;
        self.handle
            .update_app_settings(app_settings(settings).with_legacy_picker(&previous))
            .map(|_| ())
            .map_err(failed)
    }

    /// The signal colors for the chosen color and a theme, as `#rrggbb`. Following the
    /// system's accent: from the one `set_system_accent_color` handed over.
    pub fn signal_palette(&self, dark: bool) -> SignalPalette {
        let settings = self.handle.app_settings().unwrap_or_default();
        let system = system_accent::current();
        signal_palette_view(settings.signal_palette_with(system.as_deref(), dark))
    }

    /// The accent colors for a theme (`signal`: the fill, `signal_soft`: the soft background,
    /// `on_signal`: text on the fill), from the same « Couleur » as the signal.
    pub fn accent_palette(&self, dark: bool) -> SignalPalette {
        let settings = self.handle.app_settings().unwrap_or_default();
        let system = system_accent::current();
        signal_palette_view(settings.accent_palette_with(system.as_deref(), dark))
    }

    /// « Brancher Claude Code » : the state of `~/.claude/settings.json` for the app's
    /// `mirador-hook` (`hook_path`, inside the app bundle).
    pub fn claude_integration(&self, hook_path: String) -> IntegrationStatus {
        let path = paths::claude_user_settings();
        let command = self.hook_command(&hook_path);
        integration_view(&path, integration::read_status(&path, &command))
    }

    /// Installs Mirador's hooks in `~/.claude/settings.json`, after a copy to
    /// `settings.json.bak`. Call it only when the user asked for it. `replace_notifications`:
    /// remove the other Notification hooks (`terminal-notifier`…); `remove_other_apps`: remove
    /// the other notch apps' hooks. The listener is told.
    pub fn connect_claude_code(
        &self,
        hook_path: String,
        replace_notifications: bool,
        remove_other_apps: bool,
    ) -> Result<(), CoreError> {
        if !Path::new(&hook_path).is_file() || !hook_path.contains(claude_settings::MARKER) {
            return Err(failed(tr!(
                "mirador-hook introuvable : {0}",
                present::tilde(&hook_path)
            )));
        }
        let path = paths::claude_user_settings();
        let options = integration::ConnectOptions {
            replace_notification_hooks: replace_notifications,
            remove_other_notch_apps: remove_other_apps,
        };
        integration::connect(&path, &self.hook_command(&hook_path), options)
            .map_err(|e| settings_file_error(&path, e))?;
        self.handle.notify_change();
        Ok(())
    }

    /// Removes Mirador's hooks, and only them, from `~/.claude/settings.json` (after a copy to
    /// `settings.json.bak`). The listener is told.
    pub fn disconnect_claude_code(&self) -> Result<(), CoreError> {
        let path = paths::claude_user_settings();
        integration::disconnect(&path).map_err(|e| settings_file_error(&path, e))?;
        self.handle.notify_change();
        Ok(())
    }

    /// « Toujours autorisé » : the rules of `~/.claude/settings.json` (tous les projets), then
    /// those of each workspace's `.claude/settings.local.json` (ce projet). Reads files.
    pub fn allow_rules(&self) -> Result<Vec<AllowRuleView>, CoreError> {
        Ok(self
            .allow_rule_list()?
            .into_iter()
            .map(allow_rule_view)
            .collect())
    }

    /// Removes a rule from its file (`AllowRuleView.file`), after a copy to `<file>.bak`. Only
    /// the files `allow_rules` lists are accepted. The listener is told.
    pub fn remove_allow_rule(&self, file: String, rule: String) -> Result<(), CoreError> {
        let file = PathBuf::from(file);
        if !self.allow_rule_list()?.iter().any(|r| r.file == file) {
            return Err(failed(tr!(
                "{0} n'est pas un fichier de règles de Claude Code.",
                present::tilde(&file.to_string_lossy())
            )));
        }
        let removed =
            allow_rules::remove(&file, &rule).map_err(|e| settings_file_error(&file, e))?;
        if !removed {
            return Err(failed(tr!("La règle {0} n'y est plus.", rule)));
        }
        self.handle.notify_change();
        Ok(())
    }

    /// Where « Ajouter des règles » can write: every project first, then each workspace by name.
    pub fn allow_rule_targets(&self) -> Result<Vec<RuleTargetView>, CoreError> {
        let mut projects = self.rule_projects()?;
        projects.retain(|(_, folder)| folder.is_dir());
        projects.sort_by_key(|(name, _)| name.to_lowercase());
        let mut targets = vec![rule_target(
            tr!("Tous les projets").to_string(),
            &paths::claude_user_settings(),
        )];
        for (name, folder) in projects {
            let target = rule_target(name, &allow_rules::project_settings_file(&folder));
            if !targets.iter().any(|known| known.file == target.file) {
                targets.push(target);
            }
        }
        Ok(targets)
    }

    /// What `text`, typed or pasted, would add to `file` (one of `allow_rule_targets`): shown
    /// before anything is written. Reads files.
    pub fn draft_allow_rules(
        &self,
        file: String,
        text: String,
    ) -> Result<RuleDraftView, CoreError> {
        let target = self.rule_target_of(&file)?;
        Ok(rule_draft_view(read_rule_draft(
            Path::new(&target.file),
            &text,
        )?))
    }

    /// « Ajouter » : writes the new rules of `text` in `file`, at once, after a copy to
    /// `<file>.bak`. Call it only on the user's click. What Claude Code would ignore is not
    /// written and comes back in `left`. The listener is told.
    pub fn add_allow_rules(&self, file: String, text: String) -> Result<AddedRulesView, CoreError> {
        let target = self.rule_target_of(&file)?;
        let file = Path::new(&target.file);
        let draft = read_rule_draft(file, &text)?;
        let added =
            allow_rules::add(file, &draft.new_rules()).map_err(|e| settings_file_error(file, e))?;
        if added > 0 {
            self.handle.notify_change();
        }
        Ok(AddedRulesView {
            message: (added > 0).then(|| {
                trn!(
                    added,
                    "{0} règle ajoutée · {1}",
                    "{0} règles ajoutées · {1}",
                    target.title
                )
            }),
            left: draft.invalid_lines().join("\n"),
        })
    }

    /// Before `pick_project`: the cascade's pick without Apple's model (Jev, Claude Haiku,
    /// Ollama, as switched on in Réglages), as an identifier such as `w3` to hand to
    /// `settle_project`; `None` when no model answered. Waits on the network: call it off the
    /// main thread.
    pub fn pick_with_fallback(&self, text: String) -> Option<String> {
        let workspaces = self.registry().ok()?;
        let outcome = self.run_picker(&text, &workspaces, None).ok()?;
        keys::first_model_pick(&outcome).map(|id| format!("w{id}"))
    }
}

/// A workspace offered by the command bar.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceChoice {
    pub id: i64,
    pub name: String,
    pub client: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ProjectSuggestion {
    /// Preselected workspace, when one clearly stands out.
    pub chosen: Option<i64>,
    /// Up to three choices, most likely first.
    pub choices: Vec<WorkspaceChoice>,
    /// For the small model, when `chosen` is empty.
    pub model_instructions: String,
    pub model_prompt: String,
    pub model_identifiers: Vec<String>,
}

const PICK_EXAMPLES_SETTING: &str = "pick_examples";
const MAX_PICK_EXAMPLES: usize = 20;

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredExample {
    request: String,
    workspace_id: i64,
}

impl MiradorCore {
    fn answer_with(&self, request_id: i64, answer: Answer) -> Result<(), CoreError> {
        self.handle
            .answer(request_id, answer, Channel::Notch)
            .map_err(failed)
    }

    /// The workspaces a request can go to, most recently opened first.
    fn registry(&self) -> Result<Vec<Workspace>, CoreError> {
        let mut workspaces = self.handle.snapshot().map_err(failed)?.workspaces;
        workspaces.sort_by_key(|w| Reverse(w.last_opened_at));
        Ok(workspaces)
    }

    fn examples(&self) -> Result<Vec<StoredExample>, CoreError> {
        Ok(self
            .handle
            .setting(PICK_EXAMPLES_SETTING)
            .map_err(failed)?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    fn remember_example(&self, request: &str, workspace_id: i64) -> Result<(), CoreError> {
        let mut examples = self.examples()?;
        examples.push(StoredExample {
            request: mirador_core::util::truncate(request, 200),
            workspace_id,
        });
        let excess = examples.len().saturating_sub(MAX_PICK_EXAMPLES);
        examples.drain(..excess);
        let text = serde_json::to_string(&examples).map_err(|e| failed(e.to_string()))?;
        self.handle
            .set_setting(PICK_EXAMPLES_SETTING, &text)
            .map_err(failed)
    }

    /// The small model's prompt and the identifiers it may answer.
    fn model_input(
        &self,
        text: &str,
        workspaces: &[Workspace],
    ) -> Result<(String, Vec<String>), CoreError> {
        let examples: Vec<picker::Example> = self
            .examples()?
            .into_iter()
            .map(|e| picker::Example {
                request: e.request,
                workspace_id: e.workspace_id,
            })
            .collect();
        let for_model = &workspaces[..workspaces.len().min(picker::MAX_MODEL_WORKSPACES)];
        Ok((
            picker::model_prompt(text, for_model, &examples),
            for_model.iter().map(picker::model_id).collect(),
        ))
    }

    fn project_suggestion(
        &self,
        text: &str,
        workspaces: &[Workspace],
        suggestion: &picker::Suggestion,
    ) -> Result<ProjectSuggestion, CoreError> {
        let (model_prompt, model_identifiers) = self.model_input(text, workspaces)?;
        Ok(ProjectSuggestion {
            chosen: suggestion.chosen,
            choices: suggestion
                .candidates
                .iter()
                .filter_map(|id| workspaces.iter().find(|w| w.id == *id))
                .map(|w| WorkspaceChoice {
                    id: w.id,
                    name: w.name.clone(),
                    client: w.client.clone(),
                })
                .collect(),
            model_instructions: picker::MODEL_INSTRUCTIONS.to_string(),
            model_prompt,
            model_identifiers,
        })
    }

    /// The editor chosen in Réglages for new sessions.
    pub(crate) fn editor(&self) -> editors::Editor {
        self.handle.default_editor()
    }

    /// Where a new session of a workspace starts: its editor when the Claude Code extension can
    /// receive a prompt there, else the default editor.
    pub(crate) fn launch_editor(&self, workspace_id: i64) -> editors::Editor {
        let editor = self.handle.editor_for_workspace(workspace_id);
        if editor.can_launch() {
            editor
        } else {
            self.editor()
        }
    }

    /// Where a new conversation starts in an editor: `editor_id` when the user picked one in
    /// « Lancer »'s menu (it must be one of [`Self::launch_editors`]), else the project's editor,
    /// or the one of Réglages without a project.
    pub(crate) fn chosen_launch_editor(
        &self,
        workspace_id: Option<i64>,
        editor_id: Option<&str>,
    ) -> Result<editors::Editor, CoreError> {
        let first = match workspace_id {
            Some(id) => self.launch_editor(id),
            None => self.editor(),
        };
        let Some(id) = editor_id else {
            return Ok(first);
        };
        self.handle
            .launch_editors(first)
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| {
                failed(tr!(
                    "Cet éditeur ne peut pas recevoir la demande : choisis-en un autre dans le menu de « Lancer »."
                ))
            })
    }

    /// Each workspace's editor.
    fn fill_editors(&self, snapshot: &Snapshot, workspaces: &mut [WorkspaceView]) {
        let map = self.handle.editor_map(snapshot);
        for workspace in workspaces {
            let editor = map.workspace(workspace.id);
            workspace.editor_name = editor.name.clone();
            workspace.editor_id = editor.id.clone();
            workspace.editor_bundle_identifier = editor.bundle_id().map(str::to_string);
            workspace.launch_editor_name = if editor.can_launch() {
                editor.name.clone()
            } else {
                map.default.name.clone()
            };
        }
    }

    /// Where « Ouvrir » takes each request: its session's app, or the chat for a session
    /// Mirador runs.
    fn fill_request_hosts(&self, snapshot: &Snapshot, requests: &mut [RequestView]) {
        let map = self.handle.editor_map(snapshot);
        for view in requests {
            if view.terminal.is_some() {
                // A terminal's screen: its session runs in Mirador, the chat shows it.
                view.opens_in = hosted::HOST_NAME.to_string();
                view.hosted = true;
                continue;
            }
            let Some(request) = snapshot.pending.iter().find(|r| r.id == view.id) else {
                view.opens_in = map.default.name.clone();
                continue;
            };
            view.hosted = self.handle.hosted().is_running(&request.session_id);
            if view.hosted {
                // Answered in the chat: never handed to a terminal nobody sees.
                view.opens_in = hosted::HOST_NAME.to_string();
            } else {
                let workspace = snapshot
                    .session(&request.session_id)
                    .and_then(|s| s.workspace_id);
                view.opens_in = map.session(&request.session_id, workspace).name.clone();
            }
            if view.editor_prompt.is_some() {
                view.editor_prompt = Some(present::editor_prompt_label(&view.opens_in));
            }
        }
    }

    /// Each session's app, and where « Ouvrir » takes it. A session Mirador runs says
    /// « Mirador » for both; one it ran before still says « Mirador » as its app, and opens in
    /// its editor (where it continues).
    fn fill_hosts(&self, snapshot: &Snapshot, sessions: &mut [SessionView]) {
        let map = self.handle.editor_map(snapshot);
        let history = self.handle.hosted_history();
        let hosted = self.handle.hosted();
        for session in sessions {
            session.hosted = hosted.is_running(&session.session_id);
            session.host_name = if session.hosted || history.contains(&session.session_id) {
                Some(hosted::HOST_NAME.to_string())
            } else {
                map.host(&session.session_id).map(|e| e.name.clone())
            };
            if session.hosted {
                session.opens_in = hosted::HOST_NAME.to_string();
                session.opens_in_bundle_identifier = None;
            } else {
                let editor = map.session(&session.session_id, session.workspace_id);
                session.opens_in = editor.name.clone();
                session.opens_in_bundle_identifier = editor.bundle_id().map(str::to_string);
            }
        }
    }

    /// The hook's command line; the socket is named only when it is not where `mirador-hook`
    /// looks by default (overridden for development).
    fn hook_command(&self, hook_path: &str) -> String {
        let overridden = std::env::var_os(paths::ENV_SOCKET).is_some()
            || std::env::var_os(paths::ENV_DATA_DIR).is_some();
        claude_settings::hook_command(
            Path::new(hook_path),
            overridden.then_some(self.address.as_str()),
        )
    }

    fn allow_rule_list(&self) -> Result<Vec<allow_rules::AllowRule>, CoreError> {
        Ok(allow_rules::list(
            &paths::claude_user_settings(),
            &self.rule_projects()?,
        ))
    }

    /// The workspaces whose rules are listed: name, first folder.
    fn rule_projects(&self) -> Result<Vec<(String, PathBuf)>, CoreError> {
        let snapshot = self.handle.snapshot().map_err(failed)?;
        Ok(snapshot
            .workspaces
            .iter()
            .filter(|w| w.status != model::WorkspaceStatus::Ignored)
            .filter_map(|w| w.folders.first().map(|f| (w.name.clone(), f.clone())))
            .collect())
    }

    /// The target `file` names; an error for any other file, which is never written.
    fn rule_target_of(&self, file: &str) -> Result<RuleTargetView, CoreError> {
        self.allow_rule_targets()?
            .into_iter()
            .find(|target| target.file == file)
            .ok_or_else(|| {
                failed(tr!(
                    "{0} n'est pas un fichier de règles de Claude Code.",
                    present::tilde(file)
                ))
            })
    }
}

/// `text` against the rules of `file` and those of every project.
fn read_rule_draft(file: &Path, text: &str) -> Result<allow_rules::Draft, CoreError> {
    let here = allow_rules::read_allow(file).map_err(|e| settings_file_error(file, e))?;
    // Unreadable, it only misses « Déjà autorisée pour tous les projets ».
    let everywhere = allow_rules::read_allow(&paths::claude_user_settings()).unwrap_or_default();
    Ok(allow_rules::draft(text, &here, &everywhere))
}

/// The link goes to the window in front: open (or bring back) the workspace first, give the
/// editor a moment, then hand the link over.
fn open_then_link(editor: &editors::Editor, target: &Path, link: &str) -> Result<(), CoreError> {
    launcher::open_workspace(editor, target).map_err(|e| failed(e.to_string()))?;
    std::thread::sleep(std::time::Duration::from_millis(900));
    launcher::open_link(link).map_err(|e| failed(e.to_string()))
}

fn editor_view(editor: &editors::Editor, home: &Path) -> EditorView {
    EditorView {
        id: editor.id.clone(),
        name: editor.name.clone(),
        family: match editor.family {
            editors::Family::VsCode => EditorFamily::VsCode,
            editors::Family::JetBrains => EditorFamily::JetBrains,
            editors::Family::Terminal => EditorFamily::Terminal,
        },
        installed: editor.is_installed(),
        claude_extension: editor.has_claude_extension(home),
        can_launch: editor.can_launch(),
        bundle_identifier: editor.bundle_id().map(str::to_string),
    }
}

/// « à l'instant », « il y a 5 min »…
#[uniffi::export]
pub fn time_ago(now_ms: i64, at_ms: i64) -> String {
    present::ago(now_ms, at_ms)
}

/// A workspace's callsign: « COO·TOURNÉES » (the previews; the views carry their own).
#[uniffi::export]
pub fn workspace_callsign(name: String, client: Option<String>) -> String {
    present::callsign(&name, client.as_deref())
}

/// « 48 min », « 1 h 25 ».
#[uniffi::export]
pub fn duration_label(ms: i64) -> String {
    present::duration(ms)
}

/// « 18:20 », in local time.
#[uniffi::export]
pub fn clock_label(at_ms: i64) -> String {
    present::clock(at_ms)
}

/// « lundi 7 décembre », in local time.
#[uniffi::export]
pub fn day_label(at_ms: i64) -> String {
    present::day(at_ms)
}

/// The line between two messages of different days: « Aujourd’hui », « Hier », « lundi 7
/// décembre »; the same words for two moments of the same day, and only then.
#[uniffi::export]
pub fn thread_day_label(now_ms: i64, at_ms: i64) -> String {
    present::thread_day(now_ms, at_ms)
}

#[uniffi::export]
pub fn current_time_ms() -> i64 {
    mirador_core::util::now_ms()
}

/// A counter of one state: « 2 demandes » (what waits is counted in requests), « 1 erreur »,
/// « 3 en cours », « 1 à relire », « 2 au repos ».
#[uniffi::export]
pub fn state_count_label(state: SessionState, count: u32) -> String {
    present::state_count_label(core_state(state), count as usize)
}

/// The nine colors of « Couleur du signal », named in the interface's language. The first is
/// the charter's orange: choosing it stores no color (`SettingsView.signal_color` is then
/// `None`).
#[uniffi::export]
pub fn signal_swatches() -> Vec<Swatch> {
    palette::SWATCHES
        .iter()
        .map(|s| Swatch {
            name: mirador_core::i18n::translate(s.name),
            hex: s.hex.to_string(),
        })
        .collect()
}

/// The sounds « Son à l'arrivée d'une demande » offers besides « Aucun », by name (« Tink »,
/// « Glass »): the default first.
#[uniffi::export]
pub fn notch_sounds() -> Vec<String> {
    settings::NOTCH_SOUNDS
        .iter()
        .map(|name| name.to_string())
        .collect()
}

/// Mirador's version (the workspace's `Cargo.toml`, which `bundle.sh` writes into Info.plist):
/// Réglages › Général › « Mises à jour ».
#[uniffi::export]
pub fn app_version() -> String {
    mirador_core::VERSION.to_string()
}

/// How often Sparkle looks for a new version, in seconds (`mirador_core::UPDATE_CHECK_INTERVAL_SECS`).
#[uniffi::export]
pub fn update_check_interval_seconds() -> u64 {
    mirador_core::UPDATE_CHECK_INTERVAL_SECS
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Appearance {
    /// Follows the Mac.
    Auto,
    Light,
    Dark,
}

/// « Thème de l'encoche » (of the floating window on Windows and Linux): dark by default,
/// whatever the app's theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NotchAppearance {
    Dark,
    Light,
    /// The app's own (`SettingsView.appearance`, the system's on Auto).
    App,
}

/// « Bouton Autoriser » : in the signal color, or in ink.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AllowButtonStyle {
    Color,
    Ink,
}

/// Before the switches of « Choix du projet » (`picker_*`): kept for an interface that only
/// knows it. It mirrors the switches (Haiku when on, else Ollama when on, else none); changed
/// alone, it changes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FallbackPicker {
    Off,
    /// A small local model served by Ollama.
    Ollama,
    /// Claude Haiku through `claude -p`.
    Haiku,
}

/// « Réglages ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsView {
    /// « Langue » : `fr`, `en` (`interface_languages`); `None` follows the system.
    #[uniffi(default = None)]
    pub language: Option<String>,
    /// « Monnaie » : `EUR`, `USD`… (`currency_menu`); `None` follows the system's country.
    #[uniffi(default = None)]
    pub currency: Option<String>,
    pub appearance: Appearance,
    pub notch_appearance: NotchAppearance,
    /// `#rrggbb`; `None` is the charter's orange (the first swatch).
    pub signal_color: Option<String>,
    /// « Couleur d'accent du Mac » (« du système » on Windows and Linux) : « Couleur » follows
    /// the system's accent (`set_system_accent_color`); `signal_color` waits aside. A gray
    /// accent (Graphite) keeps the orange signal and grays the accent only.
    #[uniffi(default = false)]
    pub follow_system_accent: bool,
    pub allow_button_style: AllowButtonStyle,
    /// « Verre » : the glass also on the content's blocks.
    #[uniffi(default = true)]
    pub glass_content: bool,
    pub notch_open_on_hover: bool,
    pub notch_hover_delay_ms: u32,
    /// The open notch closes by itself once nothing is left to answer, after this long.
    #[uniffi(default = true)]
    pub notch_close_after_answer: bool,
    #[uniffi(default = 1000)]
    pub notch_close_delay_ms: u32,
    /// A discreet sound when a request arrives.
    pub notch_sound: bool,
    /// Which one: one of `notch_sounds()`, « Tink » by default.
    #[uniffi(default = "Tink")]
    pub notch_sound_name: String,
    /// Requests shown in the open notch (1 to 5).
    pub notch_cards: u32,
    /// « Ramener l'éditeur quand une autorisation l'attend » : a permission Claude Code shows in
    /// the editor brings that editor's window to the front (`take_editor_raises`). Only the
    /// window: never an answer. Off by default.
    #[uniffi(default = false)]
    pub raise_editor_for_prompts: bool,
    /// Opens the command bar from any app, « ⌃⌥Space » by default; empty: none.
    pub global_shortcut: String,
    /// The editor new sessions open in (`EditorView.id`).
    pub editor: String,
    /// The editors chosen at setup; empty: every one found with the Claude Code extension.
    #[uniffi(default = [])]
    pub editors: Vec<String>,
    /// The first setup was gone through.
    #[uniffi(default = false)]
    pub setup_done: bool,
    /// Days answered requests are kept.
    pub history_days: u32,
    /// Applied by the app (login item).
    pub launch_at_login: bool,
    /// The app's icon in the Dock, even with its window closed.
    pub show_in_dock: bool,
    /// An icon in the menu bar with the pending count.
    pub show_in_menu_bar: bool,
    pub fallback_picker: FallbackPicker,
    /// The Ollama model, « llama3.2:3b » by default.
    pub ollama_model: String,
    /// « Vignettes en direct » : a picture of each Cursor window, every 2 s while Mirador's
    /// window is on screen (screen recording permission, asked when it is turned on).
    #[uniffi(default = false)]
    pub live_thumbnails: bool,
    /// « Message de suivi depuis Mirador » : fragile, off by default.
    #[uniffi(default = false)]
    pub follow_up_messages: bool,
    /// « Choix du projet », after the keywords, in this order: Apple's model (Mac only, run by
    /// the app: `pick_project`'s `apple_answer`).
    #[uniffi(default = false)]
    pub picker_apple: bool,
    /// Jev (TypeSafe), with a TypeSafe key saved (« Clés API »).
    #[uniffi(default = true)]
    pub picker_jev: bool,
    /// Claude Haiku: the API with an Anthropic key saved, `claude -p` otherwise.
    #[uniffi(default = true)]
    pub picker_haiku: bool,
    /// A local model served by Ollama (`ollama_model`).
    #[uniffi(default = false)]
    pub picker_ollama: bool,
    /// « Quotas demandés à Claude Code » : Claude Code started without a prompt now and then to
    /// read the plan's usage limits. On by default.
    #[uniffi(default = true)]
    pub usage_from_claude_code: bool,
    /// « Afficher les sessions Codex » (Réglages › Outils d'IA) : Codex's sessions listed
    /// beside Claude Code's, read only. On by default.
    #[uniffi(default = true)]
    pub show_codex_sessions: bool,
    /// « Automatique » (Réglages › Outils d'IA), tool by tool, by their ids: new versions of these
    /// are installed as soon as they are seen. None by default.
    #[uniffi(default = [])]
    pub auto_updated_tools: Vec<String>,
    /// « Compte par défaut » (Réglages › Clés API) : the account (`ApiKeyView::account`) whose key
    /// pays for the sessions started in Mirador; `None`, the default: the subscription.
    #[uniffi(default = None)]
    pub session_account: Option<String>,
    /// The models picked in OpenRouter's list.
    #[uniffi(default = [])]
    pub openrouter_models: Vec<OpenRouterModelView>,
    /// « Réponse proposée » : a short reply in the chat's field when Claude ends with « Fait / À
    /// valider / Suite » (Jev, then Claude Haiku; `reply_suggestion`). Off by default.
    #[uniffi(default = false)]
    pub suggest_replies: bool,
    /// « Masquer les workspaces au repos » : the sidebar lists only the workspaces with something
    /// waiting, at work or to review; the pinned ones and the one open stay. Off by default.
    #[uniffi(default = false)]
    pub sidebar_hide_idle: bool,
    /// « Dictée » : who turns the composer's dictation into text (Apple's on the Mac by
    /// default; ElevenLabs Scribe or Wispr Flow with their key).
    pub dictation_engine: DictationEngine,
    /// « Relecture par Haiku » : Claude Haiku corrects the dictated text, with an Anthropic key.
    /// On by default (it only runs once the key is saved).
    #[uniffi(default = true)]
    pub dictation_review: bool,
    /// « Mises à jour automatiques » : at launch then once a day, Sparkle looks for a new
    /// version, downloads it and offers it; without a click it installs when Mirador quits.
    #[uniffi(default = true)]
    pub check_for_updates: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Swatch {
    pub name: String,
    /// `#rrggbb`.
    pub hex: String,
}

/// The signal colors of a theme, as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SignalPalette {
    /// Fill: the dot, the counter, the Allow button.
    pub signal: String,
    /// Text and icons on `signal`.
    pub on_signal: String,
    /// Background of the « En attente » badge, halo of a waiting card.
    pub signal_soft: String,
    /// The signal as text.
    pub signal_text: String,
}

/// « Connecter Claude Code ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct IntegrationStatus {
    /// `~/.claude/settings.json`.
    pub settings_path: String,
    /// False when the file is not valid JSON: Mirador does not touch it.
    pub readable: bool,
    /// Some Mirador hook is there.
    pub installed: bool,
    /// Mirador's hooks are the ones for this `mirador-hook`, on every event.
    pub up_to_date: bool,
    /// Other notch apps hooked into Claude Code: « Claude Island »…
    pub other_apps: Vec<String>,
    /// Notification hooks Mirador's would replace (with the user's consent): their command.
    pub foreign_notifications: Vec<String>,
    /// One sentence: « Claude Code est connecté à Mirador. »…
    pub label: String,
}

/// A « Toujours autorisé » rule.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AllowRuleView {
    /// As Claude Code writes it: `Bash(npm test:*)`.
    pub rule: String,
    /// « tous les projets » or « ce projet ».
    pub scope_label: String,
    /// The workspace's name, for a project rule.
    pub project: Option<String>,
    /// The file that holds it, to give back to `remove_allow_rule`.
    pub file: String,
}

/// Where « Ajouter des règles » can write.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleTargetView {
    /// « Tous les projets », or the workspace's name.
    pub title: String,
    /// To give back to `draft_allow_rules` and `add_allow_rules`.
    pub file: String,
    /// The same, for the eye: `~/.claude/settings.json`.
    pub file_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RuleDraftState {
    New,
    /// Already allowed, here or for every project.
    Present,
    /// Claude Code would ignore it: not written.
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleDraftLine {
    /// The rule as it will be written; the line as typed when invalid.
    pub rule: String,
    pub state: RuleDraftState,
    /// Why it is invalid, where it is already, or how far it opens.
    pub note: Option<String>,
}

/// What a typed or pasted text would add.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RuleDraftView {
    pub rules: Vec<RuleDraftLine>,
    /// How many of them show at first, the others behind « Afficher les … autres règles ».
    pub shown: u32,
    /// How many « Ajouter » writes.
    pub new_count: u32,
    /// « Ajouter 3 règles »; « Ajouter » when there is none.
    pub add_label: String,
    /// About the whole text: the lists of a settings file that are left out.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AddedRulesView {
    /// « 3 règles ajoutées · Portail client »; `None` when there was nothing to write.
    pub message: Option<String>,
    /// The lines not written, to correct: one per line; empty when there is none.
    pub left: String,
}

fn rule_target(title: String, file: &Path) -> RuleTargetView {
    let file = file.to_string_lossy().into_owned();
    RuleTargetView {
        title,
        file_label: present::tilde(&file),
        file,
    }
}

/// Past this many rules, the forms fold the rest.
const DRAFT_ROWS: usize = 12;

fn rule_draft_view(draft: allow_rules::Draft) -> RuleDraftView {
    let new_count = draft.new_rules().len();
    let mut rules = draft.rules;
    if rules.len() > DRAFT_ROWS {
        // What has to be corrected is never in the folded part.
        rules.sort_by_key(|r| r.state != allow_rules::DraftState::Invalid);
    }
    RuleDraftView {
        shown: rules.len().min(DRAFT_ROWS) as u32,
        rules: rules
            .into_iter()
            .map(|r| RuleDraftLine {
                rule: r.rule,
                state: match r.state {
                    allow_rules::DraftState::New => RuleDraftState::New,
                    allow_rules::DraftState::Present => RuleDraftState::Present,
                    allow_rules::DraftState::Invalid => RuleDraftState::Invalid,
                },
                note: r.note,
            })
            .collect(),
        new_count: new_count as u32,
        add_label: if new_count == 0 {
            tr!("Ajouter").to_string()
        } else {
            trn!(new_count, "Ajouter {0} règle", "Ajouter {0} règles")
        },
        note: draft.note,
    }
}

fn settings_view(s: AppSettings) -> SettingsView {
    SettingsView {
        language: i18n::choice_code(s.language),
        currency: s.currency,
        appearance: match s.appearance {
            settings::Appearance::Auto => Appearance::Auto,
            settings::Appearance::Light => Appearance::Light,
            settings::Appearance::Dark => Appearance::Dark,
        },
        notch_appearance: match s.notch_appearance {
            settings::NotchAppearance::Dark => NotchAppearance::Dark,
            settings::NotchAppearance::Light => NotchAppearance::Light,
            settings::NotchAppearance::App => NotchAppearance::App,
        },
        signal_color: s.signal_color,
        follow_system_accent: s.follow_system_accent,
        allow_button_style: match s.allow_button {
            settings::AllowButtonStyle::Color => AllowButtonStyle::Color,
            settings::AllowButtonStyle::Ink => AllowButtonStyle::Ink,
        },
        glass_content: s.glass_content,
        notch_open_on_hover: s.notch_open_on_hover,
        notch_hover_delay_ms: s.notch_hover_delay_ms,
        notch_close_after_answer: s.notch_close_after_answer,
        notch_close_delay_ms: s.notch_close_delay_ms,
        notch_sound: s.notch_sound,
        notch_sound_name: s.notch_sound_name,
        notch_cards: s.notch_cards,
        raise_editor_for_prompts: s.raise_editor_for_prompts,
        global_shortcut: s.global_shortcut,
        editor: s.editor,
        editors: s.editors,
        setup_done: s.setup_done,
        history_days: s.history_days,
        launch_at_login: s.launch_at_login,
        show_in_dock: s.show_in_dock,
        show_in_menu_bar: s.show_in_menu_bar,
        fallback_picker: match s.fallback_picker {
            picker::FallbackPicker::Off => FallbackPicker::Off,
            picker::FallbackPicker::Ollama => FallbackPicker::Ollama,
            picker::FallbackPicker::Haiku => FallbackPicker::Haiku,
        },
        ollama_model: s.ollama_model,
        live_thumbnails: s.live_thumbnails,
        follow_up_messages: s.follow_up_messages,
        picker_apple: s.picker_apple,
        picker_jev: s.picker_jev,
        picker_haiku: s.picker_haiku,
        picker_ollama: s.picker_ollama,
        usage_from_claude_code: s.usage_from_claude_code,
        show_codex_sessions: s.show_codex_sessions,
        auto_updated_tools: s.auto_updated_tools,
        session_account: s.session_account,
        openrouter_models: s.openrouter_models.into_iter().map(Into::into).collect(),
        suggest_replies: s.suggest_replies,
        sidebar_hide_idle: s.sidebar_hide_idle,
        dictation_engine: dictation::engine_view(s.dictation_engine),
        dictation_review: s.dictation_review,
        check_for_updates: s.check_for_updates,
    }
}

fn app_settings(v: SettingsView) -> AppSettings {
    AppSettings {
        language: i18n::choice(v.language.as_deref()),
        currency: v.currency,
        appearance: match v.appearance {
            Appearance::Auto => settings::Appearance::Auto,
            Appearance::Light => settings::Appearance::Light,
            Appearance::Dark => settings::Appearance::Dark,
        },
        notch_appearance: match v.notch_appearance {
            NotchAppearance::Dark => settings::NotchAppearance::Dark,
            NotchAppearance::Light => settings::NotchAppearance::Light,
            NotchAppearance::App => settings::NotchAppearance::App,
        },
        signal_color: v.signal_color,
        follow_system_accent: v.follow_system_accent,
        allow_button: match v.allow_button_style {
            AllowButtonStyle::Color => settings::AllowButtonStyle::Color,
            AllowButtonStyle::Ink => settings::AllowButtonStyle::Ink,
        },
        glass_content: v.glass_content,
        notch_open_on_hover: v.notch_open_on_hover,
        notch_hover_delay_ms: v.notch_hover_delay_ms,
        notch_close_after_answer: v.notch_close_after_answer,
        notch_close_delay_ms: v.notch_close_delay_ms,
        notch_sound: v.notch_sound,
        notch_sound_name: v.notch_sound_name,
        notch_cards: v.notch_cards,
        raise_editor_for_prompts: v.raise_editor_for_prompts,
        global_shortcut: v.global_shortcut,
        editor: v.editor,
        editors: v.editors,
        setup_done: v.setup_done,
        history_days: v.history_days,
        launch_at_login: v.launch_at_login,
        show_in_dock: v.show_in_dock,
        show_in_menu_bar: v.show_in_menu_bar,
        fallback_picker: match v.fallback_picker {
            FallbackPicker::Off => picker::FallbackPicker::Off,
            FallbackPicker::Ollama => picker::FallbackPicker::Ollama,
            FallbackPicker::Haiku => picker::FallbackPicker::Haiku,
        },
        ollama_model: v.ollama_model,
        live_thumbnails: v.live_thumbnails,
        follow_up_messages: v.follow_up_messages,
        picker_apple: v.picker_apple,
        picker_jev: v.picker_jev,
        picker_haiku: v.picker_haiku,
        picker_ollama: v.picker_ollama,
        usage_from_claude_code: v.usage_from_claude_code,
        show_codex_sessions: v.show_codex_sessions,
        auto_updated_tools: v.auto_updated_tools,
        session_account: v.session_account,
        openrouter_models: v.openrouter_models.into_iter().map(Into::into).collect(),
        suggest_replies: v.suggest_replies,
        sidebar_hide_idle: v.sidebar_hide_idle,
        dictation_engine: dictation::engine(v.dictation_engine),
        dictation_review: v.dictation_review,
        check_for_updates: v.check_for_updates,
    }
}

fn signal_palette_view(p: palette::SignalPalette) -> SignalPalette {
    SignalPalette {
        signal: p.signal,
        on_signal: p.on_signal,
        signal_soft: p.signal_soft,
        signal_text: p.signal_text,
    }
}

fn integration_view(
    path: &Path,
    status: std::io::Result<integration::IntegrationStatus>,
) -> IntegrationStatus {
    let settings_path = present::tilde(&path.to_string_lossy());
    match status {
        Ok(status) => IntegrationStatus {
            label: status.label(),
            settings_path,
            readable: true,
            installed: status.installed,
            up_to_date: status.up_to_date,
            other_apps: status.other_apps,
            foreign_notifications: status.foreign_notifications,
        },
        Err(error) => IntegrationStatus {
            label: settings_file_error(path, error).to_string(),
            settings_path,
            readable: false,
            installed: false,
            up_to_date: false,
            other_apps: Vec::new(),
            foreign_notifications: Vec::new(),
        },
    }
}

fn allow_rule_view(rule: allow_rules::AllowRule) -> AllowRuleView {
    AllowRuleView {
        scope_label: rule.scope.label().to_string(),
        rule: rule.rule,
        project: rule.project,
        file: rule.file.to_string_lossy().into_owned(),
    }
}

/// A Claude Code settings file that could not be read or written, in words.
fn settings_file_error(path: &Path, error: std::io::Error) -> CoreError {
    let file = present::tilde(&path.to_string_lossy());
    match error.kind() {
        std::io::ErrorKind::InvalidData => failed(tr!(
            "{0} n'est pas un JSON valide : Mirador n'y touche pas. À corriger avant de réessayer.",
            file
        )),
        _ => failed(tr!("Impossible de modifier {0} : {1}", file, error)),
    }
}

fn view(snapshot: Snapshot) -> CoreSnapshot {
    let pending = waiting_views(&snapshot, |_| true);
    let sessions: Vec<SessionView> = snapshot
        .sessions
        .iter()
        .map(|s| session_view(&snapshot, s))
        .collect();
    let running_count = sessions
        .iter()
        .filter(|s| s.state == SessionState::Running)
        .count() as u32;
    CoreSnapshot {
        pending_label: present::pending_count(snapshot.waiting_count()),
        pending,
        sessions,
        running_count,
    }
}

impl MiradorCore {
    /// Each session's tokens, as the core last read them.
    fn fill_tokens(&self, sessions: &mut [SessionView]) {
        let tokens = self.handle.session_tokens();
        let accounts = self.handle.session_accounts();
        for session in sessions {
            session.tokens = tokens
                .get(&session.session_id)
                .filter(|t| t.used.answers > 0)
                .map(|t| tokens_view(t, accounts.get(&session.session_id)));
        }
    }
}

pub(crate) fn tokens_view(
    tokens: &mirador_core::transcript::tokens::SessionTokens,
    account: Option<&mirador_core::session_accounts::SessionAccount>,
) -> SessionTokensView {
    SessionTokensView {
        total: tokens.used.total(),
        total_label: tokens.total_label(),
        context: tokens.context,
        context_label: tokens.context_label(),
        detail: tokens.detail(),
        cost_label: tokens.cost_label(),
        cost_lines: tokens
            .cost_lines()
            .into_iter()
            .map(|l| TokenCostLineView {
                label: l.label,
                amount: l.amount,
                cost: l.cost,
            })
            .collect(),
        cost_title: match account {
            Some(_) => tr!("Coût estimé"),
            None => tr!("Équivalent API"),
        }
        .to_string(),
        cost_note: match account {
            Some(account) => tokens.billed_note(account.provider_name()),
            None => tokens.cost_note(),
        },
        total_short: tokens.total_short(),
        context_short: tokens.context_short(),
        cost_short: tokens.cost_short(),
        model: tokens.main_model(),
    }
}

fn session_view(snapshot: &Snapshot, session: &Session) -> SessionView {
    let workspace = snapshot.workspace(session.workspace_id);
    SessionView {
        session_id: session.session_id.clone(),
        workspace_id: workspace.map(|w| w.id),
        // « Projet · session ».
        label: present::session_label(
            Some(present::project_name(snapshot, session)),
            session.title.as_deref(),
        ),
        state: state(session.state),
        state_label: session.state.label().to_string(),
        summary: session.summary.clone(),
        last_activity_at: session.last_activity_at,
        in_editor: session.entrypoint.as_deref() == Some("claude-vscode"),
        folder: present::tilde(&session.cwd.to_string_lossy()),
        tokens: None,
        host_name: None,
        opens_in: String::new(),
        opens_in_bundle_identifier: None,
        callsign: session_callsign(snapshot, Some(session)),
        started_at: session.started_at,
        one_off: snapshot.is_one_off(session),
        hosted: false,
        title: session_names::shown_title(session),
        mode: session.mode.map(Into::into),
        mode_label: mode_label(session.mode),
        pinned: snapshot.is_pinned(&session.session_id),
        bookmarked: snapshot.is_bookmarked(&session.session_id),
        agent_label: agent_label(session.agent),
        read_only: session.agent.is_read_only(),
        in_copy: mirador_core::isolation::is_in_copies(&session.cwd),
    }
}

/// The label of a session of another tool than Claude Code.
pub(crate) fn agent_label(agent: AgentKind) -> Option<String> {
    (agent != AgentKind::ClaudeCode).then(|| agent.name().to_string())
}

/// The callsign of a session's workspace (« COO·TOURNÉES »); for a session no workspace covers,
/// its folder's name.
pub(crate) fn session_callsign(snapshot: &Snapshot, session: Option<&Session>) -> String {
    if let Some(workspace) = session.and_then(|s| snapshot.workspace(s.workspace_id)) {
        return present::callsign(&workspace.name, workspace.client.as_deref());
    }
    let folder = session
        .and_then(|s| s.cwd.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    present::callsign(&folder, None)
}

/// The workspace of a session's requests and screens.
fn request_workspace_of(snapshot: &Snapshot, session_id: &str) -> Option<i64> {
    snapshot.session(session_id).and_then(|s| s.workspace_id)
}

/// What waits for the user, in one queue most recent first: the requests and the terminals'
/// screens, of the sessions `keep` takes.
fn waiting_views(snapshot: &Snapshot, keep: impl Fn(&str) -> bool) -> Vec<RequestView> {
    let requests = snapshot
        .pending
        .iter()
        .filter(|r| keep(&r.session_id))
        .map(|r| (r.received_at, request_view(snapshot, r)));
    let screens = snapshot
        .terminal_dialogs
        .iter()
        .filter(|d| keep(&d.session_id))
        .map(|d| (d.since, hosted::terminal_request_view(snapshot, d)));
    let mut queue: Vec<(i64, RequestView)> = requests.chain(screens).collect();
    // Stable: the requests keep the base's order among themselves.
    queue.sort_by_key(|(at, _)| Reverse(*at));
    queue.into_iter().map(|(_, view)| view).collect()
}

/// The cards of « Vue d'ensemble ». `read_status` reads a folder's `STATUS.md`; it is only
/// called for the first folder of the workspaces shown (suggested or validated).
fn workspace_views(
    snapshot: &Snapshot,
    read_status: impl Fn(&Path) -> Option<ProjectStatus>,
) -> Vec<WorkspaceView> {
    sorted_workspace_views(
        snapshot,
        snapshot
            .workspaces
            .iter()
            .filter(|w| w.status != model::WorkspaceStatus::Ignored),
        read_status,
    )
}

/// Every workspace of the registry (`all`, ignored ones included), sessions and requests read
/// in the snapshot, in the order of `workspace_views`.
fn all_workspace_views(
    snapshot: &Snapshot,
    all: &[Workspace],
    read_status: impl Fn(&Path) -> Option<ProjectStatus>,
) -> Vec<WorkspaceView> {
    sorted_workspace_views(snapshot, all.iter(), read_status)
}

/// What waits for an answer first, then the pinned workspaces, then by the user's last message
/// (`present::session_order`: Claude's activity does not move them), then by name.
fn sorted_workspace_views<'a>(
    snapshot: &Snapshot,
    workspaces: impl Iterator<Item = &'a Workspace>,
    read_status: impl Fn(&Path) -> Option<ProjectStatus>,
) -> Vec<WorkspaceView> {
    // (doesn't wait, not pinned), the user's last message, name: smallest first.
    type Rank = ((bool, bool), Reverse<Option<i64>>, String);
    let mut cards: Vec<(Rank, bool, Option<i64>, WorkspaceView)> = workspaces
        .map(|w| {
            let sessions: Vec<&Session> = snapshot
                .sessions
                .iter()
                .filter(|s| s.workspace_id == Some(w.id))
                .collect();
            let workspace_state = present::workspace_state(&sessions);
            // The user's last message, or its last opening when later (by the user too, seen
            // in an editor window): a workspace just closed stays among the recent ones.
            let last_prompt = present::last_prompt_of(&sessions).max(w.last_opened_at);
            let waits = workspace_state == model::SessionState::Waiting;
            let view = workspace_view(snapshot, w, &sessions, workspace_state, &read_status);
            (
                (
                    (!waits, !w.pinned),
                    Reverse(last_prompt),
                    w.name.to_lowercase(),
                ),
                waits,
                last_prompt,
                view,
            )
        })
        .collect();
    cards.sort_by(|a, b| a.0.cmp(&b.0));
    let order = {
        let items: Vec<_> = cards
            .iter()
            .map(|(_, waits, last_prompt, v)| {
                (*waits, *last_prompt, v.name.as_str(), v.client.as_deref())
            })
            .collect();
        present::sidebar_order(&items)
    };
    let mut views: Vec<WorkspaceView> = cards.into_iter().map(|card| card.3).collect();
    for (rank, index) in order.into_iter().enumerate() {
        views[index].sidebar_rank = rank as u32;
    }
    views
}

fn workspace_view(
    snapshot: &Snapshot,
    workspace: &Workspace,
    sessions: &[&Session],
    workspace_state: model::SessionState,
    read_status: impl Fn(&Path) -> Option<ProjectStatus>,
) -> WorkspaceView {
    let in_workspace =
        |session_id: &str| request_workspace_of(snapshot, session_id) == Some(workspace.id);
    let waiting_count = (snapshot
        .pending
        .iter()
        .filter(|r| in_workspace(&r.session_id))
        .count()
        + snapshot
            .terminal_dialogs
            .iter()
            .filter(|d| in_workspace(&d.session_id))
            .count()) as u32;
    let running_count = sessions
        .iter()
        .filter(|s| s.ended_at.is_none() && s.state == model::SessionState::Running)
        .count() as u32;
    // Each folder's STATUS.md, the newest first, each task with its session (task_progress.rs).
    let statuses = task_progress::workspace_statuses(snapshot, &workspace.folders, &read_status);
    WorkspaceView {
        id: workspace.id,
        name: workspace.name.clone(),
        client: workspace.client.clone(),
        callsign: mirador_core::present::callsign(&workspace.name, workspace.client.as_deref()),
        repos_label: present::repos_label(workspace),
        folders_label: present::folder_names(workspace).join(" · "),
        sidebar_rank: 0,
        folders: workspace
            .folders
            .iter()
            .map(|f| present::tilde(&f.to_string_lossy()))
            .collect(),
        status: workspace_status(workspace.status),
        status_label: present::workspace_status_label(workspace.status).to_string(),
        pinned: workspace.pinned,
        tags: workspace.tags.clone(),
        state: state(workspace_state),
        state_label: workspace_state.label().to_string(),
        waiting_count,
        running_count,
        last_line: present::workspace_last_line(sessions),
        last_opened_at: workspace.last_opened_at,
        activity_label: sessions
            .iter()
            .map(|s| s.last_activity_at)
            .max()
            .max(workspace.last_opened_at)
            .filter(|at| *at > 0)
            .map_or_else(
                || "—".to_string(),
                |at| present::day_or_clock(mirador_core::util::now_ms(), at),
            ),
        editor_name: String::new(),
        editor_id: String::new(),
        editor_bundle_identifier: None,
        launch_editor_name: String::new(),
        folder_statuses: statuses.folders,
        task_progress: statuses.task,
        other_tasks_label: statuses.others_label,
        other_task_count: statuses.other_count,
        tasks_in_progress: statuses.tasks,
        project_status: workspace.folders.first().and_then(|folder| {
            read_status(folder)
                .map(|status| task_progress::project_status_view(snapshot, folder, status, None))
        }),
    }
}

fn workspace_request_views(snapshot: &Snapshot, workspace_id: i64) -> Vec<RequestView> {
    waiting_views(snapshot, |session_id| {
        request_workspace_of(snapshot, session_id) == Some(workspace_id)
    })
}

fn workspace_session_views(snapshot: &Snapshot, workspace_id: i64) -> Vec<SessionView> {
    snapshot
        .sessions
        .iter()
        .filter(|s| s.workspace_id == Some(workspace_id))
        .map(|s| session_view(snapshot, s))
        .collect()
}

/// « Accès complet », « Auto »; empty until Claude Code tells the mode.
fn mode_label(mode: Option<model::PermissionMode>) -> String {
    mode.map(|mode| mode.label().to_string())
        .unwrap_or_default()
}

fn request_view(snapshot: &Snapshot, request: &Request) -> RequestView {
    let words = present::request_words(request);
    let session = snapshot.session(&request.session_id);
    let workspace = session.and_then(|s| snapshot.workspace(s.workspace_id));
    let project = session.map(|s| present::project_name(snapshot, s));
    let title = session
        .and_then(|s| s.title.as_deref())
        .filter(|t| !t.is_empty());
    RequestView {
        id: request.id,
        kind: match request.kind {
            model::RequestKind::Permission => RequestKind::Permission,
            model::RequestKind::Question => RequestKind::Question,
            model::RequestKind::Notice => RequestKind::Notice,
        },
        label: present::session_label(project, title),
        workspace_id: workspace.map(|w| w.id),
        project: project.unwrap_or(present::unsorted()).to_string(),
        session: title.map(str::to_string),
        sentence: words.sentence,
        detail: words.detail,
        questions: answer::questions(&request.tool_input)
            .into_iter()
            .map(|q| QuestionView {
                options: q.labels(),
                details: q
                    .options
                    .into_iter()
                    .map(|o| QuestionOptionView {
                        label: o.label,
                        description: o.description,
                        preview: o.preview,
                    })
                    .collect(),
                question: q.question,
                header: q.header,
                multi_select: q.multi_select,
            })
            .collect(),
        rules: request
            .suggestions
            .iter()
            .map(present::rule_label)
            .collect(),
        from_subagent: request.agent_id.is_some(),
        received_at: request.received_at,
        opens_in: String::new(),
        session_id: request.session_id.clone(),
        tool: request.tool_name.clone().filter(|t| !t.is_empty()),
        callsign: session_callsign(snapshot, session),
        hosted: false,
        // The app is filled in with the hosts (`fill_request_hosts`).
        editor_prompt: request.in_editor.then(|| present::editor_prompt_label("")),
        terminal: None,
        full_access: session.and_then(|s| s.mode) == Some(model::PermissionMode::FullAccess),
    }
}

fn state(state: model::SessionState) -> SessionState {
    match state {
        model::SessionState::Running => SessionState::Running,
        model::SessionState::Waiting => SessionState::Waiting,
        model::SessionState::Review => SessionState::Review,
        model::SessionState::Idle => SessionState::Idle,
        model::SessionState::Error => SessionState::Error,
    }
}

fn core_state(state: SessionState) -> model::SessionState {
    match state {
        SessionState::Running => model::SessionState::Running,
        SessionState::Waiting => model::SessionState::Waiting,
        SessionState::Review => model::SessionState::Review,
        SessionState::Idle => model::SessionState::Idle,
        SessionState::Error => model::SessionState::Error,
    }
}

fn workspace_status(status: model::WorkspaceStatus) -> WorkspaceStatus {
    match status {
        model::WorkspaceStatus::Suggested => WorkspaceStatus::Suggested,
        model::WorkspaceStatus::Validated => WorkspaceStatus::Validated,
        model::WorkspaceStatus::Ignored => WorkspaceStatus::Ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirador_core::model::RequestStatus;
    use std::path::PathBuf;

    fn workspace(id: i64, name: &str, folder: &str, last_opened_at: Option<i64>) -> Workspace {
        Workspace {
            id,
            key: folder.into(),
            name: name.into(),
            client: Some("ACME".into()),
            folders: vec![PathBuf::from(folder)],
            code_workspace: None,
            keywords: vec![],
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at,
            status: model::WorkspaceStatus::Validated,
            sources: vec![],
            pinned: false,
            tags: Vec::new(),
        }
    }

    fn session(
        id: &str,
        workspace_id: Option<i64>,
        state: model::SessionState,
        at: i64,
    ) -> Session {
        Session {
            session_id: id.into(),
            workspace_id,
            title: Some(format!("Tâche {id}")),
            state,
            cwd: PathBuf::from("/code"),
            transcript_path: None,
            entrypoint: Some("claude-vscode".into()),
            started_at: 0,
            last_activity_at: at,
            summary: None,
            ended_at: None,
            last_prompt_at: Some(at),
            agent: Default::default(),
            mode: None,
        }
    }

    fn pending(id: i64, session_id: &str) -> Request {
        Request {
            id,
            session_id: session_id.into(),
            agent_id: None,
            kind: model::RequestKind::Permission,
            tool_name: Some("Bash".into()),
            tool_input: Default::default(),
            suggestions: vec![],
            text: "npm test".into(),
            received_at: 100 - id,
            status: RequestStatus::Pending,
            answer: None,
            answered_at: None,
            channel: None,
            in_editor: false,
        }
    }

    fn sample() -> Snapshot {
        let home = mirador_core::paths::home();
        let mut suggested = workspace(5, "neuf", "/code/neuf", None);
        suggested.status = model::WorkspaceStatus::Suggested;
        let mut ignored = workspace(6, "ignoré", "/code/ignore", Some(99));
        ignored.status = model::WorkspaceStatus::Ignored;
        let ended = Session {
            ended_at: Some(50),
            ..session("e", Some(4), model::SessionState::Waiting, 50)
        };
        Snapshot {
            workspaces: vec![
                workspace(1, "calme", "/code/calme", Some(10)),
                workspace(
                    2,
                    "portail",
                    &home.join("Code/portail").to_string_lossy(),
                    None,
                ),
                workspace(3, "studio", "/code/studio", None),
                workspace(4, "zen", "/code/zen", Some(40)),
                suggested,
                ignored,
            ],
            sessions: vec![
                session("a", Some(2), model::SessionState::Waiting, 30),
                session("b", Some(2), model::SessionState::Running, 20),
                session("c", Some(3), model::SessionState::Running, 25),
                session("d", Some(3), model::SessionState::Review, 26),
                ended,
                session("u", None, model::SessionState::Waiting, 60),
            ],
            pending: vec![pending(1, "a"), pending(2, "a"), pending(3, "u")],
            terminal_dialogs: Vec::new(),
            one_off: Default::default(),
            pinned: Default::default(),
            bookmarked: Default::default(),
            task_owners: Vec::new(),
        }
    }

    /// A path under the home folder as the app shows it: with `\` under Windows.
    fn shown_path(unix: &str) -> String {
        if cfg!(windows) {
            unix.replace('/', "\\")
        } else {
            unix.to_string()
        }
    }

    #[test]
    fn builds_workspace_cards() {
        let snapshot = sample();
        let read = |folder: &Path| {
            (folder == Path::new("/code/studio")).then(|| ProjectStatus {
                next: vec!["Étape 5".into()],
                updated_at: Some(7),
                ..ProjectStatus::default()
            })
        };
        let views = workspace_views(&snapshot, read);
        let names: Vec<&str> = views.iter().map(|v| v.name.as_str()).collect();
        // Waiting, then by the user's last message (else the last opening), the ignored one
        // left out: « zen » (its ended session, 50) before « studio » (26) though it rests.
        assert_eq!(names, ["portail", "zen", "studio", "calme", "neuf"]);

        let portail = &views[0];
        assert_eq!(portail.status_label, "Validé");
        assert_eq!(portail.state, SessionState::Waiting);
        assert_eq!(portail.state_label, "En attente");
        assert_eq!(portail.waiting_count, 2);
        assert_eq!(portail.running_count, 1);
        assert_eq!(portail.repos_label, "ACME · portail");
        assert_eq!(portail.folders, [shown_path("~/Code/portail")]);
        assert_eq!(portail.last_line, "Tâche a");
        assert_eq!(portail.project_status, None);

        let studio = &views[2];
        assert_eq!(studio.state, SessionState::Running);
        assert_eq!(studio.waiting_count, 0);
        assert_eq!(studio.last_line, "Tâche d");
        assert_eq!(
            studio.project_status,
            Some(ProjectStatusView {
                done: vec![],
                to_validate: vec![],
                next: vec!["Étape 5".into()],
                blockers: vec![],
                updated_at: Some(7),
                tasks: vec![],
            })
        );

        // Its only session ended: at rest, nothing open.
        let zen = &views[1];
        assert_eq!(zen.state, SessionState::Idle);
        assert_eq!(zen.state_label, "Au repos");
        assert_eq!(zen.waiting_count, 0);
        assert_eq!(zen.last_line, "Aucune session ouverte.");

        assert_eq!(views[4].status, WorkspaceStatus::Suggested);
        assert_eq!(views[4].status_label, "Suggéré");
        assert_eq!(views[4].folders, ["/code/neuf"]);
    }

    #[test]
    fn a_workspace_reads_the_status_of_each_folder() {
        let mut snapshot = sample();
        snapshot.workspaces[2].folders = ["/code/studio", "/code/studio/api", "/code/docs"]
            .into_iter()
            .map(PathBuf::from)
            .collect();
        let read = |folder: &Path| {
            let text = match folder.to_str()? {
                "/code/studio" => {
                    "## En cours : Export\n- [x] CSV\n- [ ] PDF\n## À valider\n- PR #3\n"
                }
                "/code/studio/api" => "## En cours : Scopes\n- [ ] OIDC\n",
                _ => return None,
            };
            let updated_at = if folder.ends_with("api") { 20 } else { 10 };
            Some(ProjectStatus {
                updated_at: Some(updated_at),
                ..mirador_core::project_status::parse_project_status(text)
            })
        };
        let views = workspace_views(&snapshot, read);
        let studio = views.iter().find(|v| v.name == "studio").unwrap();
        let names: Vec<&str> = studio
            .folder_statuses
            .iter()
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(names, ["api", "studio"]);
        assert_eq!(studio.folder_statuses[1].counts_label, "1 à valider");
        // The first folder's, as before.
        assert_eq!(
            studio.project_status.as_ref().map(|s| s.to_validate.len()),
            Some(1)
        );
        let task = studio.task_progress.as_ref().unwrap();
        assert_eq!(task.title, "Scopes");
        assert_eq!(task.summary_label, "api · Scopes · 0 étape faite sur 1");
        assert_eq!(
            studio.other_tasks_label.as_deref(),
            Some("+ 1 autre tâche en cours")
        );

        assert_eq!(studio.other_task_count, 1);
        // The bubble lists them all, the newest first.
        let titles: Vec<&str> = studio
            .tasks_in_progress
            .iter()
            .map(|t| t.title.as_str())
            .collect();
        assert_eq!(titles.len(), 2);
        assert_eq!(titles[0], "Scopes");

        // The chat, no section known to be a session's: its folder's only one; elsewhere,
        // two candidates, none.
        let tasks_in = |cwd: &str| -> Vec<String> {
            task_progress::tasks_for_session(studio.clone(), "x".into(), cwd.into())
                .into_iter()
                .map(|t| t.title)
                .collect()
        };
        assert_eq!(tasks_in("/code/studio/web"), ["Export"]);
        assert_eq!(tasks_in("/code/studio/api/src"), ["Scopes"]);
        assert!(tasks_in("/code/docs").is_empty());
        assert!(tasks_in("/elsewhere").is_empty());

        // « Scopes » written by session « d »: its chat shows it, wherever it works; the
        // others no longer can take it.
        snapshot.task_owners = vec![mirador_core::task_owners::TaskOwner {
            file: PathBuf::from("/code/studio/api/STATUS.md"),
            title: "Scopes".into(),
            session_id: "d".into(),
            updated_at: 30,
        }];
        let views = workspace_views(&snapshot, read);
        let studio = views.iter().find(|v| v.name == "studio").unwrap();
        let api = &studio.folder_statuses[0].status.tasks[0];
        assert_eq!(api.session_id.as_deref(), Some("d"));
        assert_eq!(api.session_name.as_deref(), Some("Tâche d"));
        let shown = |session: &str, cwd: &str| -> Vec<String> {
            task_progress::tasks_for_session(studio.clone(), session.into(), cwd.into())
                .into_iter()
                .map(|t| t.title)
                .collect()
        };
        assert_eq!(shown("d", "/code/docs"), ["Scopes"]);
        // Another session never gets « Scopes », even in its folder: « Export », nobody's, is
        // now the workspace's only one free.
        assert_eq!(shown("x", "/code/studio/api"), ["Export"]);
        assert_eq!(shown("x", "/code/docs"), ["Export"]);

        // Without any STATUS.md, nothing.
        let calme = views.iter().find(|v| v.name == "calme").unwrap();
        assert!(calme.folder_statuses.is_empty());
        assert!(
            task_progress::tasks_for_session(calme.clone(), "x".into(), "/code/calme".into())
                .is_empty()
        );
    }

    #[test]
    fn pinned_workspaces_come_right_after_what_waits() {
        let mut snapshot = sample();
        // « calme », idle, pinned: before « zen » and « studio », but after « portail », waiting.
        snapshot.workspaces[0].pinned = true;
        let views = workspace_views(&snapshot, |_| None);
        let names: Vec<&str> = views.iter().map(|v| v.name.as_str()).collect();
        assert_eq!(names, ["portail", "calme", "zen", "studio", "neuf"]);
        assert!(views[1].pinned);
        assert!(!views[0].pinned);
    }

    #[test]
    fn all_workspaces_include_the_ignored_ones() {
        let snapshot = sample();
        let all = all_workspace_views(&snapshot, &snapshot.workspaces, |_| None);
        let names: Vec<&str> = all.iter().map(|v| v.name.as_str()).collect();
        // Same order as the cards; the ignored one, opened last at 99, comes right after what waits.
        assert_eq!(
            names,
            ["portail", "ignoré", "zen", "studio", "calme", "neuf"]
        );
        let ignored = &all[1];
        assert_eq!(ignored.id, 6);
        assert_eq!(ignored.status, WorkspaceStatus::Ignored);
        assert_eq!(ignored.status_label, "Masqué");
        assert_eq!(ignored.state_label, "Au repos");
    }

    #[test]
    fn lists_a_workspace_requests_and_sessions() {
        let snapshot = sample();
        let requests = workspace_request_views(&snapshot, 2);
        assert_eq!(requests.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(requests[0].label, "portail · Tâche a");
        assert_eq!(requests[0].workspace_id, Some(2));
        assert_eq!(requests[0].project, "portail");
        assert_eq!(requests[0].session.as_deref(), Some("Tâche a"));
        assert_eq!(requests[0].sentence, "Claude veut lancer une commande.");
        assert!(workspace_request_views(&snapshot, 3).is_empty());

        let sessions = workspace_session_views(&snapshot, 3);
        assert_eq!(
            sessions
                .iter()
                .map(|s| s.session_id.as_str())
                .collect::<Vec<_>>(),
            ["c", "d"]
        );
        assert_eq!(sessions[1].state_label, "À relire");
        assert_eq!(sessions[1].workspace_id, Some(3));
        assert!(sessions[0].in_editor);
        assert!(workspace_session_views(&snapshot, 42).is_empty());
    }

    #[test]
    fn settings_cross_the_bridge_unchanged() {
        let core = AppSettings {
            language: Some(mirador_core::i18n::Language::En),
            currency: Some("EUR".into()),
            appearance: settings::Appearance::Dark,
            notch_appearance: settings::NotchAppearance::Light,
            signal_color: Some("#3f9a5c".into()),
            follow_system_accent: true,
            allow_button: settings::AllowButtonStyle::Ink,
            editor: "vscode".into(),
            editors: vec!["vscode".into(), "kiro".into()],
            setup_done: true,
            picker_apple: true,
            picker_haiku: false,
            picker_ollama: true,
            notch_cards: 5,
            raise_editor_for_prompts: true,
            notch_sound_name: "Glass".into(),
            sidebar_hide_idle: true,
            auto_updated_tools: vec!["cursor-agent".into(), "codex".into()],
            session_account: Some("openrouter".into()),
            openrouter_models: vec![
                mirador_core::session_accounts::openrouter::OpenRouterModel {
                    id: "x-ai/grok-4.7".into(),
                    name: "Grok 4.7".into(),
                    context: 500_000,
                },
            ],
            suggest_replies: true,
            dictation_engine: mirador_core::dictation::Engine::WisprFlow,
            dictation_review: false,
            check_for_updates: false,
            ..AppSettings::default()
        }
        .sanitized();
        let view = settings_view(core.clone());
        assert_eq!(view.language.as_deref(), Some("en"));
        assert_eq!(view.currency.as_deref(), Some("EUR"));
        assert_eq!(view.notch_appearance, NotchAppearance::Light);
        assert_eq!(view.notch_sound_name, "Glass");
        assert!(view.raise_editor_for_prompts);
        assert!(view.sidebar_hide_idle);
        assert_eq!(view.auto_updated_tools, ["cursor-agent", "codex"]);
        assert_eq!(view.session_account.as_deref(), Some("openrouter"));
        assert_eq!(view.openrouter_models[0].id, "x-ai/grok-4.7");
        assert!(view.suggest_replies);
        assert!(!view.check_for_updates);
        assert_eq!(view.signal_color.as_deref(), Some("#3f9a5c"));
        assert!(view.follow_system_accent);
        assert_eq!(view.editor, "vscode");
        assert_eq!(view.editors, ["vscode", "kiro"]);
        assert_eq!(view.fallback_picker, FallbackPicker::Ollama);
        assert!(view.picker_apple && view.picker_jev && !view.picker_haiku && view.picker_ollama);
        assert_eq!(app_settings(view), core);
        let defaults = settings_view(AppSettings::default());
        assert_eq!(defaults.global_shortcut, "⌃⌥Space");
        assert_eq!(defaults.fallback_picker, FallbackPicker::Haiku);
        assert!(!defaults.picker_apple && defaults.picker_jev && defaults.picker_haiku);
        assert!(!defaults.picker_ollama);
        assert_eq!(defaults.notch_appearance, NotchAppearance::Dark);
        assert_eq!(defaults.notch_sound_name, notch_sounds()[0]);
        assert!(!defaults.sidebar_hide_idle);
        assert!(!defaults.raise_editor_for_prompts);
        assert!(!defaults.follow_system_accent);
        assert!(defaults.auto_updated_tools.is_empty());
        assert_eq!(defaults.session_account, None, "the subscription");
        assert!(!defaults.suggest_replies);
        assert_eq!(defaults.dictation_engine, DictationEngine::Apple);
        assert!(defaults.dictation_review);
        assert!(defaults.check_for_updates);
        assert_eq!(view_engine(&core), DictationEngine::WisprFlow);
    }

    fn view_engine(core: &AppSettings) -> DictationEngine {
        settings_view(core.clone()).dictation_engine
    }

    #[test]
    fn swatches_start_with_the_charter_orange() {
        let swatches = signal_swatches();
        assert_eq!(swatches.len(), 9);
        assert_eq!(swatches[0].name, "Orange (par défaut)");
        assert_eq!(swatches[0].hex, "#e8772e");
        assert_eq!(swatches[8].name, "Graphite");
        let english = mirador_core::i18n::with_language(mirador_core::i18n::Language::En, || {
            signal_swatches()
        });
        assert_eq!(english[0].name, "Orange (default)");
        let palette = signal_palette_view(AppSettings::default().signal_palette(false));
        assert_eq!(palette.signal_text, "#b5561a");
    }

    #[test]
    fn integration_and_rules_in_words() {
        let path = mirador_core::paths::home().join(".claude/settings.json");
        let broken = std::io::Error::new(std::io::ErrorKind::InvalidData, "eof");
        let status = integration_view(&path, Err(broken));
        assert!(!status.readable);
        assert_eq!(status.settings_path, shown_path("~/.claude/settings.json"));
        assert!(status.label.contains("n'est pas un JSON valide"));
        let fine = integration_view(&path, Ok(Default::default()));
        assert!(fine.readable && !fine.installed);
        assert!(fine.label.contains("n'est pas connecté"));

        let rule = allow_rule_view(allow_rules::AllowRule {
            rule: "Bash(npm test:*)".into(),
            scope: allow_rules::RuleScope::Project,
            project: Some("portail".into()),
            file: PathBuf::from("/code/portail/.claude/settings.local.json"),
        });
        assert_eq!(rule.scope_label, "ce projet");
        assert_eq!(rule.file, "/code/portail/.claude/settings.local.json");

        let draft = |text: &str| rule_draft_view(allow_rules::draft(text, &[], &[]));
        let three = draft("pnpm *\nnpm test\nWebSearch\nBash(");
        assert_eq!((three.new_count, three.rules.len()), (3, 4));
        assert_eq!(three.add_label, "Ajouter 3 règles");
        assert_eq!(three.rules[3].state, RuleDraftState::Invalid);
        assert_eq!(draft("ls").add_label, "Ajouter 1 règle");
        assert_eq!(draft("").add_label, "Ajouter");
        // A long list is folded, what has to be corrected first.
        let many: String = (0..20).map(|n| format!("make t{n}\n")).collect();
        let many = draft(&format!("{many}Bash("));
        assert_eq!((many.rules.len(), many.shown), (21, 12));
        assert_eq!(many.rules[0].state, RuleDraftState::Invalid);
        assert_eq!(many.rules[1].rule, "Bash(make t0)");
    }

    #[test]
    fn terminal_screens_wait_in_the_same_queue() {
        use mirador_core::hosted::DialogKind;
        use mirador_core::model::TerminalDialog;
        let mut snapshot = sample();
        let screen = |id: u64, session: &str, kind, since| TerminalDialog {
            id,
            session_id: session.into(),
            kind,
            since,
            prompt: Vec::new(),
        };
        // Requests came at 99, 98 and 97; one screen before them all, one after them all.
        snapshot.terminal_dialogs = vec![
            screen(8, "c", DialogKind::FolderTrust, 150),
            screen(9, "b", DialogKind::Continue, 50),
        ];
        let queue = view(snapshot.clone());
        let ids: Vec<i64> = queue.pending.iter().map(|r| r.id).collect();
        assert_eq!(
            ids,
            [-8, 1, 2, 3, -9],
            "by time of arrival, most recent first"
        );
        assert_eq!(queue.pending_label, "5 demandes");
        assert_eq!(queue.pending[0].kind, RequestKind::Terminal);
        assert_eq!(queue.pending[0].label, "studio · Tâche c");
        assert_eq!(queue.pending[0].workspace_id, Some(3));

        // The workspace counts its screens with its requests.
        let views = workspace_views(&snapshot, |_| None);
        let waiting = |name: &str| {
            views
                .iter()
                .find(|v| v.name == name)
                .map(|v| v.waiting_count)
        };
        assert_eq!(waiting("portail"), Some(3), "two requests, one screen");
        assert_eq!(waiting("studio"), Some(1));
        let studio: Vec<i64> = workspace_request_views(&snapshot, 3)
            .iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(studio, [-8]);
    }

    #[test]
    fn snapshot_view_is_unchanged() {
        let view = view(sample());
        assert_eq!(view.pending_label, "3 demandes");
        assert_eq!(view.pending[2].label, "Non classé · Tâche u");
        assert_eq!(view.pending[2].workspace_id, None);
        assert_eq!(view.pending[2].project, "Non classé");
        assert_eq!(view.pending[2].session.as_deref(), Some("Tâche u"));
        assert_eq!(view.sessions[5].workspace_id, None);
        assert_eq!(view.sessions.len(), 6);
        assert_eq!(view.running_count, 2);
    }

    #[test]
    fn a_permission_waiting_in_the_editor_reads_like_one_without_its_buttons() {
        let snapshot = sample();
        let mut notice = Request {
            kind: model::RequestKind::Notice,
            tool_input: serde_json::json!({"command": "npm test"}),
            in_editor: true,
            agent_id: Some("agent-1".into()),
            ..pending(7, "a")
        };
        let view = request_view(&snapshot, &notice);
        assert_eq!(view.kind, RequestKind::Notice);
        assert_eq!(view.sentence, "Claude veut lancer une commande.");
        assert_eq!(view.detail.as_deref(), Some("npm test"));
        assert_eq!(view.tool.as_deref(), Some("Bash"));
        assert!(view.rules.is_empty() && view.from_subagent);
        // The app's name comes with the hosts; until then, « l'éditeur ».
        assert_eq!(
            view.editor_prompt.as_deref(),
            Some("Autorisation à donner dans l'éditeur.")
        );
        // Any other notice: Claude Code's words, no such line.
        notice.in_editor = false;
        notice.tool_name = None;
        notice.text = "Le serveur MCP demande un jeton".into();
        let view = request_view(&snapshot, &notice);
        assert_eq!(view.sentence, "Le serveur MCP demande un jeton");
        assert_eq!(view.editor_prompt, None);
    }

    #[test]
    fn a_request_names_its_workspace_and_session() {
        let mut snapshot = sample();
        // The store's snapshot leaves the ignored workspaces out.
        snapshot
            .workspaces
            .retain(|w| w.status != model::WorkspaceStatus::Ignored);
        // A session in an ignored workspace, one without a title, a request whose session is gone.
        snapshot
            .sessions
            .push(session("i", Some(6), model::SessionState::Waiting, 70));
        snapshot.sessions.push(Session {
            title: Some(String::new()),
            ..session("t", Some(1), model::SessionState::Waiting, 80)
        });
        snapshot.pending = vec![pending(4, "i"), pending(5, "t"), pending(6, "gone")];
        let views = view(snapshot);

        let in_ignored = &views.pending[0];
        assert_eq!(in_ignored.workspace_id, None);
        assert_eq!(in_ignored.project, "Non classé");
        assert_eq!(in_ignored.label, "Non classé · Tâche i");
        assert_eq!(views.sessions[6].workspace_id, None);

        let untitled = &views.pending[1];
        assert_eq!(untitled.workspace_id, Some(1));
        assert_eq!(untitled.project, "calme");
        assert_eq!(untitled.session, None);
        assert_eq!(untitled.label, "calme");

        let orphan = &views.pending[2];
        assert_eq!(orphan.workspace_id, None);
        assert_eq!(orphan.project, "Non classé");
        assert_eq!(orphan.session, None);
        assert_eq!(orphan.label, "Non classé");
    }

    #[test]
    fn a_one_off_session_says_so_where_non_classe_was() {
        let mut snapshot = sample();
        snapshot.one_off = ["u".to_string()].into();
        let views = view(snapshot);
        let request = &views.pending[2];
        assert_eq!(request.project, "Ponctuelle");
        assert_eq!(request.label, "Ponctuelle · Tâche u");
        assert_eq!(request.workspace_id, None, "it still reaches the notch");
        let session = &views.sessions[5];
        assert!(session.one_off);
        assert_eq!(session.label, "Ponctuelle · Tâche u");
        assert!(views.sessions[..5].iter().all(|s| !s.one_off));
    }

    #[test]
    fn counts_states_in_words() {
        assert_eq!(state_count_label(SessionState::Waiting, 1), "1 demande");
        assert_eq!(state_count_label(SessionState::Waiting, 2), "2 demandes");
        assert_eq!(state_count_label(SessionState::Running, 3), "3 en cours");
        assert_eq!(state_count_label(SessionState::Review, 1), "1 à relire");
        assert_eq!(state_count_label(SessionState::Idle, 2), "2 au repos");
        assert_eq!(state_count_label(SessionState::Error, 2), "2 erreurs");
    }
}
