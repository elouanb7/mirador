//! The core's server: listens on the local socket, feeds hook events to the engine, holds the
//! hooks that wait for a decision, and answers the interfaces.
//!
//! Hook events are recorded in the order they arrive, by the accepting thread: an event sent
//! right after another (parallel tool calls) is never applied before it. Only the wait for a
//! decision, and the replies to interfaces, run in their own threads. A waiting hook is watched
//! for disconnection, so a request whose hook was stopped by Claude Code leaves the list at once.
//!
//! The app embeds the server and uses a [`ServerHandle`] directly; other clients (the CLI) go
//! through the socket. Both end up in the same functions.

use crate::alerts::{self, Alert};
use crate::answer::Answer;
use crate::api_keys::ApiKeys;
use crate::chat_tools::{files::FileIndex, links::LinkReader};
use crate::detect::{self, DetectConfig};
use crate::engine::Engine;
use crate::hook_event::HookEvent;
use crate::launcher;
use crate::model::{
    AgentKind, Channel, RequestKind, SessionState, Snapshot, Workspace, WorkspaceStatus,
};
use crate::project_status;
use crate::protocol::{ClientMessage, ServerMessage, read_message, write_message};
use crate::session_accounts::{self, SessionAccount};
use crate::session_tasks::{AtWork, SessionTask, SessionTasks, TaskContent, TaskKind, TaskOutput};
use crate::settings::{self, AppSettings};
use crate::store::{Store, StoreError};
use crate::task_queue::{self, Proposal, QueueError, QueuedTask};
use crate::tool_updates::{
    self, LATEST_MAX_AGE_MS, LATEST_SHOWN_MAX_AGE_MS, Machine as _, Tool, ToolUpdates, ToolVersion,
};
use crate::transcript::format::Format;
use crate::transcript::tasks::{Moment, TaskReader};
use crate::transcript::tokens::{ActivityMinute, SessionTokens, TokenMeter};
use crate::transcript::{feed, scan::Scanner, work::WorkReader};
use crate::transport::{self, ListenError, LocalStream};
use crate::util::now_ms;
use crate::{
    chat_tools, conversation, currency, editors, hosted, live_sessions, one_off, recap, usage,
    usage_probe,
};
use interprocess::local_socket::Listener;
use interprocess::local_socket::traits::{ListenerExt, Stream as _};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::Duration;

/// A session is not changed while Claude waits for the user: the keys would go to the request.
fn answer_first() -> String {
    tr!("Claude attend ta réponse : rien n’a changé, réponds d’abord.").to_string()
}

/// Why a request of a hosted session is not handed to an editor.
pub fn hosted_request() -> &'static str {
    tr!("Cette demande vient d’une session lancée dans Mirador : elle se règle ici, dans le chat.")
}

/// A hook writes its event as soon as it connects.
const FIRST_MESSAGE_TIMEOUT: Duration = Duration::from_secs(2);
const SCAN_ROOTS_SETTING: &str = "scan_roots";
/// How often Claude Code's transcripts are listed again (sessions no hook reports).
const TRANSCRIPT_INTERVAL: Duration = Duration::from_secs(10);
/// The tokens of the conversations, read live.
const TOKENS_INTERVAL: Duration = Duration::from_secs(3);
/// How often the sessions Mirador runs are checked for another process opening them
/// (`hosted::takeover`).
const HOLDERS_INTERVAL: Duration = Duration::from_secs(2);
/// The usage limits: first asked a few seconds after start, then checked every 20 s whether a
/// new request is due.
const USAGE_FIRST_DELAY: Duration = Duration::from_secs(5);
const USAGE_TICK: Duration = Duration::from_secs(20);
/// How often the exchange rates' age is looked at (`currency`).
const RATES_TICK: Duration = Duration::from_secs(10 * 60);
/// The AI tools' versions (`tool_updates`): once the start is over, then at each round when what
/// is known got old.
const TOOLS_FIRST_DELAY: Duration = Duration::from_secs(30);
const TOOLS_TICK: Duration = Duration::from_secs(10 * 60);
const USAGE_ACTIVE_EVERY_MS: i64 = 2 * 60 * 1000;
const USAGE_IDLE_EVERY_MS: i64 = 20 * 60 * 1000;
/// A session active this recently keeps the requests frequent.
const USAGE_ACTIVE_WINDOW_MS: i64 = 15 * 60 * 1000;
/// « Activité »: the history of the transcripts is first synced this long after start (the
/// app's first screens come first), then this often (`recap::history`).
const RECAP_FIRST_DELAY: Duration = Duration::from_secs(20);
const RECAP_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// Called after every change of state (new event, answer, detection), outside any lock.
pub type ChangeListener = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Listen(#[from] ListenError),
}

pub struct ServerConfig {
    pub address: String,
    pub db_path: PathBuf,
    /// Editors and Claude Code folders to read. Code folders come from the settings.
    pub detect: DetectConfig,
    pub on_change: Option<ChangeListener>,
    /// Asks Claude Code for the plan's usage limits now and then (`usage_probe`), when the
    /// setting allows it. Off in tests: it starts the real Claude Code.
    pub probe_usage: bool,
    /// Asks the European Central Bank for the day's exchange rates, when the amounts show in
    /// another currency than the dollar (`currency`). Off in tests: it uses the network.
    pub fetch_rates: bool,
}

impl ServerConfig {
    pub fn for_current_user() -> Self {
        Self {
            address: crate::paths::socket_address(),
            db_path: crate::paths::db_path(),
            detect: DetectConfig::for_current_user(Vec::new()),
            on_change: None,
            probe_usage: true,
            fetch_rates: true,
        }
    }
}

enum Resolution {
    Decision(Value),
    Release,
    /// The hook closed the connection.
    Gone,
    /// The hook saw the request answered in the editor.
    Elsewhere,
}

/// The model, the effort and Ultracode set in a session's terminal: Claude Code writes them in the
/// conversation with its next answer only (Ultracode, not at all while it works).
#[derive(Debug, Clone, Default)]
struct LiveChoice {
    /// An alias of `chat_tools::compose::models`.
    model: Option<String>,
    effort: Option<String>,
    ultracode: Option<bool>,
}

struct State {
    engine: Engine,
    waiters: HashMap<i64, Sender<Resolution>>,
}

struct Shared {
    state: Mutex<State>,
    /// The sessions whose process stops to start again in another mode
    /// (`ServerHandle::change_hosted_mode`): that end closes nothing.
    changing_mode: Mutex<BTreeSet<String>>,
    /// What the user changed in a session at work here, until its conversation tells it.
    live_choices: Mutex<HashMap<String, LiveChoice>>,
    detect: DetectConfig,
    detecting: AtomicBool,
    on_change: Option<ChangeListener>,
    /// The recent transcripts. Never held while waiting for `state`.
    transcripts: Mutex<Scanner>,
    /// Codex's recent sessions (`codex`). Never held while waiting for `state`.
    codex: Mutex<crate::codex::scan::Scanner>,
    /// « Afficher les sessions Codex » : off, Codex's folder is not read and its sessions are
    /// left out of what the core lists. Follows the settings.
    show_codex: AtomicBool,
    /// The chat's messages, kept per transcript.
    messages: Mutex<conversation::MessageReader>,
    /// The chat's « Liens et fichiers », kept per transcript.
    links: Mutex<LinkReader>,
    /// « À relire » : the work of the conversations to review, kept per transcript.
    work: Mutex<WorkReader>,
    /// The agents and the background tasks of the sessions, kept per transcript.
    tasks: Mutex<TaskReader>,
    /// The conversations of those agents.
    agent_messages: Mutex<conversation::MessageReader>,
    /// What each live session has at work, by session id, as last read; those with nothing are
    /// left out.
    tasks_at_work: Mutex<HashMap<String, AtWork>>,
    /// The workspaces' files for `@` in the chat, kept a little.
    files: Mutex<FileIndex>,
    /// The app's project picker, for `mirador pick`; none in `mirador serve`.
    picker: Mutex<Option<PickHandler>>,
    probe_usage: bool,
    /// The last time Claude Code was asked for the usage limits, and how it went.
    usage_probe: Mutex<UsageProbe>,
    fetch_rates: bool,
    /// A reading of the exchange rates runs.
    fetching_rates: AtomicBool,
    /// The editors and apps Mirador knows, those of this machine with their app (read at start
    /// and with each detection).
    editors: Mutex<Vec<editors::Editor>>,
    /// Kept by the tokens' thread only.
    token_meter: Mutex<TokenMeter>,
    /// The tokens of the older conversations the user opened.
    older_token_meter: Mutex<TokenMeter>,
    /// Each session's tokens, by session id, as last read.
    tokens: Mutex<HashMap<String, SessionTokens>>,
    /// Each session's minutes of work of the last two days, by session id, as last read (the
    /// day's timeline).
    activity: Mutex<HashMap<String, Vec<ActivityMinute>>>,
    /// What stands out in the recent sessions (`alerts`): the reader, kept by the tokens' thread
    /// only, then the alerts as last read.
    alert_reader: Mutex<alerts::claude_code::AlertReader>,
    alerts: Mutex<Vec<Alert>>,
    /// The queued tasks whose launch is under way, by id: a second click starts nothing.
    launching_tasks: Mutex<BTreeSet<i64>>,
    /// « Sessions sans éditeur (essai) » : the Claude Code sessions Mirador runs itself.
    hosted: hosted::HostedSessions,
    terminals: crate::terminals::Terminals,
    /// Claude Code's bookmarks files, kept by the transcripts' thread (`bookmarks`).
    bookmark_reader: Mutex<crate::bookmarks::BookmarkReader>,
    /// Claude Code's bookmarks, as last read.
    bookmarks: Mutex<crate::bookmarks::Bookmarks>,
    /// The messages of the conversations, for the search over them (`conversation_search`).
    conversation_index: crate::conversation_search::ConversationIndex,
    /// Each workspace's `STATUS.md` as last read, read again when its date changes.
    project_status: Mutex<project_status::StatusCache>,
    /// The notices whose editor window the app should bring up, oldest first
    /// ([`ServerHandle::take_editor_raises`]).
    editor_raises: Mutex<Vec<i64>>,
    /// « Activité »: a sync of the history runs (`recap::history`).
    recap_syncing: AtomicBool,
    /// A recap was read while a sync ran: the apps are told when it ends.
    recap_shown_syncing: AtomicBool,
    /// The versions of the AI tools' command lines.
    tool_updates: ToolUpdates,
    /// Where the keys that pay for a session are read ([`ServerHandle::use_api_keys`]).
    session_keys: OnceLock<Arc<ApiKeys>>,
    /// The thread of [`ServerHandle::follow_tool_updates`] runs.
    following_tools: AtomicBool,
}

#[derive(Default)]
struct UsageProbe {
    /// Milliseconds; `None`: to ask at the next round.
    asked_at: Option<i64>,
    /// Why the last attempt gave nothing; worded when shown, in the language of the moment.
    error: Option<usage_probe::ProbeError>,
}

/// Each workspace's editor and each session's app ([`ServerHandle::editor_map`]).
pub struct EditorMap {
    pub default: editors::Editor,
    by_workspace: HashMap<i64, editors::Editor>,
    by_session: HashMap<String, editors::Editor>,
}

impl EditorMap {
    /// The editor of the workspace's latest session that ran in one, else the default.
    pub fn workspace(&self, id: i64) -> &editors::Editor {
        self.by_workspace.get(&id).unwrap_or(&self.default)
    }

    /// The session's own app, else its workspace's editor, else the default.
    pub fn session(&self, session_id: &str, workspace_id: Option<i64>) -> &editors::Editor {
        self.by_session
            .get(session_id)
            .or_else(|| workspace_id.and_then(|id| self.by_workspace.get(&id)))
            .unwrap_or(&self.default)
    }

    /// The session's own app, when the hook told it.
    pub fn host(&self, session_id: &str) -> Option<&editors::Editor> {
        self.by_session.get(session_id)
    }
}

/// Runs the project picker on a request and words what each step said.
pub type PickHandler = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

pub struct Server {
    shared: Arc<Shared>,
    listener: Listener,
}

/// In-process access to a running server, for the app's own interface.
#[derive(Clone)]
pub struct ServerHandle {
    shared: Arc<Shared>,
}

impl Server {
    /// Opens the base, forgets requests whose hooks died with the previous run, and listens.
    pub fn bind(config: ServerConfig) -> Result<Self, ServerError> {
        let store = Store::open(&config.db_path)?;
        let now = now_ms();
        store.expire_all_pending(now)?;
        let stored = settings::load(&store)?;
        crate::i18n::apply(stored.language);
        currency::apply(stored.currency.as_deref(), currency::load(&store)?.as_ref());
        let history_days = stored.history_days;
        store.purge_closed_requests(now - i64::from(history_days) * 24 * 3600 * 1000)?;
        let listener = transport::listen(&config.address)?;
        let mut engine = Engine::new(store)?;
        engine.set_home(config.detect.home.clone());
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                engine,
                waiters: HashMap::new(),
            }),
            transcripts: Mutex::new(Scanner::new(
                config.detect.claude_home.join("projects"),
                &config.detect.ignored,
            )),
            codex: Mutex::new(crate::codex::scan::Scanner::new(
                &config.detect.codex_home,
                &config.detect.ignored,
            )),
            show_codex: AtomicBool::new(stored.show_codex_sessions),
            messages: Mutex::new(conversation::MessageReader::with_images_dir(
                crate::chat_tools::images::cache_dir(),
            )),
            links: Mutex::new(LinkReader::default()),
            work: Mutex::new(WorkReader::default()),
            tasks: Mutex::new(TaskReader::default()),
            agent_messages: Mutex::new(conversation::MessageReader::default()),
            tasks_at_work: Mutex::new(HashMap::new()),
            files: Mutex::new(FileIndex::default()),
            picker: Mutex::new(None),
            probe_usage: config.probe_usage,
            usage_probe: Mutex::new(UsageProbe::default()),
            fetch_rates: config.fetch_rates,
            fetching_rates: AtomicBool::new(false),
            editors: Mutex::new(editors::all(&config.detect.home)),
            token_meter: Mutex::new(TokenMeter::default()),
            older_token_meter: Mutex::new(TokenMeter::default()),
            tokens: Mutex::new(HashMap::new()),
            activity: Mutex::new(HashMap::new()),
            alert_reader: Mutex::new(Default::default()),
            alerts: Mutex::new(Vec::new()),
            launching_tasks: Mutex::new(BTreeSet::new()),
            hosted: hosted::HostedSessions::new(config.on_change.clone()),
            terminals: crate::terminals::Terminals::new(config.on_change.clone()),
            bookmark_reader: Mutex::new(crate::bookmarks::BookmarkReader::default()),
            bookmarks: Mutex::new(crate::bookmarks::Bookmarks::new()),
            conversation_index: crate::conversation_search::ConversationIndex::default(),
            project_status: Mutex::new(project_status::StatusCache::default()),
            editor_raises: Mutex::new(Vec::new()),
            recap_syncing: AtomicBool::new(false),
            recap_shown_syncing: AtomicBool::new(false),
            tool_updates: ToolUpdates::default(),
            session_keys: OnceLock::new(),
            following_tools: AtomicBool::new(false),
            changing_mode: Mutex::default(),
            live_choices: Mutex::default(),
            detect: config.detect,
            detecting: AtomicBool::new(false),
            on_change: config.on_change,
        });
        // A hosted session's process ended: closed in the store when no hook did it.
        let weak = Arc::downgrade(&shared);
        shared
            .hosted
            .set_exit_listener(Arc::new(move |session_id: &str, exit: &hosted::Exit| {
                let Some(shared) = weak.upgrade() else {
                    return;
                };
                if !lock(&shared.changing_mode).remove(session_id) {
                    lock(&shared.live_choices).remove(session_id);
                    shared.close_hosted_session(session_id, exit.taken_elsewhere);
                }
            }));
        Ok(Self { shared, listener })
    }

    pub fn handle(&self) -> ServerHandle {
        ServerHandle {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Reads the editors and Claude Code in the background, then serves forever.
    pub fn run(self) {
        Arc::clone(&self.shared).detect_in_background();
        self.shared.watch_transcripts();
        self.shared.watch_tokens();
        self.shared.watch_hosted_holders();
        // Only an app shows « En cours » and « Activité »: `mirador serve` has no one to tell.
        if self.shared.on_change.is_some() {
            self.shared.watch_project_status();
            self.shared.watch_recap();
        }
        if self.shared.probe_usage {
            self.shared.watch_usage();
        }
        if self.shared.fetch_rates {
            self.shared.watch_rates();
        }
        for connection in self.listener.incoming() {
            let stream = match connection {
                Ok(stream) => Arc::new(stream),
                Err(error) => {
                    eprintln!("mirador: accept failed: {error}");
                    continue;
                }
            };
            // A peer that connects and stays silent must not hold the others back.
            let _ = stream.set_recv_timeout(Some(FIRST_MESSAGE_TIMEOUT));
            let message = match read_message::<ClientMessage, _>(BufReader::new(&*stream)) {
                Ok(Some(message)) => message,
                Ok(None) => continue,
                Err(error) => {
                    eprintln!("mirador: unreadable message: {error}");
                    continue;
                }
            };
            let _ = stream.set_recv_timeout(None);
            let shared = Arc::clone(&self.shared);
            match message {
                ClientMessage::Hook {
                    event,
                    entrypoint,
                    host,
                } => {
                    if let Some(wait) = shared.record_hook(&stream, event, entrypoint, host) {
                        thread::spawn(move || shared.wait_for_decision(stream, wait));
                    }
                }
                // Fire and forget: the status line does not wait for a reply.
                ClientMessage::StatusLine { rate_limits } => {
                    shared.record_status_line(&rate_limits)
                }
                other => {
                    thread::spawn(move || shared.reply(&stream, other));
                }
            }
        }
    }
}

impl ServerHandle {
    /// The app hands over its project picker, for `mirador pick`.
    pub fn set_pick_handler(&self, handler: PickHandler) {
        *lock(&self.shared.picker) = Some(handler);
    }

    pub fn snapshot(&self) -> Result<Snapshot, String> {
        self.shared.snapshot()
    }

    /// The user's answer. Errors are sentences to show as they are.
    pub fn answer(&self, request_id: i64, answer: Answer, channel: Channel) -> Result<(), String> {
        self.shared.answer(request_id, answer, channel)
    }

    /// « Ouvrir dans Cursor » : hands the request back to the editor and opens its workspace,
    /// in the app its session runs in. Never for a session Mirador hosts: released, the request
    /// would wait in a terminal nobody sees.
    pub fn open_in_editor(&self, request_id: i64, channel: Channel) -> Result<(), String> {
        let (editor, target) = self.request_editor(request_id)?;
        // Already answered elsewhere: opening the editor is still what the user wants.
        let _ = self.shared.answer(request_id, Answer::Release, channel);
        launcher::open_workspace(&editor, &target).map_err(|e| e.to_string())
    }

    /// « Ramener l'éditeur quand une autorisation l'attend » : the editor of the request's
    /// session in front, on its workspace, the way « Ouvrir » opens it. The request stays as it
    /// is: showing the window is never an answer.
    pub fn show_request_editor(&self, request_id: i64) -> Result<(), String> {
        let (editor, target) = self.request_editor(request_id)?;
        launcher::open_workspace(&editor, &target).map_err(|e| e.to_string())
    }

    /// The notices whose editor window should come to the front now, each given once. The core
    /// chose them as they arrived (the setting on, a permission shown in the editor, a session
    /// with an editor); those already gone are left out. The app brings the window up, its own
    /// way or with [`Self::show_request_editor`].
    pub fn take_editor_raises(&self) -> Vec<i64> {
        let ids = std::mem::take(&mut *lock(&self.shared.editor_raises));
        if ids.is_empty() {
            return ids;
        }
        let pending: std::collections::HashSet<i64> = self
            .shared
            .lock()
            .engine
            .store()
            .pending_requests()
            .map(|list| list.into_iter().map(|r| r.id).collect())
            .unwrap_or_default();
        ids.into_iter().filter(|id| pending.contains(id)).collect()
    }

    /// Where a request goes back to: its session's app and its workspace. Never for a session
    /// Mirador hosts: released, the request would wait in a terminal nobody sees.
    fn request_editor(&self, request_id: i64) -> Result<(editors::Editor, PathBuf), String> {
        let target = self.shared.editor_target(request_id)?;
        let session = self.request_session(request_id)?;
        if session
            .as_deref()
            .is_some_and(|id| self.shared.hosted.is_running(id))
        {
            return Err(hosted_request().to_string());
        }
        let editor = match session {
            Some(session_id) => self.editor_for_session(&session_id),
            None => self.default_editor(),
        };
        Ok((editor, target))
    }

    /// The session a request comes from.
    fn request_session(&self, request_id: i64) -> Result<Option<String>, String> {
        let state = self.shared.lock();
        Ok(state
            .engine
            .store()
            .request(request_id)
            .map_err(internal)?
            .map(|r| r.session_id))
    }

    /// The editors and apps Mirador knows; those of this machine carry their app.
    pub fn editors(&self) -> Vec<editors::Editor> {
        lock(&self.shared.editors).clone()
    }

    /// The editor new sessions open in (Réglages), installed or not; Cursor when unknown.
    pub fn default_editor(&self) -> editors::Editor {
        let id = self
            .app_settings()
            .map(|s| s.editor)
            .unwrap_or_else(|_| editors::DEFAULT_EDITOR.to_string());
        editors::by_id_or_default(&self.editors(), &id)
    }

    /// The editors whose windows Mirador watches (thumbnails, putting a window in front): those
    /// chosen at setup; without a choice, every editor found with the Claude Code extension,
    /// and the default one.
    pub fn chosen_editors(&self) -> Vec<editors::Editor> {
        let all = self.editors();
        let chosen = self.app_settings().map(|s| s.editors).unwrap_or_default();
        let default = self.default_editor();
        let home = &self.shared.detect.home;
        let mut list: Vec<editors::Editor> = if chosen.is_empty() {
            all.iter()
                .filter(|e| {
                    e.family == editors::Family::VsCode
                        && e.is_installed()
                        && e.has_claude_extension(home)
                })
                .cloned()
                .collect()
        } else {
            chosen
                .iter()
                .filter_map(|id| all.iter().find(|e| &e.id == id).cloned())
                .collect()
        };
        if !list.iter().any(|e| e.id == default.id) {
            list.insert(0, default);
        }
        list
    }

    /// « Lancer »'s editors: `first` (the project's, or the one of Réglages), then the other
    /// editors chosen in Réglages › Éditeurs that can receive a request.
    pub fn launch_editors(&self, first: editors::Editor) -> Vec<editors::Editor> {
        editors::launch_choices(first, self.chosen_editors(), &self.shared.detect.home)
    }

    /// Each session's app (`editors::Editor::id`), by session id.
    pub fn session_hosts(&self) -> std::collections::HashMap<String, String> {
        self.shared
            .lock()
            .engine
            .store()
            .session_hosts()
            .unwrap_or_default()
    }

    /// Every workspace's editor and every session's app, in one pass over a snapshot.
    pub fn editor_map(&self, snapshot: &Snapshot) -> EditorMap {
        let hosts = self.session_hosts();
        let all = self.editors();
        let default = self.default_editor();
        let mut sessions: Vec<_> = snapshot.sessions.iter().collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.last_activity_at));
        let mut by_workspace = HashMap::new();
        let mut by_session = HashMap::new();
        for session in sessions {
            let Some(editor) = hosts
                .get(&session.session_id)
                .and_then(|id| all.iter().find(|e| &e.id == id))
            else {
                continue;
            };
            by_session.insert(session.session_id.clone(), editor.clone());
            if let Some(workspace) = session.workspace_id {
                if editor.family != editors::Family::Terminal {
                    by_workspace
                        .entry(workspace)
                        .or_insert_with(|| editor.clone());
                }
            }
        }
        EditorMap {
            default,
            by_workspace,
            by_session,
        }
    }

    /// The app a workspace opens in: the editor of its latest session that ran in one (VS Code
    /// family or JetBrains), else the default editor.
    pub fn editor_for_workspace(&self, workspace_id: i64) -> editors::Editor {
        match self.snapshot() {
            Ok(snapshot) => self.editor_map(&snapshot).workspace(workspace_id).clone(),
            Err(_) => self.default_editor(),
        }
    }

    /// The app a session runs in, when known; else its workspace's editor.
    pub fn editor_for_session(&self, session_id: &str) -> editors::Editor {
        let Ok(snapshot) = self.snapshot() else {
            return self.default_editor();
        };
        let workspace = snapshot.session(session_id).and_then(|s| s.workspace_id);
        self.editor_map(&snapshot)
            .session(session_id, workspace)
            .clone()
    }

    /// The editor a session's files open in: the one it runs in, or for a session of a terminal
    /// or of Mirador its workspace's.
    pub fn editor_for_files(&self, session_id: &str) -> editors::Editor {
        let opens_files = |editor: &editors::Editor| editor.family != editors::Family::Terminal;
        let editor = self.editor_for_session(session_id);
        if opens_files(&editor) {
            return editor;
        }
        let workspace = self
            .snapshot()
            .ok()
            .and_then(|s| s.session(session_id).and_then(|s| s.workspace_id));
        workspace
            .map(|id| self.editor_for_workspace(id))
            .filter(opens_files)
            .unwrap_or_else(|| self.default_editor())
    }

    pub fn set_workspace_status(&self, id: i64, status: WorkspaceStatus) -> Result<(), String> {
        self.shared.set_workspace_status(id, status)
    }

    /// « Créer un workspace pour ce dossier » on a session without workspace: its repository
    /// becomes a validated workspace, prefilled like a detected one. Returns its id.
    pub fn create_workspace_for_session(&self, session_id: &str) -> Result<i64, String> {
        self.shared.create_workspace_for_session(session_id)
    }

    /// Pinned workspaces come first; pinning one also validates it.
    pub fn set_workspace_pinned(&self, id: i64, pinned: bool) -> Result<(), String> {
        self.shared.set_workspace_pinned(id, pinned)
    }

    /// The workspaces an editor window shows now, and those it stopped showing: seen open now
    /// (`Workspace::last_opened_at`), so a workspace just closed stays among the recent ones
    /// instead of going back to its old place. The apps are told when one changed.
    pub fn mark_workspaces_seen_open(&self, ids: &[i64]) -> Result<(), String> {
        let changed = {
            let mut state = self.shared.lock();
            let changed = state
                .engine
                .store()
                .mark_workspaces_seen_open(ids, crate::util::now_ms())
                .map_err(internal)?;
            if changed {
                state.engine.reload_workspaces().map_err(internal)?;
            }
            changed
        };
        if changed {
            self.shared.notify();
        }
        Ok(())
    }

    /// The user opened the session from Mirador: « À relire » becomes « Au repos » (`review`).
    /// The apps are told when it changed.
    pub fn mark_session_read(&self, session_id: &str) -> Result<(), String> {
        let changed = {
            let state = self.shared.lock();
            crate::review::mark_read(state.engine.store(), session_id).map_err(|e| e.to_string())?
        };
        if changed {
            self.shared.notify();
        }
        Ok(())
    }

    // Queued tasks (`task_queue`) and alerts (`alerts`)

    /// Every workspace's queued tasks, each workspace's in order.
    pub fn queued_tasks(&self) -> Result<Vec<QueuedTask>, String> {
        let state = self.shared.lock();
        task_queue::all(state.engine.store()).map_err(internal)
    }

    /// « Mettre en file » : after the workspace's other tasks. Errors are sentences.
    pub fn queue_task(&self, workspace_id: i64, text: &str) -> Result<QueuedTask, String> {
        self.change_queue(|store| task_queue::add(store, workspace_id, text, now_ms()))
    }

    pub fn edit_queued_task(&self, id: i64, text: &str) -> Result<(), String> {
        self.change_queue(|store| task_queue::edit(store, id, text))
    }

    /// Moves a task to `index` in its workspace's queue.
    pub fn move_queued_task(&self, id: i64, index: usize) -> Result<(), String> {
        self.change_queue(|store| task_queue::move_to(store, id, index))
    }

    pub fn remove_queued_task(&self, id: i64) -> Result<(), String> {
        self.change_queue(|store| task_queue::remove(store, id).map(|_| ()))
    }

    fn change_queue<T>(
        &self,
        change: impl FnOnce(&Store) -> Result<T, QueueError>,
    ) -> Result<T, String> {
        let changed = {
            let state = self.shared.lock();
            change(state.engine.store()).map_err(|e| e.to_string())?
        };
        self.shared.notify();
        Ok(changed)
    }

    /// To call before the joined files of `folder` are cleaned up, and when a task starts
    /// there (`task_queue::keep_joined_files`).
    pub fn keep_queued_files(&self, folder: &Path) {
        match self.queued_tasks() {
            Ok(tasks) => task_queue::keep_joined_files(folder, &tasks),
            Err(error) => eprintln!("mirador: cannot read the queued tasks: {error}"),
        }
    }

    /// The next task of each workspace whose session just finished, to propose beside it.
    pub fn proposed_tasks(&self) -> Result<Vec<Proposal>, String> {
        let tasks = self.queued_tasks()?;
        if tasks.is_empty() {
            return Ok(Vec::new());
        }
        Ok(task_queue::proposals(&self.snapshot()?, &tasks))
    }

    /// « Lancer » on a queued task, on the user's click only: `launch` starts it the way any
    /// request starts (the editor, or a session Mirador runs); the task leaves the queue once
    /// that went through, and stays in it otherwise. Waits for the launch: call it off the
    /// interface's thread.
    pub fn launch_queued_task<T>(
        &self,
        id: i64,
        launch: impl FnOnce(&QueuedTask) -> Result<T, String>,
    ) -> Result<T, String> {
        if !lock(&self.shared.launching_tasks).insert(id) {
            return Err(QueueError::Launching.to_string());
        }
        let launched = self.queued_task(id).and_then(|task| launch(&task));
        if launched.is_ok() {
            // Started: a queue that cannot be written only shows the task once more.
            if let Err(error) = self.remove_queued_task(id) {
                eprintln!("mirador: cannot take the task out of the queue: {error}");
            }
        }
        lock(&self.shared.launching_tasks).remove(&id);
        launched
    }

    fn queued_task(&self, id: i64) -> Result<QueuedTask, String> {
        let state = self.shared.lock();
        task_queue::task(state.engine.store(), id)
            .and_then(|task| task.ok_or(QueueError::Gone))
            .map_err(|e| e.to_string())
    }

    /// What stands out now, without what the user dismissed: in the sessions of the last day,
    /// as last read from their transcripts (every 3 s), then in the plan's use.
    pub fn alerts(&self) -> Result<Vec<Alert>, String> {
        let read = lock(&self.shared.alerts).clone();
        let now = now_ms();
        let state = self.shared.lock();
        let store = state.engine.store();
        let open: BTreeSet<String> = store
            .sessions(now - alerts::SHOWN_MS)
            .map_err(internal)?
            .into_iter()
            .filter(|s| s.ended_at.is_none())
            .map(|s| s.session_id)
            .collect();
        let mut shown: Vec<Alert> = read
            .into_iter()
            .filter(|a| a.session_id.as_ref().is_some_and(|id| open.contains(id)))
            .collect();
        if let Some(reading) = usage::load(store).map_err(internal)? {
            shown.extend(alerts::plan_alerts(&reading, now));
        }
        alerts::not_dismissed(store, shown).map_err(internal)
    }

    /// « Ignorer » on an alert.
    pub fn dismiss_alert(&self, dismissal: &alerts::Dismissal) -> Result<(), String> {
        {
            let state = self.shared.lock();
            alerts::dismiss(state.engine.store(), dismissal, now_ms()).map_err(internal)?;
        }
        self.shared.notify();
        Ok(())
    }

    // Names, pins and bookmarks (`session_names`, `pins`, `bookmarks`)

    /// « Renommer » : the name is appended to the session's transcript as Claude Code's
    /// extension writes it, and shows at once. Returns the name as written. Errors are
    /// sentences to show as they are.
    pub fn rename_session(&self, session_id: &str, name: &str) -> Result<String, String> {
        use crate::session_names::{self, NameError, Names};
        let name = session_names::clean_name(name).map_err(|e| e.to_string())?;
        let session = self
            .shared
            .lock()
            .engine
            .store()
            .session(session_id)
            .map_err(internal)?
            .ok_or_else(|| NameError::UnknownSession.to_string())?;
        refuse_read_only(session.agent)?;
        let path = match session.transcript_path.filter(|p| p.is_file()) {
            Some(path) => path,
            None => lock(&self.shared.transcripts)
                .by_session(session_id)
                .map(|t| t.path.clone())
                .ok_or_else(|| NameError::NoTranscript.to_string())?,
        };
        let projects = self.shared.detect.claude_home.join("projects");
        let name = session_names::rename(&projects, &path, session_id, &name)
            .map_err(|e| e.to_string())?;
        let renamed = Names {
            custom_title: Some(name.clone()),
            ai_title: None,
        };
        session_names::save(self.shared.lock().engine.store(), session_id, &renamed)
            .map_err(internal)?;
        self.shared.notify();
        Ok(name)
    }

    /// « Épingler » (`true`) or « Retirer l’épingle » (`false`). The apps are told.
    pub fn set_session_pinned(&self, session_id: &str, pinned: bool) -> Result<(), String> {
        let changed = crate::pins::set(
            self.shared.lock().engine.store(),
            session_id,
            pinned,
            now_ms(),
        )
        .map_err(|error| match error {
            crate::pins::PinError::Store(error) => internal(error),
            other => other.to_string(),
        })?;
        if changed {
            self.shared.notify();
        }
        Ok(())
    }

    /// « Mettre un signet » (`true`) or « Retirer le signet » (`false`) on an answer of
    /// Claude's (`message_id`: the thread's). Reads its transcript: call it off the main
    /// thread. The apps are told. Errors are sentences.
    pub fn set_bookmark(
        &self,
        session_id: &str,
        message_id: &str,
        bookmarked: bool,
    ) -> Result<(), String> {
        use crate::bookmarks::{self, Bookmark, BookmarkError};
        let uuid = bookmarks::uuid_of(message_id).ok_or(BookmarkError::NoAnswer.to_string())?;
        let changed = if bookmarked {
            let (path, _) = self.transcript_of(session_id)?;
            let answer = self
                .shared
                .conversation_index
                .message(&path, uuid)
                .filter(|m| m.role == conversation::ChatRole::Assistant)
                .ok_or(BookmarkError::NoAnswer.to_string())?;
            let state = self.shared.lock();
            let store = state.engine.store();
            if store.session(session_id).map_err(internal)?.is_none() {
                return Err(BookmarkError::UnknownSession.to_string());
            }
            let bookmark = Bookmark {
                uuid: uuid.to_string(),
                added_at: now_ms(),
                written_at: (answer.at > 0).then_some(answer.at),
            };
            store
                .add_bookmark(
                    session_id,
                    &bookmark,
                    &crate::bookmarks::excerpt(&answer.text),
                )
                .map_err(internal)?
        } else {
            let removed = self
                .shared
                .lock()
                .engine
                .store()
                .remove_bookmark(session_id, uuid)
                .map_err(internal)?;
            let theirs = lock(&self.shared.bookmarks)
                .get(session_id)
                .is_some_and(|list| list.iter().any(|b| b.uuid == uuid));
            if theirs && !removed {
                return Err(BookmarkError::ClaudeCodes.to_string());
            }
            removed
        };
        if changed {
            self.shared.notify();
        }
        Ok(())
    }

    /// « Ajouter la conversation aux signets » (`true`) or the opposite. Claude Code has no such
    /// bookmark: it is Mirador's alone. The apps are told.
    pub fn set_conversation_bookmark(
        &self,
        session_id: &str,
        bookmarked: bool,
    ) -> Result<(), String> {
        use crate::bookmarks::{Bookmark, BookmarkError, WHOLE_CONVERSATION};
        let changed = {
            let state = self.shared.lock();
            let store = state.engine.store();
            if !bookmarked {
                store
                    .remove_bookmark(session_id, WHOLE_CONVERSATION)
                    .map_err(internal)?
            } else if store.session(session_id).map_err(internal)?.is_none() {
                return Err(BookmarkError::UnknownSession.to_string());
            } else {
                store
                    .add_bookmark(session_id, &Bookmark::of_conversation(now_ms()), "")
                    .map_err(internal)?
            }
        };
        if changed {
            self.shared.notify();
        }
        Ok(())
    }

    /// « Signets » : every bookmarked answer, Mirador's and Claude Code's, the latest set first;
    /// each answer once (Mirador's when both have it). Reads the transcripts Claude Code's are
    /// in the first time: call it off the main thread.
    pub fn bookmarks(&self) -> Result<Vec<crate::bookmarks::ShownBookmark>, String> {
        use crate::bookmarks::ShownBookmark;
        let (own, snapshot) = {
            let state = self.shared.lock();
            (
                state.engine.store().bookmarks().map_err(internal)?,
                state.engine.snapshot_since(0, now_ms()).map_err(internal)?,
            )
        };
        let title = |session_id: &str| {
            snapshot
                .session(session_id)
                .and_then(|s| s.title.as_deref())
                .map(|t| crate::util::first_line(t, crate::engine::MAX_TITLE_CHARS))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| conversation::untitled().to_string())
        };
        let mut shown: Vec<ShownBookmark> = own
            .into_iter()
            .map(|(session_id, bookmark, excerpt)| ShownBookmark {
                title: title(&session_id),
                session_id,
                bookmark,
                excerpt,
                from_claude_code: false,
            })
            .collect();
        let theirs = lock(&self.shared.bookmarks).clone();
        for (session_id, list) in theirs {
            // A session Mirador does not know has no conversation to open.
            if snapshot.session(&session_id).is_none() {
                continue;
            }
            let path = self.transcript_of(&session_id).ok().map(|(path, _)| path);
            for bookmark in list {
                if shown
                    .iter()
                    .any(|s| s.session_id == session_id && s.bookmark.uuid == bookmark.uuid)
                {
                    continue;
                }
                let excerpt = path
                    .as_deref()
                    .and_then(|p| self.shared.conversation_index.message(p, &bookmark.uuid))
                    .map(|m| crate::bookmarks::excerpt(&m.text))
                    .unwrap_or_default();
                shown.push(ShownBookmark {
                    title: title(&session_id),
                    session_id: session_id.clone(),
                    bookmark,
                    excerpt,
                    from_claude_code: true,
                });
            }
        }
        shown.sort_by_key(|s| std::cmp::Reverse(s.bookmark.added_at));
        Ok(shown)
    }

    /// Where the thread shows a bookmarked answer. Reads the transcript: off the main thread.
    pub fn bookmark_place(
        &self,
        session_id: &str,
        uuid: &str,
    ) -> Result<Option<chat_tools::search::SearchHit>, String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        lock(&self.shared.links)
            .place(&path, cwd.as_deref(), uuid)
            .map_err(|e| tr!("Conversation illisible : {0}", e))
    }

    // « Ponctuelle » (`one_off`)

    /// « Marquer ponctuelle » (`true`) or « Remettre dans Non classé » (`false`) on a session
    /// no workspace covers. The apps are told.
    pub fn set_session_one_off(&self, session_id: &str, one_off: bool) -> Result<(), String> {
        {
            let state = self.shared.lock();
            one_off::mark(
                state.engine.store(),
                session_id,
                one_off,
                state.engine.home(),
            )
            .map_err(one_off_error)?;
        }
        self.shared.notify();
        Ok(())
    }

    /// « Toujours ponctuel dans ce dossier » on a session: its folder joins « Dossiers
    /// ponctuels », and every session started there is one-off. Returns the folder.
    pub fn keep_folder_one_off(&self, session_id: &str) -> Result<PathBuf, String> {
        let folder = {
            let state = self.shared.lock();
            one_off::keep_folder_of(state.engine.store(), session_id).map_err(one_off_error)?
        };
        self.shared.notify();
        Ok(folder)
    }

    /// Takes a folder out of « Dossiers ponctuels »: its sessions go back to « Non classé ».
    pub fn remove_one_off_folder(&self, folder: &Path) -> Result<(), String> {
        let removed = {
            let state = self.shared.lock();
            one_off::remove_folder(state.engine.store(), folder).map_err(internal)?
        };
        if !removed {
            return Err(tr!(
                "{0} n'est plus dans les dossiers ponctuels.",
                crate::present::tilde(&folder.to_string_lossy())
            ));
        }
        self.shared.notify();
        Ok(())
    }

    /// « Dossiers ponctuels » and the scratch folder (Réglages › Workspaces).
    pub fn one_off_settings(&self) -> Result<one_off::Settings, String> {
        let state = self.shared.lock();
        one_off::settings(state.engine.store(), state.engine.home()).map_err(internal)
    }

    /// The scratch folder of « Sans workspace » (`~/…` stands for the home folder; empty: the
    /// default, `~/Mirador`). Returns the folder now in use; errors are sentences.
    pub fn set_scratch_folder(&self, text: Option<&str>) -> Result<PathBuf, String> {
        let folder = {
            let state = self.shared.lock();
            one_off::set_scratch_folder(state.engine.store(), text, state.engine.home())
                .map_err(one_off_error)?
        };
        self.shared.notify();
        Ok(folder)
    }

    /// The scratch folder, created if it does not exist yet: « Sans workspace » starts there.
    pub fn ready_scratch_folder(&self) -> Result<PathBuf, String> {
        let state = self.shared.lock();
        one_off::ready_scratch_folder(state.engine.store(), state.engine.home())
            .map_err(one_off_error)
    }

    /// The scratch folder, as set (it may not exist yet).
    pub fn scratch_folder(&self) -> Result<PathBuf, String> {
        let state = self.shared.lock();
        one_off::scratch_folder(state.engine.store(), state.engine.home()).map_err(internal)
    }

    /// Replaces a workspace's tags (cleaned by the store).
    pub fn set_workspace_tags(&self, id: i64, tags: Vec<String>) -> Result<(), String> {
        self.shared.set_workspace_tags(id, &tags)
    }

    /// Renames the tag `from` to `to` on every workspace carrying it (see
    /// [`Store::rename_tag`]). A name that cleans to nothing is refused with a sentence. Returns
    /// how many workspaces changed; the app is told when one did.
    pub fn rename_tag(&self, from: &str, to: &str) -> Result<usize, String> {
        if crate::tags::clean(to).is_none() {
            return Err(tr!("Le nom ne peut pas être vide.").to_string());
        }
        self.shared.change_tags(|store| store.rename_tag(from, to))
    }

    /// Takes the tag `name` off every workspace. Returns how many changed; the app is told when
    /// one did.
    pub fn delete_tag(&self, name: &str) -> Result<usize, String> {
        self.shared.change_tags(|store| store.delete_tag(name))
    }

    /// Every workspace of the registry, the ignored ones too (the snapshot leaves them out).
    pub fn all_workspaces(&self) -> Result<Vec<Workspace>, String> {
        self.shared.workspaces()
    }

    /// « Ouvrir dans Cursor » on a workspace: its `.code-workspace`, else its first folder, in
    /// the editor of its latest session (else the one chosen in Réglages). Waits for the
    /// editor: call it off the main thread.
    pub fn open_workspace(&self, id: i64) -> Result<(), String> {
        let workspace = self
            .shared
            .lock()
            .engine
            .store()
            .workspace(id)
            .map_err(internal)?
            .ok_or_else(|| tr!("Workspace n° {0} introuvable.", id))?;
        let editor = self.editor_for_workspace(id);
        launcher::open_workspace(&editor, &workspace.open_target()).map_err(|e| e.to_string())
    }

    /// Opens one of the workspace's folders alone in its editor: the window already open on it
    /// comes back, instead of a new window for the whole `.code-workspace`.
    pub fn open_workspace_folder(&self, id: i64, folder: &std::path::Path) -> Result<(), String> {
        let workspace = self
            .shared
            .lock()
            .engine
            .store()
            .workspace(id)
            .map_err(internal)?
            .ok_or_else(|| tr!("Workspace n° {0} introuvable.", id))?;
        if !workspace.folders.iter().any(|f| f == folder) {
            return Err(tr!(
                "{0} ne fait pas partie du workspace {1}.",
                folder.display(),
                workspace.name
            ));
        }
        let editor = self.editor_for_workspace(id);
        launcher::open_workspace(&editor, folder).map_err(|e| e.to_string())
    }

    pub fn detect(&self) -> Result<Vec<Workspace>, String> {
        self.shared.detect_and_store().map_err(internal)?;
        self.shared.workspaces()
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>, String> {
        self.shared
            .lock()
            .engine
            .store()
            .setting(key)
            .map_err(internal)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        self.shared
            .lock()
            .engine
            .store()
            .set_setting(key, value)
            .map_err(internal)
    }

    /// The app's settings (« Réglages »), defaults filled in.
    pub fn app_settings(&self) -> Result<AppSettings, String> {
        settings::load(self.shared.lock().engine.store()).map_err(internal)
    }

    /// Checks and saves the settings, then tells the listener. Returns what was saved (values
    /// brought back into range). Errors are sentences to show as they are.
    pub fn update_app_settings(&self, new: AppSettings) -> Result<AppSettings, String> {
        let new = new.validated()?;
        settings::save(self.shared.lock().engine.store(), &new).map_err(internal)?;
        crate::i18n::apply(new.language);
        self.shared.apply_currency();
        if self.shared.fetch_rates {
            // Another currency than the dollar, chosen for the first time: its rate at once.
            let shared = Arc::clone(&self.shared);
            thread::spawn(move || shared.fetch_rates_if_older(currency::RATES_MAX_AGE_MS));
        }
        if new.usage_from_claude_code {
            // Switched on: ask at the next round rather than after the full delay.
            lock(&self.shared.usage_probe).asked_at = None;
        }
        self.shared
            .show_codex
            .store(new.show_codex_sessions, Ordering::Relaxed);
        if !new.auto_updated_tools.is_empty() {
            // Switched on for a tool with a version already waiting: at once.
            let shared = Arc::clone(&self.shared);
            thread::spawn(move || shared.update_tools_alone());
        }
        self.shared.notify();
        Ok(new)
    }

    /// Follows the versions of the AI tools (`tool_updates`) in a thread of its own, once: the
    /// last ones published every 6 h, and the update of those the user set to « Automatique ».
    /// For the app that shows them.
    pub fn follow_tool_updates(&self) {
        if !self.shared.following_tools.swap(true, Ordering::AcqRel) {
            self.shared.watch_tools();
        }
    }

    pub fn tool_versions(&self) -> Vec<ToolVersion> {
        self.shared.tool_updates.versions()
    }

    /// Reads the versions again, the user looking. Blocks: off the interface's thread.
    pub fn check_tool_updates(&self) {
        self.shared.check_tools(LATEST_SHOWN_MAX_AGE_MS, true);
    }

    /// « Mettre à jour » : the tool's own update, in a thread of its own. The listener is told
    /// when it starts and when it ends.
    pub fn update_tool(&self, id: &str) -> Result<(), String> {
        let tool = tool_updates::tool(id).ok_or(tr!("Cet outil est inconnu."))?;
        let shared = Arc::clone(&self.shared);
        thread::Builder::new()
            .name("mirador-tool-update".into())
            .spawn(move || shared.update_tool(tool))
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// Tells the listener that something it shows changed outside the server's own state (a
    /// Claude Code settings file, for instance).
    pub fn notify_change(&self) {
        self.shared.notify();
    }

    /// « À valider » of every project not hidden, with the ticks, the file last written first.
    /// Forgets the ticks whose item left its file; a missing file keeps its own (another branch
    /// may be checked out).
    pub fn validations(&self) -> Result<Vec<crate::wrap_up::FolderValidation>, String> {
        use crate::wrap_up;
        let snapshot = self.snapshot()?;
        let folders = wrap_up::shown_folders(&snapshot.workspaces);
        let ticked = self
            .shared
            .lock()
            .engine
            .store()
            .ticked_items()
            .map_err(internal)?;
        let mut stale: Vec<(PathBuf, Vec<String>)> = Vec::new();
        let mut validations = Vec::new();
        for (workspace_id, folder) in folders {
            let Some(status) = self.project_status(&folder) else {
                continue;
            };
            let ticks = ticked.get(&folder);
            if let Some(ticks) = ticks {
                stale.push((folder.clone(), wrap_up::stale_ticks(&status, ticks)));
            }
            let items = wrap_up::validation_items(&status, ticks);
            if !items.is_empty() {
                validations.push(wrap_up::FolderValidation {
                    reply_session: wrap_up::last_session_in(&snapshot.sessions, &folder)
                        .map(|session| session.session_id.clone()),
                    workspace_id,
                    folder,
                    updated_at: status.updated_at,
                    items,
                });
            }
        }
        let state = self.shared.lock();
        for (folder, key) in stale
            .iter()
            .flat_map(|(folder, keys)| keys.iter().map(move |key| (folder, key)))
        {
            state
                .engine
                .store()
                .untick_item(folder, key)
                .map_err(internal)?;
        }
        drop(state);
        validations.sort_by_key(|v| std::cmp::Reverse(v.updated_at));
        Ok(validations)
    }

    /// Ticks (`true`) or unticks an item of a folder's « À valider »: kept in Mirador's base,
    /// the `STATUS.md` is not written. The apps are told.
    pub fn set_validated(&self, folder: &Path, item: &str, validated: bool) -> Result<(), String> {
        let key = crate::wrap_up::item_key(item);
        let changed = {
            let state = self.shared.lock();
            let store = state.engine.store();
            if validated {
                store.tick_item(folder, &key, now_ms())
            } else {
                store.untick_item(folder, &key)
            }
            .map_err(internal)?
        };
        if changed {
            self.shared.notify();
        }
        Ok(())
    }

    /// « Non publié » : the work git still holds in the projects not hidden, the repository
    /// last touched first. Runs git in each: call it off the main thread.
    pub fn work_left(&self) -> Result<Vec<crate::wrap_up::RepositoryWork>, String> {
        if !crate::git_state::is_available() {
            return Err(tr!("Git n’est pas installé.").to_string());
        }
        let (ids, folders): (Vec<i64>, Vec<PathBuf>) =
            crate::wrap_up::shown_folders(&self.snapshot()?.workspaces)
                .into_iter()
                .unzip();
        let states = crate::git_state::read_all(&folders);
        Ok(crate::wrap_up::repositories_left(
            ids.into_iter().zip(states),
        ))
    }

    /// The user's open pull requests on GitHub in the projects not hidden, each with its
    /// workspace, the last updated first; `None` when GitHub cannot be asked (no `gh`, signed
    /// out, offline). Asks GitHub: call it off the main thread.
    pub fn pull_requests(&self) -> Result<Option<Vec<crate::wrap_up::ProjectPullRequest>>, String> {
        let folders = crate::wrap_up::shown_folders(&self.snapshot()?.workspaces);
        if !crate::git_state::is_available() {
            return Ok(None);
        }
        let Some(open) = crate::pull_requests::read() else {
            return Ok(None);
        };
        let mut projects: HashMap<String, (i64, PathBuf)> = HashMap::new();
        for (workspace_id, folder) in folders {
            if let Some(repository) = crate::git_state::github_repository(&folder) {
                projects.entry(repository).or_insert((workspace_id, folder));
            }
        }
        Ok(Some(
            open.into_iter()
                .filter_map(|pull_request| {
                    let (id, folder) = projects.get(&pull_request.repository)?;
                    Some(crate::wrap_up::ProjectPullRequest {
                        workspace_id: *id,
                        folder: folder.clone(),
                        pull_request,
                    })
                })
                .collect(),
        ))
    }

    /// `<folder>/STATUS.md`, as last read when that is recent (`project_status::StatusCache`):
    /// the files of the workspaces at work are watched, the others looked at every 10 s at most.
    pub fn project_status(&self, folder: &Path) -> Option<project_status::ProjectStatus> {
        lock(&self.shared.project_status).get(folder, now_ms(), project_status::STATUS_MAX_AGE_MS)
    }

    // « Sessions sans éditeur » : « Lancer » starts Claude Code in a terminal Mirador owns.

    /// The Claude Code sessions Mirador runs in its own terminals.
    pub fn hosted(&self) -> &hosted::HostedSessions {
        &self.shared.hosted
    }

    /// The terminals the user opened beside their sessions.
    pub fn terminals(&self) -> &crate::terminals::Terminals {
        &self.shared.terminals
    }

    /// The sessions Mirador runs whose Claude works or waits for the user (« En cours »,
    /// « En attente ») : what quitting Mirador would cut short, so it asks first. Those resting
    /// at their prompt are left out: stopping them loses nothing, their conversation is kept.
    pub fn hosted_at_work(&self) -> Vec<String> {
        let running = self.shared.hosted.running();
        if running.is_empty() {
            return running;
        }
        let Ok(snapshot) = self.snapshot() else {
            return running;
        };
        running
            .into_iter()
            .filter(|id| {
                snapshot.session(id).is_none_or(|session| {
                    matches!(session.state, SessionState::Running | SessionState::Waiting)
                })
            })
            .collect()
    }

    /// The sessions at work that quitting Mirador would stop ([`ServerHandle::hosted_at_work`]
    /// less the kept ones, which go on): with keepers, none.
    pub fn hosted_lost_on_quit(&self) -> Vec<String> {
        self.hosted_at_work()
            .into_iter()
            .filter(|id| !self.shared.hosted.survives(id))
            .collect()
    }

    /// From now on the sessions' terminals are held by keepers (`program keeper`, the app's own
    /// `mirador-hook`), so they go on when Mirador quits or updates; the sessions kept while
    /// Mirador was closed are taken up again. macOS and Linux; nothing changes elsewhere.
    pub fn keep_hosted_sessions(&self, program: PathBuf) {
        let dir = crate::paths::kept_dir();
        self.shared.terminals.keep_with(hosted::Keeping {
            program: program.clone(),
            dir: dir.join("terminals"),
        });
        self.shared
            .hosted
            .keep_with(hosted::Keeping { program, dir });
        self.shared.notify();
    }

    /// Starts Claude Code in `folder` with the user's first message, in a terminal Mirador
    /// owns, with the model and the effort they picked; returns the session id. The session is listed at once (« En cours »), before a hook
    /// or its transcript tells of it, and remembered as Mirador's. Reads the login environment
    /// the first time: call it off the interface's thread. Errors are sentences.
    pub fn start_hosted_session(
        &self,
        folder: &Path,
        prompt: &str,
        choice: &chat_tools::compose::SessionChoice,
    ) -> Result<String, String> {
        let prompt = crate::follow_up::validate_with(prompt, |text| {
            chat_tools::commands::sendable(text, Some(folder))
        })
        .map_err(|e| e.to_string())?;
        let settings = self.app_settings().map_err(internal)?;
        let account = session_accounts::chosen(choice, &settings)?;
        // The key first: without it, nothing starts, and nothing falls back to the subscription.
        let key = match &account {
            Some(account) => Some(self.session_key(account)?),
            None => None,
        };
        let mut spawn =
            hosted::command::claude_spawn(folder, &prompt, choice).map_err(|e| e.to_string())?;
        if let (Some(account), Some(key)) = (&account, &key) {
            account.pay(&mut spawn, key)?;
            let state = self.shared.lock();
            hosted::history::remember_account(state.engine.store(), &spawn.session_id, account)
                .map_err(internal)?;
        }
        self.host(spawn, &prompt)
    }

    /// The keys that can pay for a session, from the app: without them, only the subscription.
    pub fn use_api_keys(&self, keys: Arc<ApiKeys>) {
        let _ = self.shared.session_keys.set(keys);
    }

    /// A new session with `choice` needs a key: `use_api_keys` first.
    pub fn needs_key(&self, choice: &chat_tools::compose::SessionChoice) -> bool {
        self.app_settings()
            .is_ok_and(|settings| session_accounts::chosen(choice, &settings) != Ok(None))
    }

    /// The key a session of Mirador's was started with; `None`: the subscription.
    pub fn session_account(&self, session_id: &str) -> Option<SessionAccount> {
        self.session_accounts().remove(session_id)
    }

    /// Every session of Mirador's paid with a key, by session id.
    pub fn session_accounts(&self) -> std::collections::BTreeMap<String, SessionAccount> {
        hosted::history::accounts(self.shared.lock().engine.store()).unwrap_or_default()
    }

    /// Read from the keychain the first time: off the interface's thread.
    fn session_key(&self, account: &SessionAccount) -> Result<String, String> {
        let provider = session_accounts::provider(&account.provider)
            .ok_or_else(|| tr!("Compte inconnu : {0}", account.provider))?;
        match self
            .shared
            .session_keys
            .get()
            .map(|keys| keys.key(provider))
        {
            Some(Ok(Some(key))) => Ok(key),
            Some(Err(error)) => Err(error),
            Some(Ok(None)) | None => Err(tr!(
                "Aucune clé {0} : elle s'enregistre dans Réglages › Clés API.",
                provider.name()
            )),
        }
    }

    /// Everything to resume a conversation, paid as it was started, with the effort it had.
    fn resume_spawn(
        &self,
        folder: &Path,
        session_id: &str,
        mode: Option<crate::model::PermissionMode>,
    ) -> Result<hosted::Spawn, String> {
        let (_, effort) = self
            .conversation_model_parts(session_id)
            .unwrap_or_default();
        // Claude Code takes up the model of the last answer, not one picked since. Read on its own:
        // in the expression below, the lock would still be held when the others take it.
        let model = lock(&self.shared.live_choices)
            .get(session_id)
            .and_then(|live| live.model.clone());
        let choice = chat_tools::compose::SessionChoice {
            model,
            effort,
            ultracode: Some(self.conversation_ultracode(session_id)),
            permission_mode: mode,
            ..Default::default()
        };
        let account = self.session_account(session_id);
        let key = match &account {
            Some(account) => Some(self.session_key(account)?),
            None => None,
        };
        let mut spawn = hosted::command::claude_resume_spawn(folder, session_id, &choice)
            .map_err(|e| e.to_string())?;
        if let (Some(account), Some(key)) = (&account, &key) {
            account.pay(&mut spawn, key)?;
        }
        Ok(spawn)
    }

    /// « Continuer dans Mirador » : the conversation of an editor goes on in a terminal Mirador
    /// owns (`claude --resume <id>`, same id, same transcript). The editor's tab holding it is
    /// asked to leave first, only when Claude neither works nor waits there; a terminal or
    /// another program holding it is left alone (`hosted::takeover`). Blocks a few seconds at
    /// most: call it off the interface's thread. Errors are sentences.
    pub fn continue_in_mirador(&self, session_id: &str) -> Result<(), String> {
        if self.shared.hosted.is_running(session_id) {
            return Ok(());
        }
        let session = self
            .shared
            .lock()
            .engine
            .store()
            .session(session_id)
            .map_err(internal)?
            .ok_or_else(|| tr!("Session introuvable.").to_string())?;
        refuse_read_only(session.agent)?;
        let held = self.shared.holders_elsewhere(session_id);
        let leaving = hosted::takeover::to_release(&held).map_err(|e| e.to_string())?;
        // Everything that can fail is checked before the editor's tab is asked to leave.
        let spawn = self.resume_spawn(&session.cwd, session_id, session.mode)?;
        for pid in leaving {
            if !live_sessions::ask_to_leave(pid, hosted::STOP_GRACE) {
                return Err(hosted::takeover::TakeoverError::NotReleased.to_string());
            }
        }
        if !self.shared.holders_elsewhere(session_id).is_empty() {
            return Err(hosted::takeover::TakeoverError::NotReleased.to_string());
        }
        self.shared.hosted.start(spawn).map_err(|e| e.to_string())?;
        self.shared.reopen_session(session_id, None);
        self.shared.notify();
        Ok(())
    }

    /// Another permission mode for a session running in Mirador, on the user's click: in its
    /// terminal, while Claude works or rests (`hosted::live`). Claude Code offers « Accès complet »
    /// there only to a session started in it: for the others the process stops between two turns,
    /// then resumes the same conversation; likewise for a screen that is not recognised. Refused
    /// while a request waits. A few seconds at most: off the interface's thread. Errors are sentences.
    pub fn change_hosted_mode(
        &self,
        session_id: &str,
        mode: crate::model::PermissionMode,
    ) -> Result<(), String> {
        if !self.shared.hosted.is_running(session_id) {
            return Err(tr!("La session ne tourne pas dans Mirador.").to_string());
        }
        let session = self
            .shared
            .lock()
            .engine
            .store()
            .session(session_id)
            .map_err(internal)?
            .ok_or_else(|| tr!("Session introuvable.").to_string())?;
        let has_dialog = self
            .shared
            .hosted
            .status(session_id)
            .is_some_and(|status| status.dialog.is_some());
        if has_dialog || session.state == SessionState::Waiting {
            return Err(answer_first());
        }
        match self.shared.hosted.change_mode(session_id, mode) {
            Ok(()) => {
                self.shared.set_mode(session_id, mode);
                self.shared.notify();
                return Ok(());
            }
            Err(error) if session.state == SessionState::Running => {
                return Err(if mode == crate::model::PermissionMode::FullAccess {
                    chat_tools::compose::full_access_after_turn()
                } else {
                    error.to_string()
                });
            }
            Err(_) => {}
        }
        // Everything that can fail is checked before the process stops.
        let spawn = self.resume_spawn(&session.cwd, session_id, Some(mode))?;
        self.restart_hosted(spawn, mode)
    }

    /// Another model, effort or Ultracode for a session running in Mirador, on the user's click,
    /// while Claude works or rests (`hosted::live`): for this session only, from its next request to
    /// the model. Refused while a request waits. About a second: off the interface's thread. Errors
    /// are sentences.
    pub fn change_hosted_choice(
        &self,
        session_id: &str,
        choice: &chat_tools::compose::SessionChoice,
    ) -> Result<(), String> {
        use chat_tools::compose::SessionChoice;
        if let Some(reason) = self.fixed_model(session_id) {
            return Err(reason);
        }
        if self.hook_waits(session_id) {
            return Err(answer_first());
        }
        let hosted = &self.shared.hosted;
        if choice.model.is_some() || choice.effort.is_some() {
            let picked = SessionChoice {
                model: choice.model.clone(),
                effort: choice.effort.clone(),
                ..SessionChoice::default()
            };
            hosted
                .change_choice(session_id, &picked)
                .map_err(|e| e.to_string())?;
            let mut live = lock(&self.shared.live_choices);
            let live = live.entry(session_id.to_string()).or_default();
            live.model = picked.model.or(live.model.take());
            live.effort = picked.effort.or(live.effort.take());
        }
        if choice.ultracode.is_some() {
            let picked = SessionChoice {
                ultracode: choice.ultracode,
                ..SessionChoice::default()
            };
            hosted
                .change_choice(session_id, &picked)
                .map_err(|e| e.to_string())?;
            lock(&self.shared.live_choices)
                .entry(session_id.to_string())
                .or_default()
                .ultracode = choice.ultracode;
        }
        self.shared.notify();
        Ok(())
    }

    /// Why a session running in Mirador keeps the model and the effort it was started with: another
    /// provider than Anthropic answers to Claude Code's names with models of its own.
    pub fn fixed_model(&self, session_id: &str) -> Option<String> {
        let account = self.session_account(session_id)?;
        let provider = session_accounts::provider(&account.provider)?;
        (provider != crate::api_keys::Provider::Anthropic)
            .then(|| chat_tools::compose::fixed_model_help(provider.name()))
    }

    /// What « Accès complet » would mean for this session, where it works (a copy or not).
    pub fn full_access_notice(&self, session_id: &str) -> String {
        let folder = self.shared.lock().engine.store().session(session_id);
        let folder = folder.ok().flatten().map(|session| session.cwd);
        crate::permission_modes::full_access_notice(
            folder.is_some_and(|folder| self.copy_holding(&folder).is_some()),
        )
    }

    /// Stops the hosted session of `spawn`, then starts `spawn` in its place (its conversation
    /// resumed in `mode`; a harmless stand-in in the tests): the session never shows as ended.
    pub fn restart_hosted(
        &self,
        spawn: hosted::Spawn,
        mode: crate::model::PermissionMode,
    ) -> Result<(), String> {
        let session_id = &spawn.session_id.clone();
        lock(&self.shared.changing_mode).insert(session_id.to_string());
        let stopped = self.shared.hosted.stop(session_id, hosted::STOP_GRACE);
        if let Err(error) = stopped {
            // Its end, when it comes, is one like any other.
            lock(&self.shared.changing_mode).remove(session_id);
            return Err(error.to_string());
        }
        let started = self.shared.hosted.start(spawn);
        match &started {
            Ok(()) => self.shared.reopen_session(session_id, Some(mode)),
            // Stopped and not back: « Continuer dans Mirador » takes it up again.
            Err(_) => self.shared.close_hosted_session(session_id, false),
        }
        self.shared.notify();
        started.map_err(|e| e.to_string())
    }

    /// Starts `spawn` as a hosted session (Claude Code; a harmless stand-in in the tests),
    /// lists it at once with `prompt` as its title, and remembers it as Mirador's.
    pub fn host(&self, spawn: hosted::Spawn, prompt: &str) -> Result<String, String> {
        let session_id = spawn.session_id.clone();
        let cwd = spawn.cwd.clone();
        let mode = hosted::command::mode_in(&spawn.args);
        self.shared.hosted.start(spawn).map_err(|e| e.to_string())?;
        self.shared
            .record_hosted_start(&session_id, &cwd, prompt, mode);
        self.shared.notify();
        Ok(session_id)
    }

    /// A request of this session still waits on its hook (in its reveal delay or not): the
    /// same permission prompt in its terminal is answered on the hook's card
    /// (`hosted::waiting::held_by_hook`).
    pub fn hook_waits(&self, session_id: &str) -> bool {
        hook_waits(self.shared.lock().engine.store(), session_id)
    }

    /// Every session Mirador started, running or stopped (remembered across runs).
    pub fn hosted_history(&self) -> BTreeSet<String> {
        hosted::history::list(self.shared.lock().engine.store()).unwrap_or_default()
    }

    /// Reads the transcripts that changed now, instead of waiting for the next round (every
    /// 10 s). Returns whether a session shown changed; the listener is told then.
    pub fn scan_transcripts(&self) -> bool {
        let changed = self.shared.scan_transcripts();
        if changed {
            self.shared.notify();
        }
        changed
    }

    /// Each session's tokens (subagents included), by session id, as last read from the
    /// transcripts (every 3 s).
    pub fn session_tokens(&self) -> HashMap<String, SessionTokens> {
        lock(&self.shared.tokens).clone()
    }

    /// A session's tokens, read from its transcript when it is older than those read every 3 s.
    /// Call it off the main thread. `None` without a transcript.
    pub fn tokens_of(&self, session_id: &str) -> Option<SessionTokens> {
        if let Some(tokens) = lock(&self.shared.tokens).get(session_id) {
            return Some(tokens.clone());
        }
        let (path, _) = self.transcript_of(session_id).ok()?;
        Some(lock(&self.shared.older_token_meter).update(&path).0)
    }

    /// Each session's minutes of work of the last two days (subagents included), by session id,
    /// as last read from the transcripts (every 3 s). Never waits for the transcripts.
    pub fn day_activity(&self) -> HashMap<String, Vec<ActivityMinute>> {
        lock(&self.shared.activity).clone()
    }

    /// « Activité »: reads the transcripts that changed into the history now, in the background
    /// (the page asks when it opens). Nothing when a sync runs already. The listener is told
    /// when the history grew, and when a sync shown as running ends.
    pub fn refresh_recap(&self) {
        if self.shared.recap_syncing.swap(true, Ordering::AcqRel) {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let spawned = thread::Builder::new()
            .name("mirador-recap-now".into())
            .spawn(move || shared.sync_recap_claimed());
        if let Err(error) = spawned {
            self.shared.recap_syncing.store(false, Ordering::Release);
            eprintln!("mirador: cannot read the activity history: {error}");
        }
    }

    /// True while a sync of the history runs (« Activité » may still grow). The sync then tells
    /// the listener when it ends.
    pub fn recap_syncing(&self) -> bool {
        if !self.shared.recap_syncing.load(Ordering::SeqCst) {
            return false;
        }
        self.shared
            .recap_shown_syncing
            .store(true, Ordering::SeqCst);
        // Ended meanwhile, before it could see the mark: it is over.
        self.shared.recap_syncing.load(Ordering::SeqCst)
    }

    /// Why the last request to Claude Code for the usage limits gave nothing; `None` when it
    /// worked or was not made.
    pub fn usage_probe_error(&self) -> Option<String> {
        lock(&self.shared.usage_probe)
            .error
            .as_ref()
            .map(ToString::to_string)
    }

    /// The chat's list: the sessions of the last 7 days, most recent first.
    pub fn conversations(&self) -> Result<Vec<conversation::Conversation>, String> {
        let snapshot = self.shared.snapshot()?;
        let previews = self.shared.previews();
        Ok(conversation::list(&snapshot, |id| {
            previews.get(id).cloned()
        }))
    }

    /// Every conversation known, past the 7 days of the list, with the transcripts by session.
    #[allow(clippy::type_complexity)]
    fn every_conversation(
        &self,
    ) -> Result<(Vec<conversation::Conversation>, HashMap<String, PathBuf>), String> {
        let mut snapshot = {
            let state = self.shared.lock();
            state.engine.snapshot_since(0, now_ms()).map_err(internal)?
        };
        self.shared.hide_codex(&mut snapshot);
        snapshot.bookmarked = self.shared.snapshot()?.bookmarked;
        let previews = self.shared.previews();
        let mut transcripts: HashMap<String, PathBuf> =
            self.shared.recent_files().into_iter().collect();
        for session in &snapshot.sessions {
            if let Some(path) = session.transcript_path.as_ref().filter(|p| p.is_file()) {
                transcripts.insert(session.session_id.clone(), path.clone());
            }
        }
        let list = conversation::list(&snapshot, |id| previews.get(id).cloned());
        Ok((list, transcripts))
    }

    /// One conversation, whatever its age: a tab kept open, a bookmark's. `None` when Mirador
    /// does not know the session.
    pub fn conversation(
        &self,
        session_id: &str,
    ) -> Result<Option<conversation::Conversation>, String> {
        let (list, _) = self.every_conversation()?;
        Ok(list.into_iter().find(|c| c.session_id == session_id))
    }

    /// « Rechercher une conversation » : the conversations matching `query`, by their title,
    /// their project or their messages, past the 7 days of the list too. Reads the transcripts
    /// (about a second the first time): call it off the main thread.
    pub fn search_conversations(
        &self,
        query: &str,
    ) -> Result<Vec<crate::conversation_search::ConversationMatch>, String> {
        let (list, transcripts) = self.every_conversation()?;
        Ok(self
            .shared
            .conversation_index
            .search(list, &transcripts, query))
    }

    /// The last `limit` messages of a session, oldest first, read from its transcript. Reads
    /// files: call it off the main thread.
    pub fn conversation_messages(
        &self,
        session_id: &str,
        limit: usize,
    ) -> Result<Vec<conversation::ChatMessage>, String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        lock(&self.shared.messages)
            .read(&path, cwd.as_deref(), limit)
            .map_err(|e| tr!("Conversation illisible : {0}", e))
    }

    /// « Opus 5.5 · effort très élevé »: the model and the effort of the session's latest
    /// answer, from its transcript; `None` when it does not tell. Reads files.
    pub fn conversation_model(&self, session_id: &str) -> Result<Option<String>, String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        let mut reader = lock(&self.shared.messages);
        reader
            .read(&path, cwd.as_deref(), 50)
            .map_err(|e| tr!("Conversation illisible : {0}", e))?;
        let told = reader.model_of(&path);
        drop(reader);
        let (model, effort) = self.shared.with_live_choice(session_id, told);
        Ok(conversation::model_line(
            model.as_deref(),
            effort.as_deref(),
        ))
    }

    /// « Ultracode » was turned on in the session, as far as its transcript tells. After
    /// [`Self::conversation_model_parts`], which reads it.
    pub fn conversation_ultracode(&self, session_id: &str) -> bool {
        let live = lock(&self.shared.live_choices)
            .get(session_id)
            .and_then(|live| live.ultracode);
        live.unwrap_or_else(|| {
            self.transcript_of(session_id)
                .is_ok_and(|(path, _)| lock(&self.shared.messages).ultracode_of(&path))
        })
    }

    /// The model id and the effort of the session's latest answer, from its transcript
    /// (`claude-opus-5-5`, `xhigh`), or the model's name once `/model` changed it. Reads files.
    pub fn conversation_model_parts(
        &self,
        session_id: &str,
    ) -> Result<(Option<String>, Option<String>), String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        let mut reader = lock(&self.shared.messages);
        reader
            .read(&path, cwd.as_deref(), 50)
            .map_err(|e| tr!("Conversation illisible : {0}", e))?;
        let told = reader.model_of(&path);
        drop(reader);
        Ok(self.shared.with_live_choice(session_id, told))
    }

    /// « Liens et fichiers » of a session, from its transcript: read whole the first time,
    /// then only what was appended. Reads files: call it off the main thread.
    pub fn conversation_links(
        &self,
        session_id: &str,
        filter: chat_tools::links::LinkFilter,
    ) -> Result<chat_tools::links::ConversationLinks, String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        lock(&self.shared.links)
            .read(&path, cwd.as_deref(), filter)
            .map_err(|e| tr!("Conversation illisible : {0}", e))
    }

    /// « Modifications » of a session: the files Claude changed, from its transcript. Reads
    /// files: call it off the main thread.
    pub fn conversation_changes(
        &self,
        session_id: &str,
    ) -> Result<chat_tools::changes::ConversationChanges, String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        lock(&self.shared.links)
            .changes(&path, cwd.as_deref())
            .map_err(|e| tr!("Conversation illisible : {0}", e))
    }

    /// The agents and the background tasks of a session, those at work first. Reads its transcript
    /// and its agents' files (whole the first time, then only what was appended): call it off the
    /// main thread.
    pub fn session_tasks(&self, session_id: &str) -> Result<SessionTasks, String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        self.shared
            .read_tasks(session_id, &path, cwd.as_deref())
            .map(SessionTasks::arrange)
    }

    /// One agent or task of a session, and what it did: an agent's last `limit` messages, or the
    /// end of what a command printed. Reads files: call it off the main thread.
    pub fn session_task_content(
        &self,
        session_id: &str,
        task_id: &str,
        limit: usize,
    ) -> Result<(SessionTask, TaskContent), String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        let task = self
            .shared
            .read_tasks(session_id, &path, cwd.as_deref())?
            .into_iter()
            .find(|task| task.id == task_id)
            .ok_or_else(|| tr!("Cette tâche n’est plus dans la session.").to_string())?;
        let unreadable = |e: std::io::Error| tr!("Conversation illisible : {0}", e);
        let content = if task.kind == TaskKind::Agent {
            let file = lock(&self.shared.tasks)
                .agent_file(&path, task_id)
                .map_err(unreadable)?;
            TaskContent::Messages(match file {
                Some(file) => lock(&self.shared.agent_messages)
                    .read(&file, cwd.as_deref(), limit)
                    .map_err(unreadable)?,
                None => Vec::new(),
            })
        } else {
            let file = lock(&self.shared.tasks)
                .output_file(&path, task_id)
                .map_err(unreadable)?;
            let output = file.and_then(|mut file| TaskOutput::read(&mut file).ok());
            TaskContent::Output(output.unwrap_or(TaskOutput {
                missing: true,
                ..TaskOutput::default()
            }))
        };
        Ok((task, content))
    }

    /// What each live session has at work (« 3 agents, 1 commande »), by session id, as last read
    /// from its files (every 3 s; the listener is told when it changes). Sessions with nothing at
    /// work are left out. Never waits for a file.
    pub fn tasks_at_work(&self) -> HashMap<String, AtWork> {
        lock(&self.shared.tasks_at_work).clone()
    }

    /// « À relire » : the review of a session's work (request, report, checks, files), from its
    /// transcript. Reads files: call it off the main thread.
    pub fn review_sheet(
        &self,
        session_id: &str,
        scope: crate::review_sheet::ReviewScope,
    ) -> Result<crate::review_sheet::ReviewSheet, String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        let sheet = lock(&self.shared.work)
            .sheet(&path, cwd.as_deref(), scope)
            .map_err(|e| tr!("Conversation illisible : {0}", e))?;
        if scope != crate::review_sheet::ReviewScope::Copy {
            return Ok(sheet);
        }
        // The conversation is still worth reading once the copy is gone.
        let changes = self
            .copy_of_session(session_id)
            .ok_or_else(|| tr!("Copie introuvable.").to_string())
            .and_then(|copy| self.copy_changes(&copy.folder));
        Ok(match changes {
            Ok(changes) => sheet.with_copy(changes),
            Err(reason) => crate::review_sheet::ReviewSheet {
                copy_unread: Some(reason),
                ..sheet
            },
        })
    }

    /// « Rechercher dans la conversation » : the messages of a session holding `query`, over
    /// its whole transcript. Reads files: call it off the main thread.
    pub fn search_conversation(
        &self,
        session_id: &str,
        query: &str,
    ) -> Result<chat_tools::search::SearchResults, String> {
        let (path, cwd) = self.transcript_of(session_id)?;
        lock(&self.shared.links)
            .search(&path, cwd.as_deref(), query)
            .map_err(|e| tr!("Conversation illisible : {0}", e))
    }

    /// The files of `folder` matching `query`, for `@` in the chat (listed again after 30 s).
    /// Lists folders: call it off the main thread.
    pub fn workspace_files(
        &self,
        folder: &Path,
        query: &str,
        limit: usize,
    ) -> Vec<chat_tools::files::WorkspaceFile> {
        lock(&self.shared.files).search(folder, query, limit)
    }

    /// The folder a session works in, whatever its age; the first of its workspace's when that
    /// one is gone (a worktree removed since).
    pub fn session_folder(&self, session_id: &str) -> Option<PathBuf> {
        let folder = {
            let state = self.shared.lock();
            let session = state.engine.store().session(session_id).ok().flatten();
            session.map(|s| s.cwd)
        }
        .or_else(|| self.transcript_of(session_id).ok()?.1)?;
        if folder.is_dir() {
            return Some(folder);
        }
        let workspace_id = self.conversation(session_id).ok()??.workspace_id?;
        let snapshot = self.snapshot().ok()?;
        let workspace = snapshot.workspaces.iter().find(|w| w.id == workspace_id)?;
        workspace.folders.iter().find(|f| f.is_dir()).cloned()
    }

    /// A session's transcript and folder.
    fn transcript_of(&self, session_id: &str) -> Result<(PathBuf, Option<PathBuf>), String> {
        let session = self
            .shared
            .lock()
            .engine
            .store()
            .session(session_id)
            .map_err(internal)?;
        let agent = session.as_ref().map(|s| s.agent).unwrap_or_default();
        let from_store = session
            .as_ref()
            .and_then(|s| s.transcript_path.clone())
            .and_then(|path| match agent {
                _ if path.is_file() => Some(path),
                AgentKind::ClaudeCode => None,
                AgentKind::Codex => crate::codex::archived(&path),
            });
        let (path, cwd) = match from_store {
            Some(path) => (Some(path), session.map(|s| s.cwd)),
            None => {
                let scanner = lock(&self.shared.transcripts);
                match scanner.by_session(session_id) {
                    Some(t) => (Some(t.path.clone()), t.cwd.clone()),
                    None => (None, session.map(|s| s.cwd)),
                }
            }
        };
        let path = path.ok_or_else(|| match agent {
            AgentKind::ClaudeCode => {
                tr!("Conversation introuvable : Claude Code n'en a pas gardé le fil.").to_string()
            }
            other => tr!(
                "Conversation introuvable : {0} n'en a pas gardé le fil.",
                other.name()
            ),
        })?;
        Ok((path, cwd))
    }

    /// The plan's limits from the last status line; `None` when none was received, or every
    /// window has reset since.
    pub fn usage(&self) -> Option<usage::Usage> {
        let reading = usage::load(self.shared.lock().engine.store()).ok()??;
        usage::present(&reading, now_ms())
    }

    /// Runs `f` on the store, under the server's lock (Linear's links and routes). Keep it
    /// short: hook events wait for the lock.
    pub fn with_store<T>(&self, f: impl FnOnce(&Store) -> T) -> T {
        f(self.shared.lock().engine.store())
    }

    /// The workspace of a request's session, pending or not; `None` when the session is not
    /// attached to a workspace or the request is unknown.
    pub fn request_workspace(&self, request_id: i64) -> Result<Option<i64>, String> {
        let state = self.shared.lock();
        let store = state.engine.store();
        let Some(request) = store.request(request_id).map_err(internal)? else {
            return Ok(None);
        };
        Ok(store
            .session(&request.session_id)
            .map_err(internal)?
            .and_then(|session| session.workspace_id))
    }
}

/// The history's sync writes through the server's lock, a batch at a time.
impl recap::history::StoreAccess for Shared {
    fn with_store<T>(&self, f: impl FnOnce(&Store) -> T) -> T {
        f(self.lock().engine.store())
    }
}

/// A hook waiting for the user's decision.
struct Wait {
    request_id: i64,
    sender: Sender<Resolution>,
    receiver: Receiver<Resolution>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Lists the transcripts again every 10 s, in its own thread, until the server is gone.
    fn watch_transcripts(self: &Arc<Self>) {
        let shared = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("mirador-transcripts".into())
            .spawn(move || {
                while let Some(shared) = shared.upgrade() {
                    let scanned = shared.scan_transcripts();
                    let bookmarked = shared.read_bookmarks();
                    if scanned | shared.settle_reviews() | bookmarked {
                        shared.notify();
                    }
                    drop(shared);
                    thread::sleep(TRANSCRIPT_INTERVAL);
                }
            });
        if let Err(error) = spawned {
            eprintln!("mirador: cannot watch the transcripts: {error}");
        }
    }

    /// Reads Claude Code's bookmarks again (`bookmarks`), in the user folders of every VS Code
    /// editor Mirador knows (a folder that is not there costs nothing). Returns whether they
    /// changed.
    fn read_bookmarks(&self) -> bool {
        let editors = lock(&self.editors).clone();
        let dirs = crate::bookmarks::dirs(&self.detect.home, &editors);
        let found = lock(&self.bookmark_reader).read(&dirs);
        let mut kept = lock(&self.bookmarks);
        if *kept == found {
            return false;
        }
        *kept = found;
        true
    }

    /// Reads the tokens appended to the transcripts every 3 s, in its own thread: the first
    /// round reads the last 7 days (about 1 s for 1 GB), the next ones only what was appended.
    fn watch_tokens(self: &Arc<Self>) {
        let shared = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("mirador-tokens".into())
            .spawn(move || {
                while let Some(shared) = shared.upgrade() {
                    let changed = shared.read_tokens() | shared.read_tasks_at_work();
                    if shared.read_alerts() || changed {
                        shared.notify();
                    }
                    drop(shared);
                    thread::sleep(TOKENS_INTERVAL);
                }
            });
        if let Err(error) = spawned {
            eprintln!("mirador: cannot count the tokens: {error}");
        }
    }

    /// « Activité »: syncs the history of the transcripts 20 s after start (the first time, the
    /// whole of Claude Code's folder, gently), then every 10 min, in its own thread.
    fn watch_recap(self: &Arc<Self>) {
        let shared = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("mirador-recap".into())
            .spawn(move || {
                thread::sleep(RECAP_FIRST_DELAY);
                while let Some(shared) = shared.upgrade() {
                    if !shared.recap_syncing.swap(true, Ordering::AcqRel) {
                        shared.sync_recap_claimed();
                    }
                    drop(shared);
                    thread::sleep(RECAP_INTERVAL);
                }
            });
        if let Err(error) = spawned {
            eprintln!("mirador: cannot keep the activity history: {error}");
        }
    }

    /// Reads the transcripts that changed into the history. The caller set `recap_syncing`;
    /// cleared here. The transcripts the tokens' thread holds are not read again.
    fn sync_recap_claimed(&self) {
        let source = recap::history::Source::new(
            self.detect.claude_home.join("projects"),
            &self.detect.ignored,
        );
        let live = |path: &Path| -> Option<Vec<ActivityMinute>> {
            let mut meter = lock(&self.token_meter);
            if !meter.knows(path) {
                return None;
            }
            meter.update(path);
            Some(meter.activity(path, 0))
        };
        let mut progress = || self.notify();
        let result = recap::history::sync(
            self,
            &source,
            &live,
            recap::history::Pace::Gentle,
            &mut progress,
        );
        self.recap_syncing.store(false, Ordering::SeqCst);
        let report = result.unwrap_or_else(|error| {
            eprintln!("mirador: cannot keep the activity history: {error}");
            recap::history::SyncReport::default()
        });
        let shown = self.recap_shown_syncing.swap(false, Ordering::SeqCst);
        if report.changed || shown {
            self.notify();
        }
    }

    /// Looks at the `STATUS.md` of the workspaces at work every 2 s, in its own thread (one
    /// `stat` each, a read only when the date changed), and tells the apps when one changed:
    /// « En cours » follows the boxes Claude ticks during a task.
    fn watch_project_status(self: &Arc<Self>) {
        let shared = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("mirador-status".into())
            .spawn(move || {
                while let Some(shared) = shared.upgrade() {
                    if shared.check_project_status() {
                        shared.notify();
                    }
                    drop(shared);
                    thread::sleep(Duration::from_millis(project_status::WATCH_INTERVAL_MS));
                }
            });
        if let Err(error) = spawned {
            eprintln!("mirador: cannot watch the STATUS.md files: {error}");
        }
    }

    /// True when the `STATUS.md` of a workspace at work changed. Which workspaces are at work
    /// is asked of the store every 10 s only (`project_status::WATCH_LIST_MS`).
    fn check_project_status(&self) -> bool {
        let now = now_ms();
        if lock(&self.project_status).watch_list_due(now) {
            // Read without the cache's lock: the apps read it meanwhile.
            let snapshot = self.lock().engine.snapshot(now);
            if let Ok(snapshot) = snapshot {
                let folders = project_status::watched_folders(&snapshot, now);
                lock(&self.project_status).set_watched(folders, now);
            }
        }
        let (changed, tasks) = {
            let mut cache = lock(&self.project_status);
            let changed = cache.check_watched_folders(now);
            let tasks: Vec<(PathBuf, Vec<project_status::TaskProgress>)> = changed
                .iter()
                .map(|folder| {
                    let tasks = cache
                        .cached(folder)
                        .map(|status| status.tasks.clone())
                        .unwrap_or_default();
                    (folder.join(project_status::STATUS_FILE), tasks)
                })
                .collect();
            (!changed.is_empty(), tasks)
        };
        // A section gone from its file (taken out by hand, by `sed`) forgets its session.
        if !tasks.is_empty() {
            let state = self.lock();
            for (file, tasks) in &tasks {
                if let Err(error) =
                    crate::task_owners::forget_missing(state.engine.store(), file, tasks)
                {
                    eprintln!("mirador: cannot update the « En cours » sessions: {error}");
                }
            }
        }
        changed
    }

    /// « Afficher les sessions Codex ».
    fn codex_shown(&self) -> bool {
        self.show_codex.load(Ordering::Relaxed)
    }

    /// Codex's sessions out of a list, when « Afficher les sessions Codex » is off.
    fn hide_codex(&self, snapshot: &mut Snapshot) {
        if !self.codex_shown() {
            snapshot
                .sessions
                .retain(|session| session.agent != AgentKind::Codex);
        }
    }

    /// The recent sessions and their files, every tool's shown.
    fn recent_files(&self) -> Vec<(String, PathBuf)> {
        let mut files = lock(&self.transcripts).files();
        if self.codex_shown() {
            files.extend(lock(&self.codex).files());
        }
        files
    }

    /// The last message of each recent session, every tool's shown.
    fn previews(&self) -> HashMap<String, String> {
        let mut previews = lock(&self.transcripts).previews();
        if self.codex_shown() {
            previews.extend(lock(&self.codex).previews());
        }
        previews
    }

    /// True when a session's tokens changed.
    fn read_tokens(&self) -> bool {
        let files = self.recent_files();
        let since = now_ms() - crate::timeline::KEPT_MS;
        let mut read = HashMap::with_capacity(files.len());
        let mut activity = HashMap::with_capacity(files.len());
        let mut changed = false;
        {
            let mut meter = lock(&self.token_meter);
            for (session_id, path) in &files {
                let (tokens, moved) = meter.update(path);
                changed |= moved;
                read.insert(session_id.clone(), tokens);
                let minutes = meter.activity(path, since);
                if !minutes.is_empty() {
                    activity.insert(session_id.clone(), minutes);
                }
            }
            let kept: Vec<PathBuf> = files.into_iter().map(|(_, path)| path).collect();
            meter.retain(&kept);
        }
        *lock(&self.activity) = activity;
        let mut tokens = lock(&self.tokens);
        changed |= tokens.len() != read.len();
        *tokens = read;
        changed
    }

    /// The agents and the background tasks of a session, in no order. Only Claude Code's: no
    /// other tool shown runs any.
    fn read_tasks(
        &self,
        session_id: &str,
        transcript: &Path,
        cwd: Option<&Path>,
    ) -> Result<Vec<SessionTask>, String> {
        if Format::of(transcript).agent() != AgentKind::ClaudeCode {
            return Ok(Vec::new());
        }
        let listed = live_sessions::read_dir(&self.detect.claude_home.join("sessions"));
        let moment = Moment {
            now: now_ms(),
            process_started_at: live_sessions::held_since(
                &listed,
                session_id,
                live_sessions::is_alive,
            ),
        };
        lock(&self.tasks)
            .read(transcript, cwd, moment)
            .map_err(|e| tr!("Conversation illisible : {0}", e))
    }

    /// Counts what the live sessions have at work. True when it changed.
    fn read_tasks_at_work(&self) -> bool {
        let listed = live_sessions::read_dir(&self.detect.claude_home.join("sessions"));
        let mut read = HashMap::new();
        if !listed.is_empty() {
            let files = lock(&self.transcripts).files();
            for (session_id, path) in files {
                // Without a process, nothing is at work: its files stay closed.
                let since =
                    live_sessions::held_since(&listed, &session_id, live_sessions::is_alive);
                if since.is_none() {
                    continue;
                }
                let moment = Moment {
                    now: now_ms(),
                    process_started_at: since,
                };
                let Ok(tasks) = lock(&self.tasks).read(&path, None, moment) else {
                    continue;
                };
                let at_work = AtWork::of(&tasks);
                if at_work.total() > 0 {
                    read.insert(session_id, at_work);
                }
            }
        }
        let mut kept = lock(&self.tasks_at_work);
        let changed = *kept != read;
        *kept = read;
        changed
    }

    /// Reads what stands out in the sessions at work in the last day (`alerts`). True when it
    /// changed.
    fn read_alerts(&self) -> bool {
        let recent = |path: &Path| {
            let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            modified.is_some_and(|at| {
                at.elapsed()
                    .is_ok_and(|age| age.as_millis() < alerts::SHOWN_MS as u128)
            })
        };
        let files: Vec<(String, PathBuf)> = lock(&self.transcripts)
            .files()
            .into_iter()
            .filter(|(_, path)| recent(path))
            .collect();
        let mut read = Vec::new();
        {
            let mut reader = lock(&self.alert_reader);
            for (session_id, path) in &files {
                read.extend(reader.update(session_id, path));
            }
            let kept: Vec<&Path> = files.iter().map(|(_, path)| path.as_path()).collect();
            reader.retain(&kept);
        }
        // The scanner's order is not the same from one round to the next.
        read.sort_by(|a, b| (&a.session_id, a.since).cmp(&(&b.session_id, b.since)));
        let mut alerts = lock(&self.alerts);
        let changed = *alerts != read;
        *alerts = read;
        changed
    }

    /// Asks Claude Code for the plan's usage limits (`usage_probe`) in its own thread: every
    /// 2 min while a session works or worked in the last 15 min, every 20 min otherwise. Not
    /// while a reading is that fresh already (the status line of a terminal session), nor with
    /// the setting off.
    fn watch_usage(self: &Arc<Self>) {
        let shared = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("mirador-usage".into())
            .spawn(move || {
                thread::sleep(USAGE_FIRST_DELAY);
                while let Some(shared) = shared.upgrade() {
                    shared.probe_usage_if_due(now_ms());
                    drop(shared);
                    thread::sleep(USAGE_TICK);
                }
            });
        if let Err(error) = spawned {
            eprintln!("mirador: cannot watch the usage limits: {error}");
        }
    }

    fn probe_usage_if_due(&self, now: i64) {
        let (enabled, reading_at, active) = {
            let state = self.lock();
            let store = state.engine.store();
            let enabled = settings::load(store).is_ok_and(|s| s.usage_from_claude_code);
            let reading_at = usage::load(store).ok().flatten().map(|r| r.received_at);
            let active = state.engine.snapshot(now).is_ok_and(|snapshot| {
                let sessions = snapshot.sessions.iter();
                sessions
                    .filter(|s| s.agent == AgentKind::ClaudeCode)
                    .any(|session| {
                        matches!(session.state, SessionState::Running | SessionState::Waiting)
                            || now - session.last_activity_at < USAGE_ACTIVE_WINDOW_MS
                    })
            });
            (enabled, reading_at, active)
        };
        if !enabled {
            return;
        }
        let every = if active {
            USAGE_ACTIVE_EVERY_MS
        } else {
            USAGE_IDLE_EVERY_MS
        };
        {
            let mut probe = lock(&self.usage_probe);
            let asked_recently = probe.asked_at.is_some_and(|at| now - at < every);
            let fresh = reading_at.is_some_and(|at| now - at < every);
            if asked_recently || fresh {
                return;
            }
            probe.asked_at = Some(now);
        }
        let result = usage_probe::ask();
        let mut changed = match &result {
            Ok(limits) => usage::record(self.lock().engine.store(), limits, now_ms())
                .unwrap_or_else(|error| {
                    eprintln!("mirador: cannot record the usage limits: {error}");
                    false
                }),
            Err(error) => {
                eprintln!("mirador: usage limits: {error}");
                false
            }
        };
        let error = result.err();
        {
            let mut probe = lock(&self.usage_probe);
            changed |= probe.error != error;
            probe.error = error;
        }
        if changed {
            self.notify();
        }
    }

    fn watch_tools(self: &Arc<Self>) {
        let shared = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("mirador-tools".into())
            .spawn(move || {
                thread::sleep(TOOLS_FIRST_DELAY);
                while let Some(shared) = shared.upgrade() {
                    shared.check_tools(LATEST_MAX_AGE_MS, false);
                    shared.update_tools_alone();
                    drop(shared);
                    thread::sleep(TOOLS_TICK);
                }
            });
        if let Err(error) = spawned {
            eprintln!("mirador: cannot follow the tools' versions: {error}");
        }
    }

    fn check_tools(&self, max_age: i64, read_again: bool) {
        let here = tool_updates::Here::default();
        if self
            .tool_updates
            .check(&here, now_ms(), max_age, read_again)
        {
            self.notify();
        }
    }

    /// Updates `tool` and tells the listener before and after; nothing when it already runs.
    fn update_tool(&self, tool: &Tool) {
        if self.tool_updates.begin(tool) {
            self.notify();
            let here = tool_updates::Here::default();
            self.tool_updates.update(&here, tool, now_ms());
            self.notify();
        }
    }

    /// « Automatique » : those of the chosen tools with a newer version, one after the other. A
    /// tool whose update replaces the files its sessions run on waits until none works.
    fn update_tools_alone(&self) {
        let Ok(settings) = settings::load(self.lock().engine.store()) else {
            return;
        };
        let here = tool_updates::Here::default();
        for tool in self
            .tool_updates
            .due(&settings.auto_updated_tools, now_ms())
        {
            let at_work = tool.agent.is_some_and(|agent| self.is_at_work(agent));
            if !at_work || here.keeps_versions(tool) {
                self.update_tool(tool);
            }
        }
    }

    /// Whether a session of `agent` works or waits for the user.
    fn is_at_work(&self, agent: AgentKind) -> bool {
        // Unreadable: taken as at work, nothing is replaced under a session.
        self.lock().engine.snapshot(now_ms()).map_or(true, |s| {
            s.sessions.iter().any(|session| {
                session.agent == agent
                    && matches!(session.state, SessionState::Running | SessionState::Waiting)
            })
        })
    }

    /// Reads the day's exchange rates when Mirador starts, then when they are 6 h old, in its own
    /// thread. A failure (no network yet) is tried again at the next round.
    fn watch_rates(self: &Arc<Self>) {
        let shared = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("mirador-rates".into())
            .spawn(move || {
                let mut max_age = 0;
                while let Some(shared) = shared.upgrade() {
                    if shared.fetch_rates_if_older(max_age) {
                        max_age = currency::RATES_MAX_AGE_MS;
                    }
                    drop(shared);
                    thread::sleep(RATES_TICK);
                }
            });
        if let Err(error) = spawned {
            eprintln!("mirador: cannot watch the exchange rates: {error}");
        }
    }

    /// Asks for the rates when the setting needs some and the last ones are older than
    /// `max_age` (milliseconds). Returns whether new ones were read.
    fn fetch_rates_if_older(&self, max_age: i64) -> bool {
        let due = {
            let state = self.lock();
            let store = state.engine.store();
            let choice = settings::load(store).unwrap_or_default().currency;
            let read_at = currency::load(store).ok().flatten().map(|r| r.read_at);
            currency::needs_rates(choice.as_deref())
                && read_at.is_none_or(|at| !(0..max_age).contains(&(now_ms() - at)))
        };
        if !due || self.fetching_rates.swap(true, Ordering::AcqRel) {
            return false;
        }
        let result = currency::download(now_ms()).and_then(|rates| {
            currency::save(self.lock().engine.store(), &rates).map_err(|e| e.to_string())
        });
        self.fetching_rates.store(false, Ordering::Release);
        match result {
            Ok(()) => {
                if self.apply_currency() {
                    self.notify();
                }
                true
            }
            Err(error) => {
                eprintln!("mirador: exchange rates: {error}");
                false
            }
        }
    }

    /// Applies the « Monnaie » setting with the last rates read. Returns whether the amounts
    /// change.
    fn apply_currency(&self) -> bool {
        let state = self.lock();
        let store = state.engine.store();
        let choice = settings::load(store).unwrap_or_default().currency;
        let rates = currency::load(store).ok().flatten();
        currency::apply(choice.as_deref(), rates.as_ref())
    }

    /// Puts « Au repos » the sessions « À relire » for a day (`review`). Returns whether one
    /// changed.
    fn settle_reviews(&self) -> bool {
        let state = self.lock();
        crate::review::settle(state.engine.store(), now_ms()).unwrap_or_else(|error| {
            eprintln!("mirador: cannot put the reviewed sessions to rest: {error}");
            false
        })
    }

    /// Reads the transcripts that changed (without the state's lock), then saves what changed
    /// for the sessions. Returns whether a session shown changed.
    fn scan_transcripts(&self) -> bool {
        let now = now_ms();
        let mut updates = {
            let mut scanner = lock(&self.transcripts);
            scanner.scan(now);
            scanner.take_updates(now)
        };
        if self.codex_shown() {
            updates.extend({
                let mut scanner = lock(&self.codex);
                scanner.scan(now);
                scanner.take_updates(now)
            });
        }
        if updates.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut failed = Vec::new();
        {
            let state = self.lock();
            for update in &updates {
                match feed::apply(state.engine.store(), state.engine.workspaces(), update) {
                    Ok(applied) => changed |= applied,
                    Err(error) => {
                        eprintln!("mirador: cannot save a session from its transcript: {error}");
                        failed.push(update.transcript.session_id.clone());
                    }
                }
            }
        }
        if !failed.is_empty() {
            let (mut claude, mut codex) = (lock(&self.transcripts), lock(&self.codex));
            for session_id in &failed {
                claude.forget(session_id);
                codex.forget(session_id);
            }
        }
        changed
    }

    /// The status line's `rate_limits`: kept, and the apps told when they changed.
    fn record_status_line(&self, rate_limits: &Value) {
        let Some(limits) = usage::RateLimits::parse(rate_limits) else {
            return;
        };
        let changed =
            usage::record(self.lock().engine.store(), &limits, now_ms()).unwrap_or_else(|error| {
                eprintln!("mirador: cannot record the usage limits: {error}");
                false
            });
        if changed {
            self.notify();
        }
    }

    /// A hosted session just started: listed as running at once, its title from the first
    /// message, and remembered as Mirador's. Its transcript and its hooks take over from here.
    /// `mode`: the one picked, shown before the first hook says it.
    fn record_hosted_start(
        &self,
        session_id: &str,
        cwd: &Path,
        prompt: &str,
        mode: Option<crate::model::PermissionMode>,
    ) {
        let now = now_ms();
        let state = self.lock();
        let session = crate::model::Session {
            session_id: session_id.to_string(),
            workspace_id: detect::attach(state.engine.workspaces(), cwd),
            title: Some(crate::util::first_line(
                &crate::transcript::clean_prompt(prompt),
                crate::engine::MAX_TITLE_CHARS,
            ))
            .filter(|t| !t.is_empty()),
            state: SessionState::Running,
            cwd: cwd.to_path_buf(),
            transcript_path: None,
            entrypoint: Some("cli".to_string()),
            started_at: now,
            last_activity_at: now,
            summary: None,
            ended_at: None,
            last_prompt_at: Some(now),
            agent: Default::default(),
            mode,
        };
        let store = state.engine.store();
        if let Err(error) = store.insert_transcript_session(&session) {
            eprintln!("mirador: cannot list a hosted session: {error}");
        }
        if let Err(error) = hosted::history::remember(store, session_id) {
            eprintln!("mirador: cannot remember a hosted session: {error}");
        }
    }

    /// The live Claude Code processes, other than Mirador's own, that hold `session_id`.
    fn holders_elsewhere(&self, session_id: &str) -> Vec<live_sessions::LiveSession> {
        let own: Vec<u32> = self
            .hosted
            .running_pids()
            .into_iter()
            .filter_map(|(_, pid)| pid)
            .collect();
        let listed = live_sessions::read_dir(&self.detect.claude_home.join("sessions"));
        live_sessions::holders(&listed, session_id, &own, live_sessions::is_alive)
            .into_iter()
            .filter(|holder| !live_sessions::descends_from(holder.pid, &own))
            .collect()
    }

    /// Every 2 s while Mirador runs a session: another process that opened one of them (the
    /// editor's « Open here anyway ») gets it alone, Mirador's own leaves (`hosted::takeover`).
    fn watch_hosted_holders(self: &Arc<Self>) {
        let shared = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("mirador-hosted-holders".into())
            .spawn(move || {
                while let Some(shared) = shared.upgrade() {
                    shared.let_go_of_taken_sessions();
                    drop(shared);
                    thread::sleep(HOLDERS_INTERVAL);
                }
            });
        if let Err(error) = spawned {
            eprintln!("mirador: cannot watch the hosted sessions: {error}");
        }
    }

    fn let_go_of_taken_sessions(&self) {
        for (session_id, _) in self.hosted.running_pids() {
            let held = self.holders_elsewhere(&session_id);
            if !hosted::takeover::taken_elsewhere(&held) {
                continue;
            }
            if let Err(error) = self.hosted.let_go(&session_id, hosted::STOP_GRACE) {
                eprintln!("mirador: cannot let a hosted session go: {error}");
                continue;
            }
            // Back to the editor's: the chat follows it there again.
            self.hosted.forget(&session_id);
            self.notify();
        }
    }

    /// A session goes on (« Continuer dans Mirador », or another process took it from
    /// Mirador): no longer « ended », whatever the process that left reported.
    /// In `mode` when it changed (the next hook says it too).
    /// `told`: the model and the effort the conversation tells. Those picked since show in their
    /// place until an answer comes with them.
    fn with_live_choice(
        &self,
        session_id: &str,
        told: (Option<String>, Option<String>),
    ) -> (Option<String>, Option<String>) {
        use chat_tools::compose;
        let mut choices = lock(&self.live_choices);
        let Some(live) = choices.get_mut(session_id) else {
            return told;
        };
        let (model, effort) = told;
        if live.model.is_some() && live.model == model.as_deref().and_then(compose::model_alias) {
            live.model = None;
        }
        if live.effort == effort {
            live.effort = None;
        }
        let label = live.model.as_deref().and_then(|alias| {
            let models = compose::models();
            models
                .into_iter()
                .find(|m| m.alias == alias)
                .map(|m| m.label)
        });
        (label.or(model), live.effort.clone().or(effort))
    }

    fn set_mode(&self, session_id: &str, mode: crate::model::PermissionMode) {
        let state = self.lock();
        let store = state.engine.store();
        if let Ok(Some(mut session)) = store.session(session_id) {
            session.mode = Some(mode);
            if let Err(error) = store.save_session(&session) {
                eprintln!("mirador: cannot note a session's mode: {error}");
            }
        }
    }

    fn reopen_session(&self, session_id: &str, mode: Option<crate::model::PermissionMode>) {
        let state = self.lock();
        let store = state.engine.store();
        let Ok(Some(mut session)) = store.session(session_id) else {
            return;
        };
        session.ended_at = None;
        session.last_activity_at = now_ms();
        session.mode = mode.or(session.mode);
        if let Err(error) = store.save_session(&session) {
            eprintln!("mirador: cannot reopen a session: {error}");
        }
    }

    /// A hosted session's process ended. Its `SessionEnd` hook closes it when the hooks are
    /// connected and it left cleanly; otherwise the same end is recorded here: « Au repos »,
    /// its pending requests expired (no process is left to answer). Not when another process
    /// took the conversation: it goes on there.
    fn close_hosted_session(&self, session_id: &str, taken_elsewhere: bool) {
        if taken_elsewhere {
            self.reopen_session(session_id, None);
            self.notify();
            return;
        }
        {
            let mut state = self.lock();
            let Ok(Some(session)) = state.engine.store().session(session_id) else {
                return;
            };
            if session.ended_at.is_some() {
                return;
            }
            let raw = serde_json::json!({
                "hook_event_name": crate::hook_event::SESSION_END,
                "session_id": session_id,
                "cwd": session.cwd,
            });
            let Ok(event) = HookEvent::parse(raw) else {
                return;
            };
            match state.engine.handle(&event, None, now_ms()) {
                Ok(outcome) => {
                    for id in &outcome.settled {
                        if let Some(waiter) = state.waiters.remove(id) {
                            let _ = waiter.send(Resolution::Release);
                        }
                    }
                }
                Err(error) => eprintln!("mirador: cannot close a hosted session: {error}"),
            }
        }
        self.notify();
    }

    /// Never called with the lock held: the listener may read the state right away.
    fn notify(&self) {
        if let Some(listener) = &self.on_change {
            listener();
        }
    }

    fn reply(&self, stream: &LocalStream, message: ClientMessage) {
        let reply = match message {
            ClientMessage::Hook { .. }
            | ClientMessage::StatusLine { .. }
            | ClientMessage::AnsweredInEditor => return,
            ClientMessage::Status => self
                .snapshot()
                .map(|snapshot| ServerMessage::Status { snapshot }),
            ClientMessage::Tokens => Ok(ServerMessage::Tokens {
                sessions: lock(&self.tokens)
                    .iter()
                    .filter(|(_, t)| t.used.answers > 0)
                    .map(|(id, t)| (id.clone(), t.summary()))
                    .collect(),
            }),
            ClientMessage::Answer {
                request_id,
                answer,
                channel,
            } => self
                .answer(request_id, answer, channel)
                .map(|()| ServerMessage::Ok),
            ClientMessage::Detect => self
                .detect_and_store()
                .map_err(internal)
                .and_then(|_| self.workspaces())
                .map(|workspaces| ServerMessage::Workspaces { workspaces }),
            ClientMessage::SetWorkspaceStatus { id, status } => self
                .set_workspace_status(id, status)
                .map(|()| ServerMessage::Ok),
            ClientMessage::SetWorkspacePinned { id, pinned } => self
                .set_workspace_pinned(id, pinned)
                .map(|()| ServerMessage::Ok),
            ClientMessage::SetWorkspaceTags { id, tags } => self
                .set_workspace_tags(id, &tags)
                .map(|()| ServerMessage::Ok),
            ClientMessage::ScanRoots { set } => self
                .scan_roots(set)
                .map(|roots| ServerMessage::ScanRoots { roots }),
            ClientMessage::Ping => Ok(ServerMessage::Pong {
                version: crate::VERSION.to_string(),
            }),
            ClientMessage::PickProject { text } => {
                let handler = lock(&self.picker).clone();
                match handler {
                    Some(pick) => pick(&text).map(|text| ServerMessage::Text { text }),
                    None => Err(tr!(
                        "Le choix du projet tourne dans l'app Mirador, pas dans `mirador serve`."
                    )
                    .to_string()),
                }
            }
        };
        let reply = reply.unwrap_or_else(|message| ServerMessage::Error { message });
        if let Err(error) = write_message(stream, &reply) {
            eprintln!("mirador: reply failed: {error}");
        }
    }

    /// Records a hook event. Returns the wait when the hook must hold for a decision.
    fn record_hook(
        self: &Arc<Self>,
        stream: &LocalStream,
        raw: Value,
        entrypoint: Option<String>,
        host: Option<editors::HostEnv>,
    ) -> Option<Wait> {
        // Unreadable input: dropping the connection lets the hook leave without a decision.
        let event = match HookEvent::parse(raw) {
            Ok(event) => event,
            Err(error) => {
                eprintln!("mirador: ignored hook input: {error}");
                return None;
            }
        };
        if let Some(host) = host {
            self.record_host(&event.session_id, &host);
        }
        let (outcome, wait) = {
            let mut state = self.lock();
            let outcome = match state.engine.handle(&event, entrypoint.as_deref(), now_ms()) {
                Ok(outcome) => outcome,
                Err(error) => {
                    eprintln!("mirador: cannot record {}: {error}", event.name);
                    return None;
                }
            };
            for id in &outcome.settled {
                if let Some(waiter) = state.waiters.remove(id) {
                    let _ = waiter.send(Resolution::Release);
                }
            }
            let wait = outcome.wait_for.map(|request_id| {
                let (sender, receiver) = mpsc::channel();
                state.waiters.insert(request_id, sender.clone());
                Wait {
                    request_id,
                    sender,
                    receiver,
                }
            });
            (outcome, wait)
        };
        if outcome.unknown_folder {
            Arc::clone(self).detect_in_background();
        }
        if let Some(id) = outcome.editor_prompt {
            self.queue_editor_raise(id, &event.session_id);
        }
        if let Some(delay) = outcome.reveal_in {
            // The request shows once its delay is over, if it still waits: tell the app then.
            let shared = Arc::clone(self);
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(delay.unsigned_abs() + 50));
                shared.notify();
            });
        }
        if wait.is_none() && event.is_blocking() {
            let _ = write_message(stream, &ServerMessage::Release);
        }
        // A session at work outside the watched folders: listed again at the next look.
        lock(&self.project_status).note_hook(&event.cwd);
        self.notify();
        wait
    }

    /// A permission Claude Code shows in the editor just arrived: with « Ramener l'éditeur
    /// quand une autorisation l'attend » on, the app is told to bring that editor's window up.
    /// Not for a session Mirador runs itself (its prompt is in Mirador).
    fn queue_editor_raise(&self, request_id: i64, session_id: &str) {
        let on = settings::load(self.lock().engine.store())
            .is_ok_and(|settings| settings.raise_editor_for_prompts);
        if on && !self.hosted.is_running(session_id) {
            lock(&self.editor_raises).push(request_id);
        }
    }

    fn wait_for_decision(&self, stream: Arc<LocalStream>, wait: Wait) {
        // End of stream means Claude Code stopped the hook; the hook may say first that the
        // request was answered in the editor.
        let watched = Arc::clone(&stream);
        let sender = wait.sender;
        thread::spawn(move || {
            let mut reader = BufReader::new(&*watched);
            loop {
                match read_message::<ClientMessage, _>(&mut reader) {
                    Ok(Some(ClientMessage::AnsweredInEditor)) => {
                        let _ = sender.send(Resolution::Elsewhere);
                        return;
                    }
                    Ok(Some(_)) => continue,
                    _ => break,
                }
            }
            let _ = sender.send(Resolution::Gone);
        });

        match wait.receiver.recv().unwrap_or(Resolution::Gone) {
            Resolution::Decision(output) => {
                if write_message(&*stream, &ServerMessage::Decision { output }).is_err() {
                    self.forget(wait.request_id);
                }
            }
            Resolution::Release => {
                let _ = write_message(&*stream, &ServerMessage::Release);
            }
            Resolution::Gone => self.forget(wait.request_id),
            Resolution::Elsewhere => self.answered_in_editor(wait.request_id),
        }
    }

    /// The request was answered in the editor while its hook waited.
    fn answered_in_editor(&self, id: i64) {
        {
            let mut state = self.lock();
            state.waiters.remove(&id);
            if let Err(error) = state.engine.answered_in_editor(id, now_ms()) {
                eprintln!("mirador: cannot close request {id}: {error}");
            }
        }
        self.notify();
    }

    /// The hook is gone: the request can no longer be answered from Mirador.
    fn forget(&self, id: i64) {
        {
            let mut state = self.lock();
            state.waiters.remove(&id);
            if let Err(error) = state.engine.expire(id, now_ms()) {
                eprintln!("mirador: cannot expire request {id}: {error}");
            }
        }
        self.notify();
    }

    fn snapshot(&self) -> Result<Snapshot, String> {
        // The hosted sessions' screens first, never under the state's lock.
        let blocked = self.hosted.dialogs();
        let now = now_ms();
        let (mut snapshot, dialogs, bookmarks) = {
            let state = self.lock();
            let snapshot = state.engine.snapshot(now).map_err(internal)?;
            let store = state.engine.store();
            let dialogs = hosted::waiting::listed(blocked, now, |id| hook_waits(store, id));
            (snapshot, dialogs, store.bookmarks().map_err(internal)?)
        };
        // Mirador's bookmarks, and Claude Code's as last read (`bookmarks`).
        snapshot.bookmarked = lock(&self.bookmarks).keys().cloned().collect();
        snapshot
            .bookmarked
            .extend(bookmarks.into_iter().map(|(session, _, _)| session));
        // What a session Mirador runs waits for in its terminal, in the same queue.
        hosted::waiting::apply(&mut snapshot, dialogs);
        self.hide_codex(&mut snapshot);
        Ok(snapshot)
    }

    fn workspaces(&self) -> Result<Vec<Workspace>, String> {
        self.lock().engine.store().workspaces().map_err(internal)
    }

    fn answer(&self, id: i64, answer: Answer, channel: Channel) -> Result<(), String> {
        // The session whose permission prompt the hook's decision takes away.
        let decided = {
            let mut state = self.lock();
            let request = state
                .engine
                .store()
                .request(id)
                .map_err(internal)?
                .ok_or_else(|| tr!("Demande n° {0} introuvable.", id))?;
            let waiter = state.waiters.get(&id).cloned();
            let needs_hook = request.kind != RequestKind::Notice && answer != Answer::Release;
            if waiter.is_none() && needs_hook {
                return Err(tr!(
                    "La demande n° {0} n'attend plus de réponse ici : elle se traite dans l'éditeur.",
                    id
                ));
            }
            let output = state
                .engine
                .answer(id, &answer, channel, now_ms())
                .map_err(|e| e.to_string())?;
            let decided = (request.kind == RequestKind::Permission && output.is_some())
                .then_some(request.session_id);
            if let Some(waiter) = waiter {
                state.waiters.remove(&id);
                let _ = waiter.send(match output {
                    Some(output) => Resolution::Decision(output),
                    None => Resolution::Release,
                });
            }
            decided
        };
        // A session Mirador runs: the same prompt in its terminal is about to go, never listed
        // as waiting meanwhile.
        if let Some(session_id) = decided {
            self.hosted.hook_answered(&session_id);
        }
        self.notify();
        Ok(())
    }

    /// Where « Ouvrir dans Cursor » goes: the workspace's file or folder, else the session's
    /// folder.
    fn editor_target(&self, request_id: i64) -> Result<PathBuf, String> {
        let state = self.lock();
        let store = state.engine.store();
        let request = store
            .request(request_id)
            .map_err(internal)?
            .ok_or_else(|| tr!("Demande n° {0} introuvable.", request_id))?;
        let session = store
            .session(&request.session_id)
            .map_err(internal)?
            .ok_or_else(|| tr!("Session de la demande n° {0} introuvable.", request_id))?;
        let workspace = match session.workspace_id {
            Some(id) => store.workspace(id).map_err(internal)?,
            None => None,
        };
        Ok(workspace
            .and_then(|w| w.code_workspace.or_else(|| w.folders.first().cloned()))
            .unwrap_or(session.cwd))
    }

    fn set_workspace_status(&self, id: i64, status: WorkspaceStatus) -> Result<(), String> {
        self.change_workspace(id, |store| store.set_workspace_status(id, status))
    }

    fn create_workspace_for_session(&self, session_id: &str) -> Result<i64, String> {
        let (cwd, scan_roots) = {
            let state = self.lock();
            let store = state.engine.store();
            let session = store
                .session(session_id)
                .map_err(internal)?
                .ok_or_else(|| tr!("Session introuvable.").to_string())?;
            (session.cwd, read_scan_roots(store).map_err(internal)?)
        };
        // The code folders of the settings hold projects: they never are one.
        let config = DetectConfig {
            scan_roots,
            ..self.detect.clone()
        };
        let folder = detect::project_folder(&cwd);
        let sighting = detect::Sighting {
            path: folder.clone(),
            kind: detect::SightingKind::Folder,
            source: "manual".to_string(),
            seen_at: Some(now_ms()),
            editor_rank: None,
        };
        let Some(candidate) = detect::merge(vec![sighting], &config).into_iter().next() else {
            return Err(tr!(
                "{0} ne peut pas devenir un workspace : dossier personnel, dossier de code ou dossier temporaire.",
                crate::present::tilde(&folder.to_string_lossy())
            ));
        };
        let id = {
            let mut state = self.lock();
            let id = state
                .engine
                .store()
                .add_workspace(&candidate, now_ms())
                .map_err(internal)?;
            state.engine.reload_workspaces().map_err(internal)?;
            id
        };
        self.notify();
        Ok(id)
    }

    fn set_workspace_pinned(&self, id: i64, pinned: bool) -> Result<(), String> {
        self.change_workspace(id, |store| store.set_workspace_pinned(id, pinned))
    }

    fn set_workspace_tags(&self, id: i64, tags: &[String]) -> Result<(), String> {
        self.change_workspace(id, |store| store.set_workspace_tags(id, tags))
    }

    /// Applies a change to the tags of every workspace, then, when one changed, reloads the
    /// workspaces and tells the app. How many changed.
    fn change_tags(
        &self,
        change: impl FnOnce(&Store) -> Result<usize, StoreError>,
    ) -> Result<usize, String> {
        let changed = {
            let mut state = self.lock();
            let changed = change(state.engine.store()).map_err(internal)?;
            if changed > 0 {
                state.engine.reload_workspaces().map_err(internal)?;
            }
            changed
        };
        if changed > 0 {
            self.notify();
        }
        Ok(changed)
    }

    /// Applies a change to one workspace, then attaches the sessions again and tells the app.
    fn change_workspace(
        &self,
        id: i64,
        change: impl FnOnce(&Store) -> Result<bool, StoreError>,
    ) -> Result<(), String> {
        {
            let mut state = self.lock();
            if !change(state.engine.store()).map_err(internal)? {
                return Err(tr!("Workspace n° {0} introuvable.", id));
            }
            state.engine.reload_workspaces().map_err(internal)?;
        }
        self.notify();
        Ok(())
    }

    fn scan_roots(&self, set: Option<Vec<String>>) -> Result<Vec<String>, String> {
        let state = self.lock();
        if let Some(roots) = set {
            let value = serde_json::to_string(&roots).unwrap_or_else(|_| "[]".into());
            state
                .engine
                .store()
                .set_setting(SCAN_ROOTS_SETTING, &value)
                .map_err(internal)?;
        }
        Ok(read_scan_roots(state.engine.store())
            .map_err(internal)?
            .iter()
            .map(|r| r.to_string_lossy().into_owned())
            .collect())
    }

    fn detect_in_background(self: Arc<Self>) {
        if self.detecting.swap(true, Ordering::SeqCst) {
            return;
        }
        thread::spawn(move || {
            if let Err(error) = self.detect_and_store() {
                eprintln!("mirador: workspace detection failed: {error}");
            }
            self.detecting.store(false, Ordering::SeqCst);
        });
    }

    /// The app a session runs in, the first time the hook tells it (the editor's process is
    /// looked up then, without the state's lock).
    fn record_host(&self, session_id: &str, host: &editors::HostEnv) {
        let known = self
            .lock()
            .engine
            .store()
            .session_hosts()
            .is_ok_and(|hosts| hosts.contains_key(session_id));
        if known {
            return;
        }
        let all = lock(&self.editors).clone();
        let Some(id) = editors::host_of(&all, host, editors::executable_of) else {
            return;
        };
        if let Err(error) = self.lock().engine.store().set_session_host(session_id, &id) {
            eprintln!("mirador: cannot record the app of a session: {error}");
        }
    }

    /// Detection runs without the lock (it reads files); only saving takes it.
    fn detect_and_store(&self) -> Result<usize, StoreError> {
        // Editors installed or removed since: read again.
        *lock(&self.editors) = editors::all(&self.detect.home);
        let (roots, one_off_folders) = {
            let state = self.lock();
            let store = state.engine.store();
            (
                read_scan_roots(store)?,
                one_off::never_workspaces(store, state.engine.home())?,
            )
        };
        // The one-off folders hold no project: never proposed (`one_off`).
        let mut excluded = self.detect.excluded.clone();
        excluded.extend(one_off_folders);
        let config = DetectConfig {
            scan_roots: roots,
            excluded,
            ..self.detect.clone()
        };
        let candidates = detect::detect(&config);
        let added = {
            let mut state = self.lock();
            let added = state
                .engine
                .store()
                .upsert_candidates(&candidates, now_ms())?;
            state.engine.reload_workspaces()?;
            added
        };
        self.notify();
        Ok(added)
    }
}

fn read_scan_roots(store: &Store) -> Result<Vec<PathBuf>, StoreError> {
    let home = crate::paths::home();
    Ok(store
        .setting(SCAN_ROOTS_SETTING)?
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|root| match root.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(root),
        })
        .collect())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A store failure is internal; the rest are sentences for the user.
fn one_off_error(error: one_off::OneOffError) -> String {
    match error {
        one_off::OneOffError::Store(error) => internal(error),
        other => other.to_string(),
    }
}

/// A request of this session still waits on its hook, in its reveal delay or not (a notice
/// holds no hook).
fn hook_waits(store: &Store, session_id: &str) -> bool {
    store
        .pending_for_session(session_id)
        .is_ok_and(|pending| pending.iter().any(|r| r.kind != RequestKind::Notice))
}

/// Renaming a session or going on with it writes to its tool's files or resumes it there.
fn refuse_read_only(agent: AgentKind) -> Result<(), String> {
    if agent.is_read_only() {
        return Err(tr!(
            "Mirador affiche les sessions de {0} en lecture seule.",
            agent.name()
        ));
    }
    Ok(())
}

fn internal(error: impl std::fmt::Display) -> String {
    eprintln!("mirador: {error}");
    tr!("Erreur interne de Mirador : {0}", error)
}
