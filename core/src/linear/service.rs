//! The Linear side of the core: the last issues read, the polling, the keys (one per Linear
//! workspace), « Lancer avec Claude ».
//!
//! Polling (cahier des charges, « Lecture »): every 60 s while the main window is open, every
//! 5 min otherwise; the interface says which ([`LinearService::set_window_open`]). No webhook:
//! it would need a public address. A failed reading keeps the issues of the last one and
//! shows a short sentence.
//!
//! The keys are read from the keychain once, by the polling thread (never on the interface's
//! thread: the system may ask the user first), then kept in memory.

use super::api::{ApiError, Catalog, Client, Transport, Viewer};
use super::board::{self, Board, Card, Shown, SyncInfo};
use super::choices::{self, LinkSettings};
use super::filter::Source;
use super::keys::{self, SavedKey};
use super::routing::{self, Target};
use super::secret::{self, SecretStore};
use super::{Issue, Link, Organization, Route, launch_prompt};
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
/// Between two readings of the teams and projects: they seldom change.
const CATALOG_INTERVAL_MS: i64 = 60 * 60_000;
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

fn id_of(organization: &Option<Organization>) -> Option<&str> {
    organization.as_ref().map(|o| o.id.as_str())
}

/// The Linear workspace an address names; one whose name is not known yet passes.
fn opens(organization: Option<&Organization>, url_key: &str) -> bool {
    organization.is_none_or(|o| o.url_key.eq_ignore_ascii_case(url_key))
}

/// Puts a reading away, unless its key was removed or replaced meanwhile. True when Linear told
/// something to keep with the key.
fn take_reading(state: &mut State, reading: Reading, now: i64) -> bool {
    let Some(connection) = state
        .connections
        .iter_mut()
        .flatten()
        .find(|c| c.saved.key == reading.key)
    else {
        return false;
    };
    let mut learned = false;
    if let Some(viewer) = reading.viewer {
        connection.checked = true;
        let (organization, name) = (Some(viewer.organization), Some(viewer.name));
        learned = connection.saved.organization != organization || connection.saved.viewer != name;
        connection.saved.organization = organization;
        connection.saved.viewer = name;
    }
    if let Some(catalog) = reading.catalog {
        connection.catalog = catalog;
        connection.catalog_at = Some(now);
    }
    match reading.issues {
        Ok(mut issues) => {
            for issue in &mut issues {
                issue.organization = connection.saved.organization.clone();
            }
            connection.issues = issues;
            connection.fetched_at = Some(now);
            connection.error = None;
        }
        Err(error) => {
            eprintln!("mirador: linear: {error:?}");
            connection.error = Some(error);
        }
    }
    learned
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
    /// « Aucune clé enregistrée. », « Connecté à Atelier Nord et Studio Bleu. »
    pub label: String,
    /// The last readings' failure.
    pub error: Option<String>,
}

/// What the board needs from the store.
struct BoardInputs {
    workspaces: Vec<Workspace>,
    routes: Vec<Route>,
    links: Vec<Link>,
    sessions: Vec<Session>,
}

/// A key and what was read with it: one Linear workspace.
struct Connection {
    saved: SavedKey,
    /// Linear said whose key it is since Mirador started (a workspace can be renamed).
    checked: bool,
    issues: Vec<Issue>,
    catalog: Catalog,
    catalog_at: Option<i64>,
    /// Last successful reading of the issues.
    fetched_at: Option<i64>,
    /// Last failure; worded when shown, in the language of the moment.
    error: Option<ApiError>,
}

impl Connection {
    fn new(saved: SavedKey) -> Self {
        Self {
            saved,
            checked: false,
            issues: Vec::new(),
            catalog: Catalog::default(),
            catalog_at: None,
            fetched_at: None,
            error: None,
        }
    }

    /// The Linear workspace's id; empty while it is not known.
    fn id(&self) -> &str {
        self.saved
            .organization
            .as_ref()
            .map_or("", |o| o.id.as_str())
    }

    fn name(&self) -> String {
        match &self.saved.organization {
            Some(organization) if !organization.name.is_empty() => organization.name.clone(),
            _ => tr!("Workspace Linear").to_string(),
        }
    }
}

/// A Linear workspace in « Réglages › Clés API ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionView {
    /// To hand back to [`LinearService::remove_key`].
    pub id: String,
    /// « Atelier Nord ».
    pub name: String,
    /// « Clé enregistrée pour Elouan. »
    pub label: String,
    /// The last reading's failure.
    pub error: Option<String>,
}

/// What one reading of a Linear workspace brought.
struct Reading {
    key: String,
    viewer: Option<Viewer>,
    catalog: Option<Catalog>,
    issues: Result<Vec<Issue>, ApiError>,
}

#[derive(Default)]
struct State {
    /// `None`: the keychain has not been read yet.
    connections: Option<Vec<Connection>>,
    /// Read one by one (embedded Linear), most recent last.
    extra: Vec<Issue>,
    attempted_at: Option<i64>,
    /// The keychain's last failure.
    keychain_error: Option<String>,
    window_open: bool,
    refresh_requested: bool,
    syncing: bool,
    polling: bool,
}

impl State {
    fn connections(&self) -> &[Connection] {
        self.connections.as_deref().unwrap_or_default()
    }

    /// One sentence for the page: the workspace is named when several are read and they do not
    /// all fail the same way.
    fn error(&self) -> Option<String> {
        if self.keychain_error.is_some() {
            return self.keychain_error.clone();
        }
        let connections = self.connections();
        let failed: Vec<(&Connection, String)> = connections
            .iter()
            .filter_map(|c| c.error.as_ref().map(|e| (c, e.to_string())))
            .collect();
        let (_, first) = failed.first()?;
        if failed.len() == connections.len() && failed.iter().all(|(_, e)| e == first) {
            return Some(first.clone());
        }
        let sentences: Vec<String> = failed
            .iter()
            .map(|(c, e)| tr!("{0} : {1}", c.name(), e))
            .collect();
        Some(sentences.join(" "))
    }
}

pub struct LinearService {
    secrets: Arc<dyn SecretStore>,
    transport: Arc<dyn Transport>,
    store: Arc<dyn StoreAccess>,
    state: Mutex<State>,
    /// Held while the keychain item changes: two keys saved at once must both stay. Taken before
    /// `state`, never while holding it.
    item: Mutex<()>,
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
            item: Mutex::new(()),
            wake: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_item(&self) -> MutexGuard<'_, ()> {
        self.item
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn client<'a>(&'a self, key: &'a str) -> Client<'a> {
        Client {
            transport: self.transport.as_ref(),
            key,
        }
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

    /// The keys, read from the keychain the first time.
    fn keys(&self) -> Result<Vec<SavedKey>, String> {
        let _item = self.lock_item();
        self.keys_locked()
    }

    /// [`Self::keys`], the item's lock held by the caller.
    fn keys_locked(&self) -> Result<Vec<SavedKey>, String> {
        let known = |state: &State| {
            state
                .connections
                .as_ref()
                .map(|all| all.iter().map(|c| c.saved.clone()).collect())
        };
        if let Some(keys) = known(&self.lock()) {
            return Ok(keys);
        }
        // Outside the state's lock: the system may ask the user before answering.
        let read = match self.secrets.read()? {
            Some(item) => keys::decode(&item)?,
            None => Vec::new(),
        };
        self.lock().connections = Some(read.iter().cloned().map(Connection::new).collect());
        Ok(read)
    }

    /// Writes the keys in the keychain; the item's lock held by the caller.
    fn write_keys(&self, keys: &[SavedKey]) -> Result<(), String> {
        match keys::encode(keys) {
            Some(item) => self.secrets.write(&item),
            None => self.secrets.delete(),
        }
    }

    /// Reads every Linear workspace once. Blocks on the network: never on the interface's
    /// thread. One that fails keeps its last issues and does not stop the others.
    pub fn sync(&self, now: i64) -> Result<(), String> {
        let keys = match self.keys() {
            Ok(keys) => keys,
            Err(error) => {
                {
                    let mut state = self.lock();
                    state.attempted_at = Some(now);
                    state.keychain_error = Some(error.clone());
                }
                self.store.notify();
                return Err(error);
            }
        };
        // Per key: whether Linear still has to say whose it is, and to list its teams.
        let wanted: Vec<(String, bool, bool)> = {
            let mut state = self.lock();
            state.keychain_error = None;
            if keys.is_empty() {
                state.attempted_at = Some(now);
                return Ok(());
            }
            if state.syncing {
                return Ok(());
            }
            state.syncing = true;
            state
                .connections()
                .iter()
                .map(|c| {
                    let stale = c
                        .catalog_at
                        .is_none_or(|at| now - at >= CATALOG_INTERVAL_MS);
                    (c.saved.key.clone(), !c.checked, stale)
                })
                .collect()
        };
        self.store.notify();

        let labels = self.labels();
        let readings: Vec<Reading> = wanted
            .into_iter()
            .map(|(key, check, stale)| {
                let client = self.client(&key);
                let viewer = check.then(|| client.viewer().ok()).flatten();
                let issues = client.issues(&labels);
                // Its teams and projects only once the issues came: a refused key or a cut
                // network is not asked twice. A failure here is not worth a sentence.
                let catalog = (stale && issues.is_ok())
                    .then(|| client.catalog())
                    .and_then(|read| {
                        read.inspect_err(|e| eprintln!("mirador: linear: catalog: {e:?}"))
                            .ok()
                    });
                Reading {
                    viewer,
                    catalog,
                    issues,
                    key,
                }
            })
            .collect();

        let learned = {
            let mut state = self.lock();
            state.syncing = false;
            state.attempted_at = Some(now);
            let mut learned = false;
            for reading in readings {
                learned |= take_reading(&mut state, reading, now);
            }
            learned
        };
        if learned {
            self.save_learned_names();
        }
        self.store.notify();
        match self.lock().error() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Linear said which workspace a key opens, or its new name: kept with the key. Not being
    /// able to write it only means asking again next time.
    fn save_learned_names(&self) {
        let _item = self.lock_item();
        let keys: Vec<SavedKey> = {
            let mut state = self.lock();
            let Some(connections) = state.connections.as_mut() else {
                return;
            };
            // A key saved alone turned out to open a workspace that has a newer key.
            let ids: Vec<String> = connections.iter().map(|c| c.id().to_string()).collect();
            let mut index = 0;
            connections.retain(|_| {
                let id = &ids[index];
                index += 1;
                id.is_empty() || !ids[index..].contains(id)
            });
            connections.iter().map(|c| c.saved.clone()).collect()
        };
        if let Err(error) = self.write_keys(&keys) {
            eprintln!("mirador: linear: {error}");
        }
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
            has_key: state.connections.as_ref().is_none_or(|c| !c.is_empty()),
            // The oldest: no issue shown was read before.
            fetched_at: state
                .connections()
                .iter()
                .filter_map(|c| c.fetched_at)
                .min(),
            error: state.error(),
            // The keychain not read yet: a reading is on its way.
            syncing: state.syncing || state.connections.is_none(),
        }
    }

    pub fn key_status(&self) -> KeyStatus {
        let state = self.lock();
        let names: Vec<String> = state
            .connections()
            .iter()
            .filter(|c| c.saved.organization.is_some())
            .map(Connection::name)
            .collect();
        let (key_state, label) = match (&state.connections, names.as_slice()) {
            (None, _) => (KeyState::Unknown, tr!("Lecture du trousseau…").to_string()),
            (Some(all), _) if all.is_empty() => {
                (KeyState::Absent, tr!("Aucune clé enregistrée.").to_string())
            }
            (Some(_), []) => (KeyState::Present, tr!("Clé enregistrée.").to_string()),
            (Some(_), [one]) => (KeyState::Present, tr!("Connecté à {0}.", one)),
            (Some(_), [rest @ .., last]) => (
                KeyState::Present,
                tr!("Connecté à {0} et {1}.", rest.join(", "), last),
            ),
        };
        KeyStatus {
            state: key_state,
            label,
            error: state.error().filter(|_| key_state != KeyState::Absent),
        }
    }

    /// One line per key, in the order they were added.
    pub fn connections(&self) -> Vec<ConnectionView> {
        self.lock()
            .connections()
            .iter()
            .map(|c| ConnectionView {
                id: c.id().to_string(),
                name: c.name(),
                label: match &c.saved.viewer {
                    Some(name) if !name.is_empty() => tr!("Clé enregistrée pour {0}.", name),
                    _ => tr!("Clé enregistrée.").to_string(),
                },
                error: c.error.as_ref().map(ToString::to_string),
            })
            .collect()
    }

    /// The Linear workspaces read, with their teams and projects.
    fn sources(&self) -> Vec<Source> {
        self.lock()
            .connections()
            .iter()
            .filter_map(|c| {
                Some(Source {
                    organization: c.saved.organization.clone()?,
                    catalog: c.catalog.clone(),
                })
            })
            .collect()
    }

    /// The board, from the last readings and the registry. No network.
    pub fn board(&self, shown: &Shown, now: i64) -> Result<Board, String> {
        let issues: Vec<Issue> = self
            .lock()
            .connections()
            .iter()
            .flat_map(|c| c.issues.iter().cloned())
            .collect();
        let sync = self.sync_info();
        let sources = self.sources();
        let inputs = self.board_inputs()?;
        let targets = routing::targets(&inputs.workspaces, &inputs.routes);
        Ok(board::build(
            &board::Input {
                issues: &issues,
                sources: &sources,
                targets: &targets,
                links: &inputs.links,
                sessions: &inputs.sessions,
                sync: &sync,
            },
            shown,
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

    /// An issue already read, by id or identifier (« ELO-142 », case ignored); in the Linear
    /// workspace of `url_key` when it is given.
    fn known_issue(&self, id: &str, url_key: Option<&str>) -> Option<Issue> {
        let state = self.lock();
        state
            .connections()
            .iter()
            .flat_map(|c| c.issues.iter())
            .chain(state.extra.iter().rev())
            .find(|i| {
                (i.id == id || i.identifier.eq_ignore_ascii_case(id))
                    && url_key.is_none_or(|key| opens(i.organization.as_ref(), key))
            })
            .cloned()
    }

    /// The card of one issue (embedded Linear: the issue open in the web view), read from
    /// Linear when it is not on the board. `url_key` is the Linear workspace in its address: two
    /// can both have an « ELO-142 ». Blocks on the network: never on the interface's thread.
    /// `Ok(None)` without a key for that workspace, or when Linear does not know the issue.
    pub fn issue_card(
        &self,
        identifier: &str,
        url_key: Option<&str>,
        now: i64,
    ) -> Result<Option<Card>, String> {
        let issue = match self.known_issue(identifier, url_key) {
            Some(issue) => issue,
            None => match self.read_issue(identifier, url_key)? {
                Some(issue) => issue,
                None => return Ok(None),
            },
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

    fn read_issue(&self, identifier: &str, url_key: Option<&str>) -> Result<Option<Issue>, String> {
        let keys = self.keys()?;
        let fits =
            |saved: &&SavedKey| url_key.is_none_or(|key| opens(saved.organization.as_ref(), key));
        for saved in keys.iter().filter(fits) {
            match self.client(&saved.key).issue(identifier) {
                Ok(mut issue) => {
                    issue.organization = saved.organization.clone();
                    let mut state = self.lock();
                    state.extra.retain(|i| i.id != issue.id);
                    state.extra.push(issue.clone());
                    let excess = state.extra.len().saturating_sub(MAX_EXTRA_ISSUES);
                    state.extra.drain(..excess);
                    return Ok(Some(issue));
                }
                Err(ApiError::Graphql(_) | ApiError::Invalid(_)) => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(None)
    }

    /// Checks the key with Linear, then saves it in the keychain, next to those of the other
    /// Linear workspaces; a new key for the same one takes the old one's place. Blocks on the
    /// network. Returns the new status's words.
    pub fn save_key(&self, pasted: &str) -> Result<String, String> {
        let key = secret::normalize_key(pasted)?;
        let viewer = self.client(&key).viewer().map_err(|error| match error {
            ApiError::Unauthorized => tr!("Clé refusée par Linear.").to_string(),
            ApiError::Network(_) => {
                tr!("Linear injoignable : la clé n'est pas enregistrée.").to_string()
            }
            other => other.to_string(),
        })?;
        let saved = SavedKey {
            key,
            organization: Some(viewer.organization.clone()),
            viewer: Some(viewer.name),
        };
        let takes_place = |old: &SavedKey| {
            old.key == saved.key
                || old
                    .organization
                    .as_ref()
                    .is_some_and(|o| o.id == viewer.organization.id)
        };
        {
            let _item = self.lock_item();
            // Never written before the others are read: they would be lost.
            let mut keys = self.keys_locked()?;
            match keys.iter_mut().find(|old| takes_place(old)) {
                Some(old) => *old = saved.clone(),
                None => keys.push(saved.clone()),
            }
            self.write_keys(&keys)?;
            let mut state = self.lock();
            state.keychain_error = None;
            state.refresh_requested = true;
            let connections = state.connections.get_or_insert_default();
            match connections.iter_mut().find(|c| takes_place(&c.saved)) {
                Some(connection) => {
                    // Another account may not see the same issues; they show until then.
                    connection.saved = saved;
                    connection.checked = true;
                    connection.catalog_at = None;
                    connection.error = None;
                }
                None => connections.push(Connection {
                    checked: true,
                    ..Connection::new(saved)
                }),
            }
        }
        self.wake.notify_all();
        self.store.notify();
        Ok(self.key_status().label)
    }

    /// « Retirer » on a Linear workspace ([`ConnectionView::id`]): its key out of the keychain,
    /// the issues read with it forgotten. What was linked to it stays, for when a key comes back.
    pub fn remove_key(&self, id: &str) -> Result<(), String> {
        self.keep_keys(|saved| saved.organization.as_ref().map_or("", |o| o.id.as_str()) != id)
    }

    /// Every key.
    pub fn remove_keys(&self) -> Result<(), String> {
        self.keep_keys(|_| false)
    }

    fn keep_keys(&self, keep: impl Fn(&SavedKey) -> bool) -> Result<(), String> {
        {
            let _item = self.lock_item();
            let mut keys = self.keys_locked()?;
            keys.retain(&keep);
            self.write_keys(&keys)?;
            let mut state = self.lock();
            if let Some(connections) = state.connections.as_mut() {
                connections.retain(|c| keep(&c.saved));
            }
            state.extra.clear();
            state.keychain_error = None;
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
        let issue = self.known_issue(issue_id, None).ok_or_else(|| {
            tr!("Issue introuvable : une nouvelle lecture de Linear peut la ramener.").to_string()
        })?;
        let workspace = read(self.store.as_ref(), |store| store.workspace(workspace_id))
            .map_err(internal)?
            .filter(|w| w.status != WorkspaceStatus::Ignored)
            .ok_or_else(|| tr!("Workspace n° {0} introuvable.", workspace_id))?;
        let several = self.lock().connections().len() > 1;
        let url = Some(issue.url.as_str()).filter(|url| several && !url.is_empty());
        let prompt = launch_prompt(&issue.identifier, url);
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

        // With the key of the issue's own Linear workspace.
        let moved = self.keys().and_then(|keys| {
            keys.iter()
                .find(|k| id_of(&k.organization) == id_of(&issue.organization))
                .map_or(Ok(None), |saved| {
                    self.client(&saved.key)
                        .start(&issue)
                        .map_err(|e| e.to_string())
                })
        });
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
        let read = state.connections.iter_mut().flatten();
        for issue in read
            .flat_map(|c| c.issues.iter_mut())
            .chain(state.extra.iter_mut())
        {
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

    /// « Linear » on a workspace's page: what it is linked to, and what it can be.
    pub fn link_settings(&self, workspace_id: i64) -> Result<LinkSettings, String> {
        let workspace =
            read(self.store.as_ref(), |store| store.workspace(workspace_id)).map_err(internal)?;
        Ok(choices::settings(
            self.route(workspace_id)?,
            workspace.as_ref(),
            &self.sources(),
        ))
    }

    /// Links a workspace. A project left from another Linear workspace is dropped.
    pub fn set_route(&self, route: &Route) -> Result<(), String> {
        let mut route = route.clone();
        let source = self
            .sources()
            .into_iter()
            .find(|s| Some(&s.organization.id) == route.organization.as_ref());
        if let (Some(source), Some(project)) = (source, &route.project) {
            let projects = &source.catalog.projects;
            let known = projects
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(project.trim()) || p.id == project.trim());
            if !projects.is_empty() && !known {
                route.project = None;
            }
        }
        read(self.store.as_ref(), |store| store.set_linear_route(&route)).map_err(internal)?;
        self.store.notify();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Candidate;
    use crate::linear::api::tests::{
        AUTH_ERROR, CATALOG, FakeTransport, ISSUE_MOVED, ISSUES_LAST_PAGE, ONE_ISSUE, TEAM_STATES,
        VIEWER,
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

    const VIEWER_OTHER: &str = include_str!("fixtures/viewer_other.json");
    const ISSUES_OTHER: &str = include_str!("fixtures/issues_other.json");

    fn saved_keys(service: &LinearService) -> Vec<String> {
        let item = service.secrets.read().unwrap().unwrap_or_default();
        keys::decode(&item)
            .unwrap()
            .into_iter()
            .map(|k| k.key)
            .collect()
    }

    /// « Atelier Nord » (STU-3, project Portail client) and « Studio Bleu » (STU-3 too, no
    /// project), both read once.
    fn two_workspaces() -> (Arc<LinearService>, Arc<FakeTransport>, Arc<TestStore>, i64) {
        let (service, transport, access, workspace) = setup(None);
        transport.reply_to("lin_api_a", "MiradorViewer", 200, VIEWER);
        transport.reply_to("lin_api_a", "MiradorIssues", 200, ISSUES_LAST_PAGE);
        transport.reply_to("lin_api_a", "MiradorCatalog", 200, CATALOG);
        transport.reply_to("lin_api_b", "MiradorViewer", 200, VIEWER_OTHER);
        transport.reply_to("lin_api_b", "MiradorIssues", 200, ISSUES_OTHER);
        service.save_key("lin_api_a").unwrap();
        assert_eq!(
            service.save_key("lin_api_b").unwrap(),
            "Connecté à Atelier Nord et Studio Bleu."
        );
        service.sync(NOW).unwrap();
        (service, transport, access, workspace)
    }

    #[test]
    fn one_key_per_linear_workspace() {
        let (service, transport, _, _) = two_workspaces();
        assert_eq!(saved_keys(&service), ["lin_api_a", "lin_api_b"]);
        let board = service.board(&Shown::default(), NOW).unwrap();
        let cards = &board.columns[0].cards;
        assert_eq!(cards.len(), 2);
        // The other workspace's was changed last.
        assert_eq!(cards[0].organization_name.as_deref(), Some("Studio Bleu"));
        assert_eq!(cards[1].organization_name.as_deref(), Some("Atelier Nord"));

        // A new key for the same workspace takes the old one's place.
        transport.reply_to("lin_api_a2", "MiradorViewer", 200, VIEWER);
        service.save_key("lin_api_a2").unwrap();
        assert_eq!(saved_keys(&service), ["lin_api_a2", "lin_api_b"]);

        // Removed: its issues go, the other's stay.
        service.remove_key("org-studio").unwrap();
        assert_eq!(saved_keys(&service), ["lin_api_a2"]);
        let connections = service.connections();
        assert_eq!(connections.len(), 1);
        assert_eq!(connections[0].name, "Atelier Nord");
        assert_eq!(connections[0].label, "Clé enregistrée pour Elouan.");
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(board.columns[0].cards.len(), 1);
    }

    #[test]
    fn a_refused_key_does_not_stop_the_others() {
        let (service, transport, _, _) = two_workspaces();
        transport.replace("lin_api_a", "MiradorIssues", 401, AUTH_ERROR);
        assert!(service.sync(NOW + 60_000).is_err());
        let board = service.board(&Shown::default(), NOW + 60_000).unwrap();
        assert_eq!(board.columns[0].cards.len(), 2, "its last issues stay");
        assert_eq!(
            board.error.as_deref(),
            Some(
                "Atelier Nord : Clé Linear refusée : une autre clé s'enregistre dans Réglages › Clés API."
            )
        );
        let connections = service.connections();
        assert!(connections[0].error.is_some());
        assert_eq!(connections[1].error, None);
        // Everything offline: said once.
        *transport.offline.lock().unwrap() = true;
        assert_eq!(
            service.sync(NOW + 120_000),
            Err("Linear injoignable : vérifier la connexion.".to_string())
        );
    }

    #[test]
    fn a_workspace_takes_the_issues_of_what_it_is_linked_to() {
        let (service, transport, _, workspace) = two_workspaces();
        let card_of = |title: &str| {
            let board = service.board(&Shown::default(), NOW).unwrap();
            let cards = board.columns[0].cards.clone();
            cards.into_iter().find(|c| c.title == title).unwrap()
        };
        let link = |organization: &str, team: Option<&str>, project: Option<&str>| {
            service
                .set_route(&Route {
                    workspace_id: workspace,
                    organization: Some(organization.into()),
                    team: team.map(str::to_string),
                    project: project.map(str::to_string),
                    label: None,
                })
                .unwrap();
        };
        // The whole of « Studio Bleu ».
        link("org-studio", None, None);
        let tariffs = card_of("Refaire la page des tarifs");
        assert_eq!(tariffs.workspace_id, Some(workspace));
        assert_eq!(tariffs.route_label, "Workspace Linear Studio Bleu");
        assert_eq!(card_of("Page de connexion").workspace_id, None);
        // The team « STU » of « Atelier Nord », not its namesake.
        link("org-atelier", Some("STU"), None);
        assert_eq!(card_of("Page de connexion").route_label, "Équipe STU");
        assert_eq!(card_of("Refaire la page des tarifs").workspace_id, None);
        assert_eq!(
            service.link_settings(workspace).unwrap().link_label,
            "Atelier Nord, Studio (STU)"
        );
        // A project of another Linear workspace is dropped.
        link("org-atelier", None, Some("Refonte"));
        assert_eq!(service.route(workspace).unwrap().project, None);

        // The issue moves with its own workspace's key.
        transport.reply_to("lin_api_b", "MiradorTeamStates", 200, TEAM_STATES);
        transport.reply_to("lin_api_b", "MiradorMoveIssue", 200, ISSUE_MOVED);
        let message = service
            .launch(
                "issue-other-stu-3",
                workspace,
                "Cursor",
                NOW,
                |_, prompt| {
                    assert!(prompt.contains("linear.app/studio-bleu/issue/STU-3"));
                    Ok(())
                },
            )
            .unwrap();
        assert!(message.contains("In Progress"), "{message}");
    }

    #[test]
    fn an_address_names_the_linear_workspace() {
        let (service, _, _, _) = two_workspaces();
        let title = |url_key: &str| {
            service
                .issue_card("STU-3", Some(url_key), NOW)
                .unwrap()
                .map(|c| c.title)
        };
        assert_eq!(title("atelier").as_deref(), Some("Page de connexion"));
        assert_eq!(
            title("Studio-Bleu").as_deref(),
            Some("Refaire la page des tarifs")
        );
        assert_eq!(title("ailleurs"), None, "no key for that one");
    }

    #[test]
    fn a_key_saved_alone_learns_its_workspace() {
        let (service, transport, _, _) = setup(Some("lin_api_old"));
        transport.reply("MiradorViewer", 200, VIEWER);
        transport.reply("MiradorIssues", 200, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let item = service.secrets.read().unwrap().unwrap();
        let saved = keys::decode(&item).unwrap();
        assert_eq!(saved[0].key, "lin_api_old");
        assert_eq!(
            saved[0].organization.as_ref().map(|o| o.name.as_str()),
            Some("Atelier Nord")
        );
        // Asked once per launch; the teams, once an hour.
        service.sync(NOW + 60_000).unwrap();
        let asked = |name: &str| {
            let operations = transport.operations();
            operations.iter().filter(|op| *op == name).count()
        };
        assert_eq!(asked("MiradorViewer"), 1);
        assert_eq!(asked("MiradorIssues"), 2);
    }

    #[test]
    fn an_unreadable_item_is_never_written_over() {
        let (service, transport, _, _) = setup(Some("{\"version\": 1, broken"));
        transport.reply("MiradorViewer", 200, VIEWER);
        assert!(service.save_key("lin_api_new").is_err());
        assert_eq!(
            service.secrets.read().unwrap().as_deref(),
            Some("{\"version\": 1, broken")
        );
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
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert!(!board.connected);
        assert_eq!(board.subtitle, "Issues au label « claude ».");
    }

    #[test]
    fn a_failed_reading_keeps_the_last_issues() {
        let (service, transport, access, _) = setup(Some("lin_api_ok"));
        transport.reply("MiradorViewer", 200, VIEWER);
        transport.reply("MiradorIssues", 200, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(board.columns[0].cards.len(), 1);
        assert_eq!(board.columns[0].cards[0].identifier, "STU-3");
        assert_eq!(
            board.columns[0].cards[0].workspace_name.as_deref(),
            Some("portail")
        );
        assert_eq!(service.key_status().label, "Connecté à Atelier Nord.");
        assert!(access.notices.load(Ordering::SeqCst) >= 2);
        let calls = transport.calls.lock().unwrap().clone();
        assert!(calls.iter().all(|(_, c)| c["key"] == "lin_api_ok"));

        // Offline: the issue stays, with a sentence.
        *transport.offline.lock().unwrap() = true;
        assert!(service.sync(NOW + 60_000).is_err());
        let board = service.board(&Shown::default(), NOW + 60_000).unwrap();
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
            "Connecté à Atelier Nord."
        );
        assert_eq!(service.key_status().state, KeyState::Present);
        assert_eq!(saved_keys(&service), ["lin_api_good"]);

        service.remove_keys().unwrap();
        assert_eq!(service.key_status().state, KeyState::Absent);
        assert_eq!(service.secrets.read().unwrap(), None);
        assert!(!service.board(&Shown::default(), NOW).unwrap().connected);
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
            transport.operations()[3..],
            ["MiradorTeamStates", "MiradorMoveIssue"]
        );
        let board = service.board(&Shown::default(), NOW + 1000).unwrap();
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
        let card = service.issue_card("elo-150", None, NOW).unwrap().unwrap();
        assert_eq!(card.identifier, "ELO-150");
        assert!(card.can_launch);
        assert_eq!(
            card.workspace_id, None,
            "another project than the workspace's"
        );
        // Kept: no second request.
        service.issue_card("ELO-150", None, NOW).unwrap();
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
                organization: Some("org-atelier".into()),
                team: Some("ELO".into()),
                project: None,
                label: None,
            })
            .unwrap();
        let route = service.route(workspace).unwrap();
        assert_eq!(route.organization.as_deref(), Some("org-atelier"));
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
            if service.sync_info().fetched_at.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(service.sync_info().fetched_at.is_some());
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
