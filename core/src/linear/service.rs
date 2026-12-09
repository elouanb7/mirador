//! The Linear side of the core: the last issues read, the polling, the key, « Lancer avec
//! Claude ».
//!
//! Polling (cahier des charges, « Lecture »): every 60 s while the main window is open, every
//! 5 min otherwise; the interface says which ([`LinearService::set_window_open`]). No webhook:
//! it would need a public address. A failed reading keeps the issues of the last one and
//! shows a short sentence.
//!
//! The key is read from the keychain once, by the polling thread (never on the interface's
//! thread: the system may ask the user first), then kept in memory.

use super::api::{ApiError, Client, Transport};
use super::board::{self, Board, Card, SyncInfo};
use super::routing::{self, Target};
use super::secret::{self, SecretStore};
use super::{Issue, Link, Route, launch_prompt};
use crate::model::{Session, Workspace, WorkspaceStatus};
use crate::server::ServerHandle;
use crate::store::{Store, StoreError};
use crate::util::now_ms;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Between two readings while the main window is open.
pub const ACTIVE_INTERVAL_MS: i64 = 60_000;
/// Between two readings otherwise.
pub const IDLE_INTERVAL_MS: i64 = 5 * 60_000;
/// Issues read one by one for the embedded Linear tab, kept for « Lancer avec Claude ».
const MAX_EXTRA_ISSUES: usize = 20;

/// The store, under whatever lock guards it, and the interface's change notice. The server
/// provides it; tests use a plain store.
pub trait StoreAccess: Send + Sync {
    fn with_store(&self, f: &mut dyn FnMut(&Store));
    /// Tells the interface that something it shows changed.
    fn notify(&self);
}

impl StoreAccess for ServerHandle {
    fn with_store(&self, f: &mut dyn FnMut(&Store)) {
        ServerHandle::with_store(self, |store| f(store));
    }

    fn notify(&self) {
        self.notify_change();
    }
}

fn read<T>(access: &dyn StoreAccess, f: impl FnOnce(&Store) -> T) -> T {
    let mut f = Some(f);
    let mut out = None;
    access.with_store(&mut |store| {
        if let Some(f) = f.take() {
            out = Some(f(store));
        }
    });
    out.expect("with_store runs its closure once")
}

fn internal(error: StoreError) -> String {
    eprintln!("mirador: linear: {error}");
    tr!("Erreur interne de Mirador : {0}", error)
}

/// Whether a key is saved, as far as the core knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    /// The keychain has not been read yet.
    Unknown,
    Absent,
    Present,
}

/// « Réglages › Intégrations › Linear ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyStatus {
    pub state: KeyState,
    /// « Aucune clé enregistrée. », « Clé enregistrée pour Elouan. »
    pub label: String,
    /// The last reading's failure.
    pub error: Option<String>,
}

/// What the board needs from the store.
struct BoardInputs {
    workspaces: Vec<Workspace>,
    routes: Vec<Route>,
    links: Vec<Link>,
    sessions: Vec<Session>,
}

#[derive(Default)]
enum CachedKey {
    #[default]
    Unknown,
    Absent,
    Present(String),
}

#[derive(Default)]
struct State {
    key: CachedKey,
    issues: Vec<Issue>,
    /// Read one by one (embedded Linear), most recent last.
    extra: Vec<Issue>,
    fetched_at: Option<i64>,
    attempted_at: Option<i64>,
    error: Option<String>,
    viewer: Option<String>,
    window_open: bool,
    refresh_requested: bool,
    syncing: bool,
    polling: bool,
    /// Bumped when the key changes: a reading made with the old key is dropped.
    generation: u64,
}

pub struct LinearService {
    secrets: Arc<dyn SecretStore>,
    transport: Arc<dyn Transport>,
    store: Arc<dyn StoreAccess>,
    state: Mutex<State>,
    wake: Condvar,
}

impl LinearService {
    pub fn new(
        secrets: Arc<dyn SecretStore>,
        transport: Arc<dyn Transport>,
        store: Arc<dyn StoreAccess>,
    ) -> Arc<Self> {
        Arc::new(Self {
            secrets,
            transport,
            store,
            state: Mutex::new(State::default()),
            wake: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts reading Linear in the background (once): right away, then at the interval.
    pub fn start_polling(self: &Arc<Self>) {
        {
            let mut state = self.lock();
            if state.polling {
                return;
            }
            state.polling = true;
        }
        let service = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("mirador-linear".into())
            .spawn(move || service.poll_forever());
        if let Err(error) = spawned {
            eprintln!("mirador: linear: cannot start polling: {error}");
            self.lock().polling = false;
        }
    }

    fn poll_forever(&self) {
        loop {
            {
                let mut state = self.lock();
                loop {
                    let now = now_ms();
                    let interval = if state.window_open {
                        ACTIVE_INTERVAL_MS
                    } else {
                        IDLE_INTERVAL_MS
                    };
                    let due = state.attempted_at.map_or(0, |at| at + interval);
                    if state.refresh_requested || now >= due {
                        state.refresh_requested = false;
                        break;
                    }
                    let wait = Duration::from_millis((due - now) as u64);
                    state = self
                        .wake
                        .wait_timeout(state, wait)
                        .map(|(guard, _)| guard)
                        .unwrap_or_else(|poisoned| poisoned.into_inner().0);
                }
            }
            let _ = self.sync(now_ms());
        }
    }

    /// The main window opened or closed: reading every 60 s, or every 5 min.
    pub fn set_window_open(&self, open: bool) {
        self.lock().window_open = open;
        self.wake.notify_all();
    }

    /// « Actualiser »: the polling thread reads Linear now.
    pub fn request_refresh(&self) {
        self.lock().refresh_requested = true;
        self.wake.notify_all();
    }

    /// The key, read from the keychain the first time.
    fn key(&self) -> Result<Option<String>, String> {
        match &self.lock().key {
            CachedKey::Present(key) => return Ok(Some(key.clone())),
            CachedKey::Absent => return Ok(None),
            CachedKey::Unknown => {}
        }
        // Outside the lock: the system may ask the user before answering.
        let read = self.secrets.read()?;
        let mut state = self.lock();
        // Saved or removed meanwhile: that wins.
        if matches!(state.key, CachedKey::Unknown) {
            state.key = match &read {
                Some(key) => CachedKey::Present(key.clone()),
                None => CachedKey::Absent,
            };
        }
        Ok(match &state.key {
            CachedKey::Present(key) => Some(key.clone()),
            _ => None,
        })
    }

    /// Reads the issues once. Blocks on the network: never on the interface's thread.
    pub fn sync(&self, now: i64) -> Result<(), String> {
        let key = match self.key() {
            Ok(Some(key)) => key,
            Ok(None) => {
                let mut state = self.lock();
                state.attempted_at = Some(now);
                state.error = None;
                return Ok(());
            }
            Err(error) => {
                {
                    let mut state = self.lock();
                    state.attempted_at = Some(now);
                    state.error = Some(error.clone());
                }
                self.store.notify();
                return Err(error);
            }
        };
        let generation = {
            let mut state = self.lock();
            if state.syncing {
                return Ok(());
            }
            state.syncing = true;
            state.generation
        };
        self.store.notify();

        let labels = self.labels();
        let client = Client {
            transport: self.transport.as_ref(),
            key: &key,
        };
        let viewer_known = self.lock().viewer.is_some();
        let viewer = if viewer_known {
            None
        } else {
            client.viewer().ok().map(|v| v.name)
        };
        let result = client.issues(&labels);

        let outcome = {
            let mut state = self.lock();
            state.syncing = false;
            state.attempted_at = Some(now);
            if state.generation != generation {
                return Ok(());
            }
            if viewer.is_some() {
                state.viewer = viewer;
            }
            match result {
                Ok(issues) => {
                    state.issues = issues;
                    state.fetched_at = Some(now);
                    state.error = None;
                    Ok(())
                }
                Err(error) => {
                    eprintln!("mirador: linear: {error:?}");
                    let words = error.to_string();
                    state.error = Some(words.clone());
                    Err(words)
                }
            }
        };
        self.store.notify();
        outcome
    }

    /// The labels to ask for: « claude » and each workspace's own.
    fn labels(&self) -> Vec<String> {
        let (workspaces, routes) = self.registry().unwrap_or_default();
        routing::labels(&routing::targets(&workspaces, &routes))
    }

    /// The workspaces not set aside (most recently opened first) and their Linear settings.
    fn registry(&self) -> Result<(Vec<Workspace>, Vec<Route>), String> {
        read(self.store.as_ref(), |store| {
            let workspaces: Vec<Workspace> = store
                .workspaces()?
                .into_iter()
                .filter(|w| w.status != WorkspaceStatus::Ignored)
                .collect();
            Ok((workspaces, store.linear_routes()?))
        })
        .map_err(internal)
    }

    fn sync_info(&self) -> SyncInfo {
        let state = self.lock();
        SyncInfo {
            has_key: !matches!(state.key, CachedKey::Absent),
            fetched_at: state.fetched_at,
            error: state.error.clone(),
            // The keychain not read yet: a reading is on its way.
            syncing: state.syncing || matches!(state.key, CachedKey::Unknown),
        }
    }

    pub fn key_status(&self) -> KeyStatus {
        let state = self.lock();
        let (key_state, label) = match (&state.key, &state.viewer) {
            (CachedKey::Unknown, _) => {
                (KeyState::Unknown, tr!("Lecture du trousseau…").to_string())
            }
            (CachedKey::Absent, _) => {
                (KeyState::Absent, tr!("Aucune clé enregistrée.").to_string())
            }
            (CachedKey::Present(_), Some(name)) if !name.is_empty() => {
                (KeyState::Present, tr!("Clé enregistrée pour {0}.", name))
            }
            (CachedKey::Present(_), _) => (KeyState::Present, tr!("Clé enregistrée.").to_string()),
        };
        KeyStatus {
            state: key_state,
            label,
            error: state
                .error
                .clone()
                .filter(|_| key_state != KeyState::Absent),
        }
    }

    /// The board, from the last reading and the registry. No network.
    pub fn board(&self, now: i64) -> Result<Board, String> {
        let issues = self.lock().issues.clone();
        let sync = self.sync_info();
        let inputs = self.board_inputs()?;
        let targets = routing::targets(&inputs.workspaces, &inputs.routes);
        Ok(board::build(
            &issues,
            &targets,
            &inputs.links,
            &inputs.sessions,
            &sync,
            now,
        ))
    }

    fn board_inputs(&self) -> Result<BoardInputs, String> {
        let (workspaces, routes) = self.registry()?;
        read(self.store.as_ref(), |store| {
            let links = store.linear_links()?;
            let mut sessions = Vec::new();
            for id in links.iter().filter_map(|l| l.session_id.as_deref()) {
                if let Some(session) = store.session(id)? {
                    sessions.push(session);
                }
            }
            Ok(BoardInputs {
                workspaces,
                routes,
                links,
                sessions,
            })
        })
        .map_err(internal)
    }

    /// An issue already read, by id or identifier (« ELO-142 », case ignored).
    fn known_issue(&self, id: &str) -> Option<Issue> {
        let state = self.lock();
        state
            .issues
            .iter()
            .chain(state.extra.iter().rev())
            .find(|i| i.id == id || i.identifier.eq_ignore_ascii_case(id))
            .cloned()
    }

    /// The card of one issue (embedded Linear: the issue open in the web view), read from
    /// Linear when it is not on the board. Blocks on the network: never on the interface's
    /// thread. `Ok(None)` without a key, or when Linear does not know the issue.
    pub fn issue_card(&self, identifier: &str, now: i64) -> Result<Option<Card>, String> {
        let issue = match self.known_issue(identifier) {
            Some(issue) => issue,
            None => {
                let Some(key) = self.key()? else {
                    return Ok(None);
                };
                let client = Client {
                    transport: self.transport.as_ref(),
                    key: &key,
                };
                match client.issue(identifier) {
                    Ok(issue) => {
                        let mut state = self.lock();
                        state.extra.retain(|i| i.id != issue.id);
                        state.extra.push(issue.clone());
                        let excess = state.extra.len().saturating_sub(MAX_EXTRA_ISSUES);
                        state.extra.drain(..excess);
                        issue
                    }
                    Err(ApiError::Graphql(_) | ApiError::Invalid(_)) => return Ok(None),
                    Err(error) => return Err(error.to_string()),
                }
            }
        };
        let inputs = self.board_inputs()?;
        let targets: Vec<Target> = routing::targets(&inputs.workspaces, &inputs.routes);
        let link = inputs.links.iter().find(|l| l.issue_id == issue.id);
        Ok(Some(board::card(
            &issue,
            &targets,
            link,
            &inputs.sessions,
            now,
        )))
    }

    /// Checks the key with Linear, then saves it in the keychain. Blocks on the network.
    /// Returns the new status's words.
    pub fn save_key(&self, pasted: &str) -> Result<String, String> {
        let key = secret::normalize_key(pasted)?;
        let client = Client {
            transport: self.transport.as_ref(),
            key: &key,
        };
        let viewer = client.viewer().map_err(|error| match error {
            ApiError::Unauthorized => tr!("Clé refusée par Linear.").to_string(),
            ApiError::Network(_) => {
                tr!("Linear injoignable : la clé n'est pas enregistrée.").to_string()
            }
            other => other.to_string(),
        })?;
        self.secrets.write(&key)?;
        {
            let mut state = self.lock();
            let same = matches!(&state.key, CachedKey::Present(old) if *old == key);
            state.key = CachedKey::Present(key);
            state.viewer = Some(viewer.name);
            state.error = None;
            if !same {
                state.generation += 1;
                state.issues.clear();
                state.extra.clear();
                state.fetched_at = None;
            }
            state.refresh_requested = true;
        }
        self.wake.notify_all();
        self.store.notify();
        Ok(self.key_status().label)
    }

    /// « Retirer la clé »: out of the keychain, and the issues read with it forgotten.
    pub fn remove_key(&self) -> Result<(), String> {
        self.secrets.delete()?;
        {
            let mut state = self.lock();
            state.key = CachedKey::Absent;
            state.generation += 1;
            state.issues.clear();
            state.extra.clear();
            state.viewer = None;
            state.error = None;
            state.fetched_at = None;
        }
        self.store.notify();
        Ok(())
    }

    /// « Lancer avec Claude »: records the launch (the session that starts in this workspace
    /// is linked to the issue), lets `open` bring the editor up with the prompt filled in (not
    /// sent: the user sends it), then moves the issue to « In Progress » in Linear. Blocks on
    /// the editor and the network. Returns the sentence to show.
    pub fn launch(
        &self,
        issue_id: &str,
        workspace_id: i64,
        editor_label: &str,
        now: i64,
        open: impl FnOnce(&Workspace, &str) -> Result<(), String>,
    ) -> Result<String, String> {
        let issue = self.known_issue(issue_id).ok_or_else(|| {
            tr!("Issue introuvable : une nouvelle lecture de Linear peut la ramener.").to_string()
        })?;
        let workspace = read(self.store.as_ref(), |store| store.workspace(workspace_id))
            .map_err(internal)?
            .filter(|w| w.status != WorkspaceStatus::Ignored)
            .ok_or_else(|| tr!("Workspace n° {0} introuvable.", workspace_id))?;
        let prompt = launch_prompt(&issue.identifier);
        read(self.store.as_ref(), |store| {
            store.record_linear_launch(&issue.id, &issue.identifier, workspace_id, now)
        })
        .map_err(internal)?;
        self.store.notify();

        if let Err(error) = open(&workspace, &prompt) {
            // Nothing opened: the issue is not waiting for a session.
            let _ = read(self.store.as_ref(), |store| {
                store.forget_linear_launch(&issue.id)
            });
            self.store.notify();
            return Err(error);
        }

        let moved = match self.key() {
            Ok(Some(key)) => Client {
                transport: self.transport.as_ref(),
                key: &key,
            }
            .start(&issue)
            .map_err(|e| e.to_string()),
            Ok(None) => Ok(None),
            Err(error) => Err(error),
        };
        let message = match moved {
            Ok(Some(state)) => {
                self.set_cached_state(&issue.id, &state);
                tr!(
                    "{0} s'ouvre avec la demande pré-remplie. {1} passe en {2}.",
                    editor_label,
                    issue.identifier,
                    state
                )
            }
            Ok(None) => tr!(
                "{0} s'ouvre avec la demande pré-remplie pour {1}.",
                editor_label,
                issue.identifier
            ),
            Err(error) => tr!(
                "{0} s'ouvre avec la demande pré-remplie. {1} reste en {2} : {3}",
                editor_label,
                issue.identifier,
                issue.state.name,
                error
            ),
        };
        self.store.notify();
        Ok(message)
    }

    fn set_cached_state(&self, issue_id: &str, name: &str) {
        let mut guard = self.lock();
        let state = &mut *guard;
        for issue in state.issues.iter_mut().chain(state.extra.iter_mut()) {
            if issue.id == issue_id {
                issue.state.name = name.to_string();
                issue.state.kind = "started".to_string();
            }
        }
    }

    /// What a workspace's page shows and edits.
    pub fn route(&self, workspace_id: i64) -> Result<Route, String> {
        read(self.store.as_ref(), |store| {
            store.linear_route(workspace_id)
        })
        .map_err(internal)
        .map(|route| {
            route.unwrap_or(Route {
                workspace_id,
                ..Route::default()
            })
        })
    }

    pub fn set_route(&self, route: &Route) -> Result<(), String> {
        read(self.store.as_ref(), |store| store.set_linear_route(route)).map_err(internal)?;
        self.store.notify();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Candidate;
    use crate::linear::api::tests::{
        AUTH_ERROR, FakeTransport, ISSUE_MOVED, ISSUES_LAST_PAGE, ONE_ISSUE, TEAM_STATES, VIEWER,
    };
    use crate::linear::board::Column;
    use crate::linear::secret::MemorySecret;
    use std::collections::BTreeSet;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const NOW: i64 = 5_000_000;

    struct TestStore {
        store: Mutex<Store>,
        notices: AtomicUsize,
    }

    impl StoreAccess for TestStore {
        fn with_store(&self, f: &mut dyn FnMut(&Store)) {
            f(&self.store.lock().unwrap());
        }

        fn notify(&self) {
            self.notices.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// One workspace, « portail », whose Linear project is « Portail client ».
    fn setup(key: Option<&str>) -> (Arc<LinearService>, Arc<FakeTransport>, Arc<TestStore>, i64) {
        let store = Store::open_in_memory().unwrap();
        let candidate = Candidate {
            key: PathBuf::from("/w/portail"),
            name: "portail".into(),
            folders: vec![PathBuf::from("/w/portail")],
            sources: BTreeSet::from(["cursor".to_string()]),
            ..Candidate::default()
        };
        store.upsert_candidates(&[candidate], 1).unwrap();
        let id = store.workspaces().unwrap()[0].id;
        store
            .set_linear_route(&Route {
                workspace_id: id,
                project: Some("Portail client".into()),
                ..Route::default()
            })
            .unwrap();
        let access = Arc::new(TestStore {
            store: Mutex::new(store),
            notices: AtomicUsize::new(0),
        });
        let transport = Arc::new(FakeTransport::default());
        let secrets: Arc<dyn SecretStore> = match key {
            Some(key) => Arc::new(MemorySecret::with(key)),
            None => Arc::new(MemorySecret::default()),
        };
        let service = LinearService::new(secrets, transport.clone(), access.clone());
        (service, transport, access, id)
    }

    #[test]
    fn without_a_key_nothing_is_asked() {
        let (service, transport, _, _) = setup(None);
        assert_eq!(service.key_status().state, KeyState::Unknown);
        service.sync(NOW).unwrap();
        assert!(transport.operations().is_empty());
        let status = service.key_status();
        assert_eq!(status.state, KeyState::Absent);
        assert_eq!(status.label, "Aucune clé enregistrée.");
        let board = service.board(NOW).unwrap();
        assert!(!board.connected);
        assert_eq!(board.subtitle, "Issues au label « claude ».");
    }

    #[test]
    fn a_failed_reading_keeps_the_last_issues() {
        let (service, transport, access, _) = setup(Some("lin_api_ok"));
        transport.reply("MiradorViewer", 200, VIEWER);
        transport.reply("MiradorIssues", 200, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let board = service.board(NOW).unwrap();
        assert_eq!(board.columns[0].cards.len(), 1);
        assert_eq!(board.columns[0].cards[0].identifier, "STU-3");
        assert_eq!(
            board.columns[0].cards[0].workspace_name.as_deref(),
            Some("portail")
        );
        assert_eq!(service.key_status().label, "Clé enregistrée pour Elouan.");
        assert!(access.notices.load(Ordering::SeqCst) >= 2);
        let calls = transport.calls.lock().unwrap().clone();
        assert!(calls.iter().all(|(_, c)| c["key"] == "lin_api_ok"));

        // Offline: the issue stays, with a sentence.
        *transport.offline.lock().unwrap() = true;
        assert!(service.sync(NOW + 60_000).is_err());
        let board = service.board(NOW + 60_000).unwrap();
        assert_eq!(board.columns[0].cards.len(), 1);
        assert_eq!(
            board.error.as_deref(),
            Some("Linear injoignable : vérifier la connexion.")
        );
        assert_eq!(
            board.subtitle,
            "Issues au label « claude », lues il y a 1 min."
        );
    }

    #[test]
    fn saves_a_key_only_when_linear_accepts_it() {
        let (service, transport, _, _) = setup(None);
        transport.reply("MiradorViewer", 401, AUTH_ERROR);
        assert_eq!(
            service.save_key(" lin_api_bad "),
            Err("Clé refusée par Linear.".to_string())
        );
        service.sync(NOW).unwrap();
        assert_eq!(service.key_status().state, KeyState::Absent);

        let (service, transport, _, _) = setup(None);
        transport.reply("MiradorViewer", 200, VIEWER);
        assert_eq!(
            service.save_key("lin_api_good").unwrap(),
            "Clé enregistrée pour Elouan."
        );
        assert_eq!(service.key_status().state, KeyState::Present);
        assert_eq!(
            service.secrets.read().unwrap().as_deref(),
            Some("lin_api_good")
        );

        service.remove_key().unwrap();
        assert_eq!(service.key_status().state, KeyState::Absent);
        assert_eq!(service.secrets.read().unwrap(), None);
        assert!(!service.board(NOW).unwrap().connected);
    }

    #[test]
    fn launching_links_opens_then_moves_the_issue() {
        let (service, transport, access, workspace) = setup(Some("k"));
        transport.reply("MiradorViewer", 200, VIEWER);
        transport.reply("MiradorIssues", 200, ISSUES_LAST_PAGE);
        transport.reply("MiradorTeamStates", 200, TEAM_STATES);
        transport.reply("MiradorMoveIssue", 200, ISSUE_MOVED);
        service.sync(NOW).unwrap();

        let mut opened = None;
        let message = service
            .launch("issue-stu-3", workspace, "Cursor", NOW, |w, prompt| {
                opened = Some((w.id, prompt.to_string()));
                Ok(())
            })
            .unwrap();
        assert_eq!(
            opened,
            Some((
                workspace,
                "Prends l'issue STU-3 avec le MCP Linear. Pose-moi tes questions avant de commencer."
                    .to_string()
            ))
        );
        assert_eq!(
            message,
            "Cursor s'ouvre avec la demande pré-remplie. STU-3 passe en In Progress."
        );
        let links = read(access.as_ref() as &dyn StoreAccess, |s| s.linear_links()).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].workspace_id, Some(workspace));
        assert_eq!(
            transport.operations()[2..],
            ["MiradorTeamStates", "MiradorMoveIssue"]
        );
        let board = service.board(NOW + 1000).unwrap();
        let card = &board.columns[1].cards[0];
        assert_eq!(card.column, Column::WithClaude);
        assert_eq!(card.state_label, "In Progress");
        assert_eq!(card.status_label.as_deref(), Some(board::SESSION_EXPECTED));
    }

    #[test]
    fn a_launch_that_cannot_open_is_forgotten() {
        let (service, transport, access, workspace) = setup(Some("k"));
        transport.reply("MiradorViewer", 200, VIEWER);
        transport.reply("MiradorIssues", 200, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let error = service
            .launch("STU-3", workspace, "Cursor", NOW, |_, _| {
                Err("Cursor n'a pas pu ouvrir /w/portail".into())
            })
            .unwrap_err();
        assert!(error.contains("Cursor"));
        assert!(
            read(access.as_ref() as &dyn StoreAccess, |s| s.linear_links())
                .unwrap()
                .is_empty()
        );
        assert!(
            service
                .launch("ELO-404", workspace, "Cursor", NOW, |_, _| Ok(()))
                .is_err()
        );
    }

    #[test]
    fn reads_an_issue_for_the_embedded_tab() {
        let (service, transport, _, _) = setup(Some("k"));
        transport.reply("MiradorIssue", 200, ONE_ISSUE);
        let card = service.issue_card("elo-150", NOW).unwrap().unwrap();
        assert_eq!(card.identifier, "ELO-150");
        assert!(card.can_launch);
        assert_eq!(card.workspace_id, None, "no label: no workspace takes it");
        // Kept: no second request.
        service.issue_card("ELO-150", NOW).unwrap();
        assert_eq!(transport.operations(), ["MiradorIssue"]);
    }

    #[test]
    fn routes_are_saved_per_workspace() {
        let (service, _, _, workspace) = setup(None);
        assert_eq!(
            service.route(workspace).unwrap().project.as_deref(),
            Some("Portail client")
        );
        service
            .set_route(&Route {
                workspace_id: workspace,
                team: Some("ELO".into()),
                project: None,
                label: None,
            })
            .unwrap();
        let route = service.route(workspace).unwrap();
        assert_eq!(route.team.as_deref(), Some("ELO"));
        assert_eq!(route.project, None);
        assert_eq!(
            service.route(999).unwrap(),
            Route {
                workspace_id: 999,
                ..Route::default()
            }
        );
    }

    #[test]
    fn polling_reads_at_once_then_waits() {
        let (service, transport, _, _) = setup(Some("k"));
        transport.reply("MiradorViewer", 200, VIEWER);
        transport.reply("MiradorIssues", 200, ISSUES_LAST_PAGE);
        service.set_window_open(true);
        service.start_polling();
        service.start_polling();
        for _ in 0..200 {
            if service.lock().fetched_at.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(service.lock().fetched_at.is_some());
        let issues_calls = || {
            transport
                .operations()
                .iter()
                .filter(|op| *op == "MiradorIssues")
                .count()
        };
        assert_eq!(issues_calls(), 1);
        service.request_refresh();
        for _ in 0..200 {
            if issues_calls() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(issues_calls(), 2);
    }
}
