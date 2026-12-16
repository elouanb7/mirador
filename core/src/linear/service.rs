//! The Linear side of the core: the pages read, the polling, the keys (one per Linear
//! workspace), moving an issue, « Lancer avec Claude ».
//!
//! Reading (cahier des charges, « Lecture »): the first page of each column as soon as the board
//! asks, the next one when the user reaches its end; then, every 60 s while the main window is
//! open (every 5 min otherwise), only the issues changed since: they move from column to column,
//! and an archived one leaves. The interface says when the window opens
//! ([`LinearService::set_window_open`]). No webhook: it would need a public address. A failed
//! reading keeps what was read and shows a short sentence. A column the page hides is not read
//! until it shows again. An issue in full ([`super::detail`]) is read when the user opens it.
//!
//! The keys are read from the keychain once, by the polling thread (never on the interface's
//! thread: the system may ask the user first), then kept in memory.

use super::api::{self, ApiError, Catalog, Client, Transport, WorkflowState};
use super::board::{self, Board, Card, Loaded, Shown, SyncInfo};
use super::choices::{self, LinkSettings};
use super::columns;
use super::detail::{self, Detail};
use super::filter::{self, Source};
use super::keys::{self, SavedKey};
use super::routing::{self, Target};
use super::search::Search;
use super::secret::{self, SecretStore};
use super::{Issue, IssueState, Link, Organization, Route, launch_prompt};
use crate::model::{Session, Workspace, WorkspaceStatus};
use crate::server::ServerHandle;
use crate::store::{Store, StoreError};
use crate::util::now_ms;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Between two readings while the main window is open.
pub const ACTIVE_INTERVAL_MS: i64 = 60_000;
/// Between two readings otherwise.
pub const IDLE_INTERVAL_MS: i64 = 5 * 60_000;
/// Between two readings of the teams, their workflows, the projects: they seldom change.
const CATALOG_INTERVAL_MS: i64 = 60 * 60_000;
/// Issues read one by one for the embedded Linear tab and the panel, kept for « Lancer avec
/// Claude ».
const MAX_EXTRA_ISSUES: usize = 20;
/// The changes are asked from a little before the last reading: the Mac's clock and Linear's
/// may differ, and an issue read twice is placed the same.
const CHANGES_MARGIN_MS: i64 = 2 * 60_000;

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

/// Linear's date format, from a time in milliseconds.
fn iso(at_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at_ms)
        .unwrap_or_default()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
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

/// A column's issues read in one Linear workspace.
#[derive(Debug, Default)]
struct Page {
    issues: Vec<Issue>,
    /// The next page's cursor; `None`: Linear has no more.
    cursor: Option<String>,
    /// The reading it comes from ([`State::generation`]); `None`: never read.
    read_in: Option<u64>,
    /// « Voir plus »: the next page is wanted.
    wanted: bool,
}

/// A key and what was read with it: one Linear workspace.
struct Connection {
    saved: SavedKey,
    /// Linear said whose key it is since Mirador started (a workspace can be renamed).
    checked: bool,
    /// The key's owner: « Moi » among the assignees.
    viewer_id: Option<String>,
    catalog: Catalog,
    catalog_at: Option<i64>,
    /// By column ([`columns::key`]).
    pages: HashMap<String, Page>,
    /// When the pages or the changes were last read: the next changes are asked from there.
    since: Option<i64>,
    /// The issues assigned to the key's owner and still to do.
    mine: Vec<String>,
    /// Last successful reading.
    fetched_at: Option<i64>,
    /// Last failure; worded when shown, in the language of the moment.
    error: Option<ApiError>,
}

impl Connection {
    fn new(saved: SavedKey) -> Self {
        Self {
            saved,
            checked: false,
            viewer_id: None,
            catalog: Catalog::default(),
            catalog_at: None,
            pages: HashMap::new(),
            since: None,
            mine: Vec::new(),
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

    fn source(&self) -> Option<Source> {
        Some(Source {
            organization: self.saved.organization.clone()?,
            catalog: self.catalog.clone(),
            viewer_id: self.viewer_id.clone(),
        })
    }

    fn issues(&self) -> impl Iterator<Item = &Issue> {
        self.pages.values().flat_map(|p| p.issues.iter())
    }

    /// Puts an issue in the column of its state, out of any other: the most recently changed
    /// version wins. `keep: false` only takes it out (archived, or no longer kept by the
    /// filters). One already read is never lost: it goes to its column even if that one is not
    /// read (hidden).
    fn place(&mut self, mut issue: Issue, keep: bool) {
        let (mut read, mut newer_known) = (false, false);
        for page in self.pages.values_mut() {
            page.issues.retain(|known| {
                if known.id != issue.id {
                    return true;
                }
                read = true;
                let newer = known.updated_at > issue.updated_at;
                newer_known |= newer;
                newer
            });
        }
        if newer_known || !keep || issue.archived {
            return;
        }
        issue.organization = self.saved.organization.clone();
        let key = columns::key_of(&issue.state);
        let page = if read {
            Some(self.pages.entry(key).or_default())
        } else {
            self.pages.get_mut(&key)
        };
        if let Some(page) = page {
            page.issues.push(issue);
        }
    }

    /// Whether an issue read again still belongs on the board. Linear alone searches the
    /// descriptions: one it already found stays.
    fn keeps(&self, issue: &Issue, filter: &filter::Filter, search: Option<&Search>) -> bool {
        let issue = Issue {
            organization: self.saved.organization.clone(),
            ..issue.clone()
        };
        filter::matches(&issue, filter, self.viewer_id.as_deref())
            && search.is_none_or(|search| {
                search.matches(&issue) || self.issues().any(|known| known.id == issue.id)
            })
    }

    /// Its team's states, as read with the teams.
    fn team_states(&self, team_id: &str) -> Vec<WorkflowState> {
        self.catalog
            .states
            .iter()
            .filter(|s| s.team_id == team_id)
            .cloned()
            .collect()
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

/// A page to ask Linear for.
struct Job {
    column: String,
    filter: Value,
    first: u32,
    after: Option<String>,
}

/// What one reading of a Linear workspace brought.
#[derive(Default)]
struct Reading {
    pages: Vec<(Job, Vec<Issue>, Option<String>)>,
    /// The changes, and whether they were all read.
    changes: Option<(Vec<Issue>, bool)>,
    mine: Option<Vec<String>>,
    error: Option<ApiError>,
}

#[derive(Default)]
struct State {
    /// `None`: the keychain has not been read yet.
    connections: Option<Vec<Connection>>,
    /// Read one by one (embedded Linear, an issue's panel), most recent last.
    extra: Vec<Issue>,
    /// What the board shows: the pages are read for it.
    shown: Shown,
    /// Counts the times the pages had to be read again (other filters, another search,
    /// « Actualiser »).
    generation: u64,
    attempted_at: Option<i64>,
    /// The keychain's last failure.
    keychain_error: Option<String>,
    window_open: bool,
    refresh_requested: bool,
    /// A page is to be read now: new filters, a column shown again, « Voir plus ».
    pages_pending: bool,
    syncing: bool,
    polling: bool,
}

impl State {
    fn connections(&self) -> &[Connection] {
        self.connections.as_deref().unwrap_or_default()
    }

    fn connections_mut(&mut self) -> impl Iterator<Item = &mut Connection> {
        self.connections.iter_mut().flatten()
    }

    fn connection_mut(&mut self, key: &str) -> Option<&mut Connection> {
        self.connections_mut().find(|c| c.saved.key == key)
    }

    fn sources(&self) -> Vec<Source> {
        self.connections()
            .iter()
            .filter_map(Connection::source)
            .collect()
    }

    /// Remembers an issue read alone, the oldest ones going.
    fn keep_extra(&mut self, issue: Issue) {
        self.extra.retain(|i| i.id != issue.id);
        self.extra.push(issue);
        let excess = self.extra.len().saturating_sub(MAX_EXTRA_ISSUES);
        self.extra.drain(..excess);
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

    /// An issue read, by id or identifier (« ELO-142 », case ignored); in the Linear workspace
    /// of `url_key` when it is given.
    fn issue(&self, id: &str, url_key: Option<&str>) -> Option<&Issue> {
        self.connections()
            .iter()
            .flat_map(Connection::issues)
            .chain(self.extra.iter().rev())
            .find(|i| {
                (i.id == id || i.identifier.eq_ignore_ascii_case(id))
                    && url_key.is_none_or(|key| opens(i.organization.as_ref(), key))
            })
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

    /// Starts reading Linear in the background (once): right away, then at the interval, and
    /// a page as soon as one is wanted.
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
            let full = {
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
                        state.pages_pending = false;
                        break true;
                    }
                    if state.pages_pending {
                        state.pages_pending = false;
                        break false;
                    }
                    let wait = Duration::from_millis((due - now) as u64);
                    state = self
                        .wake
                        .wait_timeout(state, wait)
                        .map(|(guard, _)| guard)
                        .unwrap_or_else(|poisoned| poisoned.into_inner().0);
                }
            };
            let _ = self.read_linear(now_ms(), full);
        }
    }

    /// The main window opened or closed: reading every 60 s, or every 5 min.
    pub fn set_window_open(&self, open: bool) {
        self.lock().window_open = open;
        self.wake.notify_all();
    }

    /// « Actualiser »: the polling thread reads Linear again now, every column from its start
    /// (as far as it was read), the teams and their workflows too.
    pub fn request_refresh(&self) {
        {
            let mut state = self.lock();
            state.refresh_requested = true;
            state.generation += 1;
            for connection in state.connections_mut() {
                connection.catalog_at = None;
            }
        }
        self.wake.notify_all();
    }

    /// Other filters, another order: the pages are read again for them, at once. What they
    /// showed goes: those were other issues. Another search: what is already read and matches
    /// stays until Linear answers. Other columns: only those not read yet are.
    fn show(&self, shown: &Shown) {
        {
            let mut state = self.lock();
            if state.shown == *shown {
                return;
            }
            let before = std::mem::replace(&mut state.shown, shown.clone());
            let search = Search::parse(&shown.search);
            if before.filter != shown.filter || before.sort != shown.sort {
                state.generation += 1;
                for connection in state.connections_mut() {
                    connection.pages.clear();
                }
            } else if Search::parse(&before.search) != search {
                state.generation += 1;
                for connection in state.connections_mut() {
                    for page in connection.pages.values_mut() {
                        if let Some(search) = &search {
                            page.issues.retain(|issue| search.matches(issue));
                        }
                        page.cursor = None;
                        page.wanted = false;
                    }
                }
            } else {
                let generation = state.generation;
                let unread = columns::columns(&state.sources(), |_, _| true)
                    .iter()
                    .filter(|c| before.hides(&c.key) && !shown.hides(&c.key))
                    .any(|c| {
                        state.connections().iter().any(|connection| {
                            let page = connection.pages.get(&c.key);
                            !c.state_ids(connection.id()).is_empty()
                                && page.is_none_or(|p| p.read_in != Some(generation))
                        })
                    });
                if !unread {
                    return;
                }
            }
            state.pages_pending = true;
        }
        self.wake.notify_all();
    }

    /// « Voir plus » at the end of a column ([`columns::key`]): its next page, in every Linear
    /// workspace that has more.
    pub fn load_more(&self, column: &str) {
        {
            let mut state = self.lock();
            let mut wanted = false;
            for connection in state.connections_mut() {
                if let Some(page) = connection.pages.get_mut(column)
                    && page.cursor.is_some()
                {
                    page.wanted = true;
                    wanted = true;
                }
            }
            if !wanted {
                return;
            }
            state.pages_pending = true;
        }
        self.wake.notify_all();
        self.store.notify();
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

    /// A full reading of every Linear workspace: the pages wanted, the changes since the last
    /// reading, the issues to do. Blocks on the network: never on the interface's thread. One
    /// that fails keeps what it read and does not stop the others.
    pub fn sync(&self, now: i64) -> Result<(), String> {
        self.read_linear(now, true)
    }

    /// Only the pages wanted (new filters, a column shown again, « Voir plus »).
    pub fn read_pages(&self, now: i64) -> Result<(), String> {
        self.read_linear(now, false)
    }

    fn read_linear(&self, now: i64, full: bool) -> Result<(), String> {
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
        {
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
        }
        self.store.notify();

        let mut learned = false;
        for saved in &keys {
            learned |= self.read_workspace(&saved.key, now, full);
            self.store.notify();
        }

        {
            let mut state = self.lock();
            state.syncing = false;
            if full {
                state.attempted_at = Some(now);
            }
        }
        if learned {
            self.save_learned_names();
        }
        self.store.notify();
        match self.lock().error() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    /// Reads one Linear workspace: whose key it is (once), its teams (once an hour), the pages
    /// wanted, then on a full reading the changes and the issues to do. True when Linear told
    /// something to keep with the key.
    fn read_workspace(&self, key: &str, now: i64, full: bool) -> bool {
        let (check, catalog_due) = {
            let mut state = self.lock();
            let Some(connection) = state.connection_mut(key) else {
                return false;
            };
            let stale = connection
                .catalog_at
                .is_none_or(|at| now - at >= CATALOG_INTERVAL_MS);
            (
                !connection.checked,
                connection.catalog_at.is_none() || (full && stale),
            )
        };
        let client = self.client(key);
        let viewer = check.then(|| client.viewer().ok()).flatten();
        // The teams before the pages: the columns are their states.
        let catalog = if catalog_due {
            match client.catalog() {
                Ok(catalog) => Some(catalog),
                Err(error) => {
                    eprintln!("mirador: linear: catalog: {error:?}");
                    if let Some(connection) = self.lock().connection_mut(key) {
                        connection.error = Some(error);
                    }
                    return false;
                }
            }
        } else {
            None
        };

        let catalog_read = catalog.is_some();
        let (learned, jobs, generation, sort, since) = {
            let mut guard = self.lock();
            let state = &mut *guard;
            let sources_before = state.sources();
            let Some(connection) = state.connection_mut(key) else {
                return false;
            };
            let mut learned = false;
            if let Some(viewer) = viewer {
                connection.checked = true;
                connection.viewer_id = Some(viewer.id);
                let (organization, name) = (Some(viewer.organization), Some(viewer.name));
                learned = connection.saved.organization != organization
                    || connection.saved.viewer != name;
                connection.saved.organization = organization;
                connection.saved.viewer = name;
            }
            if let Some(catalog) = catalog {
                connection.catalog = catalog;
                connection.catalog_at = Some(now);
            }
            let since = connection.since;
            let mut sources = sources_before;
            if let Some(source) = connection.source() {
                sources.retain(|s| s.organization.id != source.organization.id);
                sources.push(source);
            }
            let filter = filter::effective(&state.shown.filter, &sources);
            let generation = state.generation;
            let sort = state.shown.sort.input();
            let shown = state.shown.clone();
            let connection = state
                .connections_mut()
                .find(|c| c.saved.key == key)
                .expect("found above");
            let jobs = plan(connection, &filter, &shown, generation);
            (learned, jobs, generation, sort, since)
        };

        let mut reading = Reading::default();
        for job in jobs {
            // Typing in the search: no need to finish reading for the previous letters.
            if self.lock().generation != generation {
                break;
            }
            match client.issues(&job.filter, &sort, job.first, job.after.as_deref()) {
                Ok((issues, next)) => reading.pages.push((job, issues, next)),
                Err(error) => {
                    reading.error = Some(error);
                    break;
                }
            }
        }
        if full && reading.error.is_none() {
            if let Some(since) = since {
                match client.changes(&iso(since - CHANGES_MARGIN_MS)) {
                    Ok(changes) => reading.changes = Some(changes),
                    Err(error) => reading.error = Some(error),
                }
            }
            if reading.error.is_none() {
                match client.mine() {
                    Ok(mine) => reading.mine = Some(mine),
                    Err(error) => reading.error = Some(error),
                }
            }
        }

        let mut guard = self.lock();
        let state = &mut *guard;
        let current = state.generation == generation;
        let filter = filter::effective(&state.shown.filter, &state.sources());
        let search = Search::parse(&state.shown.search);
        let extra = &mut state.extra;
        let Some(connection) = state
            .connections
            .iter_mut()
            .flatten()
            .find(|c| c.saved.key == key)
        else {
            return learned;
        };
        // The next changes are asked from the oldest page read that they did not cover yet.
        if reading.changes.is_some() {
            connection.since = Some(now);
        } else if !reading.pages.is_empty() {
            connection.since.get_or_insert(now);
        }
        let read_something = full || catalog_read || !reading.pages.is_empty();
        // Pages read for other filters are dropped: the new ones are on their way.
        if current {
            for (job, issues, next) in reading.pages {
                let page = connection.pages.entry(job.column).or_default();
                if job.after.is_none() {
                    page.issues.clear();
                }
                page.cursor = next;
                page.read_in = Some(generation);
                page.wanted = false;
                for issue in issues {
                    connection.place(issue, true);
                }
            }
        }
        if let Some((changes, complete)) = reading.changes {
            for issue in changes {
                let kept = connection.keeps(&issue, &filter, search.as_ref());
                if let Some(known) = extra.iter_mut().find(|i| i.id == issue.id) {
                    *known = Issue {
                        organization: known.organization.clone(),
                        ..issue.clone()
                    };
                }
                connection.place(issue, kept);
            }
            if !complete {
                // Too much changed: every column from its start.
                for page in connection.pages.values_mut() {
                    page.read_in = None;
                }
                state.pages_pending = true;
            }
        }
        let connection = state
            .connections_mut()
            .find(|c| c.saved.key == key)
            .expect("found above");
        if let Some(mine) = reading.mine {
            connection.mine = mine;
        }
        match reading.error {
            Some(error) => {
                eprintln!("mirador: linear: {error:?}");
                connection.error = Some(error);
            }
            None if read_something => {
                connection.error = None;
                connection.fetched_at = Some(now);
            }
            // None of its columns was wanted.
            None => {}
        }
        learned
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
        self.lock().sources()
    }

    /// The board, from the pages read and the registry. No network: `shown` other than last
    /// time has its pages read in the background, and the board says so.
    pub fn board(&self, shown: &Shown, now: i64) -> Result<Board, String> {
        self.show(shown);
        let sync = self.sync_info();
        let inputs = self.board_inputs()?;
        let targets = routing::targets(&inputs.workspaces, &inputs.routes);
        let (sources, loaded, mine) = {
            let state = self.lock();
            let sources = state.sources();
            let filter = filter::effective(&state.shown.filter, &sources);
            let loaded: Vec<Loaded> =
                columns::columns(&sources, |o, t| filter::keeps_team(&filter, o, t))
                    .into_iter()
                    .map(|column| {
                        let mut issues = Vec::new();
                        let (mut more, mut loading) = (false, false);
                        let hidden = state.shown.hides(&column.key);
                        for connection in state.connections() {
                            if hidden || column.state_ids(connection.id()).is_empty() {
                                continue;
                            }
                            let page = connection.pages.get(&column.key);
                            if let Some(page) = page {
                                issues.extend(page.issues.iter().cloned());
                                more |= page.cursor.is_some();
                            }
                            let unread = page
                                .is_none_or(|p| p.read_in != Some(state.generation) || p.wanted);
                            loading |= unread && connection.error.is_none();
                        }
                        Loaded {
                            column,
                            issues,
                            more,
                            loading,
                        }
                    })
                    .collect();
            let mine: Vec<String> = state
                .connections()
                .iter()
                .flat_map(|c| c.mine.iter().cloned())
                .collect();
            (sources, loaded, mine)
        };
        Ok(board::build(
            &board::Input {
                columns: &loaded,
                sources: &sources,
                targets: &targets,
                links: &inputs.links,
                sessions: &inputs.sessions,
                sync: &sync,
                mine: &mine,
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
        self.lock().issue(id, url_key).cloned()
    }

    /// The states of an issue's Linear workspace, as read with its teams.
    fn states_of(&self, issue: &Issue) -> Vec<WorkflowState> {
        self.lock()
            .connections()
            .iter()
            .find(|c| {
                c.saved.organization.is_some()
                    && id_of(&c.saved.organization) == id_of(&issue.organization)
            })
            .map(|c| c.catalog.states.clone())
            .unwrap_or_default()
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
        self.card_of(&issue, now).map(Some)
    }

    fn card_of(&self, issue: &Issue, now: i64) -> Result<Card, String> {
        let inputs = self.board_inputs()?;
        let targets: Vec<Target> = routing::targets(&inputs.workspaces, &inputs.routes);
        let link = inputs.links.iter().find(|l| l.issue_id == issue.id);
        Ok(board::card(
            issue,
            &targets,
            link,
            &inputs.sessions,
            &self.states_of(issue),
            now,
        ))
    }

    /// An issue in full, by id (or identifier), read from Linear: its panel. What the board
    /// shows of it follows, and the issue stays known (launching, moving it) when it is not on
    /// the board. Blocks on the network: never on the interface's thread.
    pub fn issue_detail(&self, issue_id: &str, now: i64) -> Result<Detail, String> {
        let keys = self.keys()?;
        if keys.is_empty() {
            return Err(crate::i18n::translate(board::NO_KEY));
        }
        let organization = self
            .known_issue(issue_id, None)
            .and_then(|issue| issue.organization);
        let fits = |saved: &&SavedKey| {
            organization.is_none() || id_of(&saved.organization) == id_of(&organization)
        };
        for saved in keys.iter().filter(fits) {
            match self.client(&saved.key).issue_detail(issue_id) {
                Ok(mut raw) => {
                    let several = {
                        let mut state = self.lock();
                        let connection = state.connection_mut(&saved.key);
                        // Its name may have been learned since.
                        raw.issue.organization = connection
                            .map_or(saved.organization.clone(), |c| c.saved.organization.clone());
                        state.connections().len() > 1
                    };
                    if self.refresh_issue(&saved.key, &raw.issue) {
                        self.store.notify();
                    }
                    let mut card = self.card_of(&raw.issue, now)?;
                    card.organization_name = raw
                        .issue
                        .organization
                        .as_ref()
                        .filter(|_| several)
                        .map(|o| o.name.clone());
                    return Ok(detail::detail(raw, card, now));
                }
                // Another Linear workspace's, or gone.
                Err(error @ (ApiError::Graphql(_) | ApiError::Invalid(_))) => {
                    eprintln!("mirador: linear: issue: {error:?}");
                }
                Err(error) => return Err(error.to_string()),
            }
        }
        Err(tr!("Issue introuvable : une nouvelle lecture de Linear peut la ramener.").to_string())
    }

    /// An issue just read alone: kept, and the board's copy with it. True when the board shows
    /// something else of it.
    fn refresh_issue(&self, key: &str, issue: &Issue) -> bool {
        let mut guard = self.lock();
        let state = &mut *guard;
        state.keep_extra(issue.clone());
        let filter = filter::effective(&state.shown.filter, &state.sources());
        let search = Search::parse(&state.shown.search);
        let Some(connection) = state.connection_mut(key) else {
            return false;
        };
        let Some(known) = connection.issues().find(|i| i.id == issue.id) else {
            return false;
        };
        if known == issue || known.updated_at > issue.updated_at {
            return false;
        }
        let kept = connection.keeps(issue, &filter, search.as_ref());
        connection.place(issue.clone(), kept);
        true
    }

    fn read_issue(&self, identifier: &str, url_key: Option<&str>) -> Result<Option<Issue>, String> {
        let keys = self.keys()?;
        let fits =
            |saved: &&SavedKey| url_key.is_none_or(|key| opens(saved.organization.as_ref(), key));
        for saved in keys.iter().filter(fits) {
            match self.client(&saved.key).issue(identifier) {
                Ok(mut issue) => {
                    issue.organization = saved.organization.clone();
                    self.lock().keep_extra(issue.clone());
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
                    connection.viewer_id = Some(viewer.id);
                    connection.catalog_at = None;
                    connection.error = None;
                    for page in connection.pages.values_mut() {
                        page.read_in = None;
                    }
                }
                None => connections.push(Connection {
                    checked: true,
                    viewer_id: Some(viewer.id),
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

    /// Gives an issue another state where it was read: it changes column at once.
    fn set_state(&self, issue_id: &str, state: &IssueState) {
        let mut guard = self.lock();
        let all = &mut *guard;
        for connection in all.connections.iter_mut().flatten() {
            let found = connection.issues().find(|i| i.id == issue_id).cloned();
            if let Some(mut issue) = found {
                issue.state = state.clone();
                connection.place(issue, true);
            }
        }
        for issue in all.extra.iter_mut().filter(|i| i.id == issue_id) {
            issue.state = state.clone();
        }
    }

    /// An issue dropped in another column ([`columns::key`]): it moves there at once, then
    /// Linear is told (its team's state of that name); back where it was if Linear refuses.
    /// Blocks on the network: never on the interface's thread. The error is the sentence to
    /// show.
    pub fn move_issue(&self, issue_id: &str, column: &str) -> Result<(), String> {
        let (issue, key, target) = {
            let state = self.lock();
            let issue = state.issue(issue_id, None).cloned().ok_or_else(|| {
                tr!("Issue introuvable : une nouvelle lecture de Linear peut la ramener.")
                    .to_string()
            })?;
            let connection = state
                .connections()
                .iter()
                .find(|c| id_of(&c.saved.organization) == id_of(&issue.organization))
                .ok_or_else(|| {
                    tr!("Aucune clé pour le workspace Linear de cette issue.").to_string()
                })?;
            let states = connection.team_states(&issue.team.id);
            let target = columns::state_for(&states, &issue.team.id, column)
                .cloned()
                .ok_or_else(|| {
                    tr!(
                        "L'équipe {0} n'a pas cet état : {1} reste en {2}.",
                        issue.team.name,
                        issue.identifier,
                        issue.state.name
                    )
                })?;
            (issue, connection.saved.key.clone(), target)
        };
        if target.id == issue.state.id || columns::key_of(&issue.state) == column {
            return Ok(());
        }
        self.set_state(&issue.id, &target.issue_state());
        self.store.notify();
        let moved = self.client(&key).move_to(&issue.id, &target);
        let result = match moved {
            Ok(state) => {
                self.set_state(&issue.id, &state);
                Ok(())
            }
            Err(error) => {
                self.set_state(&issue.id, &issue.state);
                Err(tr!(
                    "{0} reste en {1} : {2}",
                    issue.identifier,
                    issue.state.name,
                    error
                ))
            }
        };
        self.store.notify();
        result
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

        // With the key of the issue's own Linear workspace, and its team's states if read.
        let found = {
            let state = self.lock();
            state
                .connections()
                .iter()
                .find(|c| id_of(&c.saved.organization) == id_of(&issue.organization))
                .map(|c| (c.saved.key.clone(), c.team_states(&issue.team.id)))
        };
        let moved = match &found {
            Some((key, states)) => self
                .client(key)
                .start(&issue, states)
                .map_err(|e| e.to_string()),
            None => self.keys().map(|_| None),
        };
        let message = match moved {
            Ok(Some(state)) => {
                self.set_state(&issue.id, &state);
                tr!(
                    "{0} s'ouvre avec la demande pré-remplie. {1} passe en {2}.",
                    editor_label,
                    issue.identifier,
                    state.name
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

/// The pages a Linear workspace has to read for the board: each column's first page when it was
/// not read for these filters, the next one when « Voir plus » asked. A column the filters keep
/// nothing of is empty without asking. A hidden one waits, with what was read of it. Columns gone
/// (a team filtered out, a state removed) go.
fn plan(
    connection: &mut Connection,
    filter: &filter::Filter,
    shown: &Shown,
    generation: u64,
) -> Vec<Job> {
    let Some(source) = connection.source() else {
        return Vec::new();
    };
    let search = Search::parse(&shown.search);
    let conditions = filter::query(filter, search.as_ref(), &source);
    let columns = columns::columns(std::slice::from_ref(&source), |o, t| {
        filter::keeps_team(filter, o, t)
    });
    connection
        .pages
        .retain(|key, _| columns.iter().any(|c| &c.key == key));
    let mut jobs = Vec::new();
    for column in columns.into_iter().filter(|c| !shown.hides(&c.key)) {
        let page = connection.pages.entry(column.key.clone()).or_default();
        let Some(conditions) = &conditions else {
            *page = Page {
                read_in: Some(generation),
                ..Page::default()
            };
            continue;
        };
        let filter = filter::with_states(conditions, &column.state_ids(&source.organization.id));
        if page.read_in != Some(generation) {
            // As far as it was read: « Actualiser » keeps the column as long.
            let read = u32::try_from(page.issues.len()).unwrap_or(u32::MAX);
            jobs.push(Job {
                column: column.key,
                filter,
                first: read.clamp(api::PAGE_SIZE, api::MAX_PAGE_SIZE),
                after: None,
            });
        } else if page.wanted
            && let Some(cursor) = &page.cursor
        {
            jobs.push(Job {
                column: column.key,
                filter,
                first: api::PAGE_SIZE,
                after: Some(cursor.clone()),
            });
        }
    }
    jobs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Candidate;
    use crate::linear::api::tests::{
        AUTH_ERROR, CATALOG, FakeTransport, ISSUE_MOVED, ISSUES_LAST_PAGE, ISSUES_PAGE, ONE_ISSUE,
        VIEWER,
    };
    use crate::linear::detail::tests::ISSUE_DETAIL;
    use crate::linear::filter::{Filter, ME};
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
    const CATALOG_OTHER: &str = include_str!("fixtures/catalog_other.json");
    const NO_ISSUES: &str = r#"{"data": {"issues": {"nodes": [], "pageInfo": {"hasNextPage": false, "endCursor": null}}}}"#;

    fn saved_keys(service: &LinearService) -> Vec<String> {
        let item = service.secrets.read().unwrap().unwrap_or_default();
        keys::decode(&item)
            .unwrap()
            .into_iter()
            .map(|k| k.key)
            .collect()
    }

    /// The answers of « Atelier Nord » for any key: its teams, `issues` for every column (each
    /// issue goes to its own), nothing changed, STU-3 to do.
    fn atelier(transport: &FakeTransport, issues: &str) {
        transport.reply("MiradorViewer", 200, VIEWER);
        transport.reply("MiradorCatalog", 200, CATALOG);
        transport.reply("MiradorIssues", 200, issues);
        transport.reply("MiradorChanges", 200, NO_ISSUES);
        transport.reply("MiradorMine", 200, ISSUES_LAST_PAGE);
    }

    /// From now on, `operation` answers this.
    fn only(transport: &FakeTransport, operation: &str, status: u16, body: &str) {
        transport
            .replies
            .lock()
            .unwrap()
            .retain(|r| r.0 != operation);
        transport.reply(operation, status, body);
    }

    fn column<'a>(board: &'a Board, title: &str) -> &'a board::ColumnView {
        board.columns.iter().find(|c| c.title == title).unwrap()
    }

    fn identifiers(board: &Board, title: &str) -> Vec<String> {
        column(board, title)
            .cards
            .iter()
            .map(|c| c.identifier.clone())
            .collect()
    }

    fn asked(transport: &FakeTransport, name: &str) -> usize {
        transport
            .operations()
            .iter()
            .filter(|op| *op == name)
            .count()
    }

    /// « Atelier Nord » (STU-3, project Portail client) and « Studio Bleu » (STU-3 too, no
    /// project), both read once.
    fn two_workspaces() -> (Arc<LinearService>, Arc<FakeTransport>, Arc<TestStore>, i64) {
        let (service, transport, access, workspace) = setup(None);
        transport.reply_to("lin_api_a", "MiradorViewer", 200, VIEWER);
        transport.reply_to("lin_api_a", "MiradorCatalog", 200, CATALOG);
        transport.reply_to("lin_api_a", "MiradorIssues", 200, ISSUES_LAST_PAGE);
        transport.reply_to("lin_api_a", "MiradorMine", 200, NO_ISSUES);
        transport.reply_to("lin_api_b", "MiradorViewer", 200, VIEWER_OTHER);
        transport.reply_to("lin_api_b", "MiradorCatalog", 200, CATALOG_OTHER);
        transport.reply_to("lin_api_b", "MiradorIssues", 200, ISSUES_OTHER);
        transport.reply_to("lin_api_b", "MiradorMine", 200, ISSUES_OTHER);
        service.save_key("lin_api_a").unwrap();
        assert_eq!(
            service.save_key("lin_api_b").unwrap(),
            "Connecté à Atelier Nord et Studio Bleu."
        );
        service.board(&Shown::default(), NOW).unwrap();
        service.sync(NOW).unwrap();
        (service, transport, access, workspace)
    }

    #[test]
    fn reads_each_column_then_only_the_changes() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        // The teams first, then a page per column, then the issues to do.
        let operations = transport.operations();
        assert_eq!(operations[..2], ["MiradorViewer", "MiradorCatalog"]);
        assert_eq!(asked(&transport, "MiradorIssues"), 7, "seven columns");
        assert_eq!(
            asked(&transport, "MiradorChanges"),
            0,
            "nothing read before"
        );
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(board.columns.len(), 7);
        assert_eq!(identifiers(&board, "Todo"), ["STU-3"]);
        assert_eq!(identifiers(&board, "Done"), Vec::<String>::new());
        assert!(board.columns.iter().all(|c| !c.loading && !c.more));
        assert_eq!(board.to_launch, 1);
        let todo = &column(&board, "Todo").cards[0];
        assert_eq!(todo.workspace_name.as_deref(), Some("portail"));
        // Each column asks for its own states, in Linear's order.
        let calls = transport.calls.lock().unwrap().clone();
        let todo_call = calls
            .iter()
            .find(|(op, c)| {
                op == "MiradorIssues"
                    && c["body"]["variables"]["filter"]
                        .to_string()
                        .contains("state-stu-todo")
            })
            .unwrap();
        let variables = &todo_call.1["body"]["variables"];
        assert_eq!(variables["first"], 50);
        assert_eq!(variables["sort"], filter::Sort::Updated.input());

        // A minute later: the changes since, not the pages.
        service.sync(NOW + 60_000).unwrap();
        assert_eq!(asked(&transport, "MiradorIssues"), 7);
        assert_eq!(asked(&transport, "MiradorChanges"), 1);
        let calls = transport.calls.lock().unwrap().clone();
        let changes = calls.iter().find(|(op, _)| op == "MiradorChanges").unwrap();
        assert_eq!(
            changes.1["body"]["variables"]["filter"]["updatedAt"]["gt"],
            iso(NOW - CHANGES_MARGIN_MS)
        );
        // Asked once per launch; the teams, once an hour.
        assert_eq!(asked(&transport, "MiradorViewer"), 1);
        assert_eq!(asked(&transport, "MiradorCatalog"), 1);
    }

    #[test]
    fn changes_move_issues_and_archived_ones_leave() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_PAGE);
        service.sync(NOW).unwrap();
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["ELO-142"]);
        assert_eq!(identifiers(&board, "In Review"), ["JAL-12"]);

        // ELO-142 went to In Progress; JAL-12 was archived.
        let changed = ISSUES_PAGE
            .replace(
                r##""updatedAt": "2026-12-10T09:00:00.000Z",
          "state": {"id": "state-todo", "name": "Todo", "type": "unstarted", "color": "#E2E2E2"}"##,
                r#""updatedAt": "2026-12-11T09:00:00.000Z",
          "state": {"id": "state-progress", "name": "In Progress", "type": "started"}"#,
            )
            .replace(
                r#""updatedAt": "2026-12-09T18:00:00.000Z","#,
                r#""updatedAt": "2026-12-11T18:00:00.000Z", "archivedAt": "2026-12-11T18:00:00.000Z","#,
            );
        assert_ne!(changed, ISSUES_PAGE);
        only(&transport, "MiradorChanges", 200, &changed);
        service.sync(NOW + 60_000).unwrap();
        let board = service.board(&Shown::default(), NOW + 60_000).unwrap();
        assert!(identifiers(&board, "Todo").is_empty());
        assert_eq!(identifiers(&board, "In Progress"), ["ELO-142", "MIR-7"]);
        assert!(identifiers(&board, "In Review").is_empty());
    }

    #[test]
    fn other_filters_read_the_pages_again_for_them() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let mine = Shown {
            filter: Filter {
                assignees: vec![ME.into()],
                teams: vec!["team-jal".into()],
                ..Filter::default()
            },
            ..Shown::default()
        };
        let board = service.board(&mine, NOW).unwrap();
        // JAL's five columns, read again: nothing shows meanwhile.
        assert_eq!(board.columns.len(), 5);
        assert!(
            board
                .columns
                .iter()
                .all(|c| c.loading && c.cards.is_empty())
        );
        assert_eq!(board.columns[0].empty_label, "Lecture…");
        only(&transport, "MiradorIssues", 200, NO_ISSUES);
        service.read_pages(NOW).unwrap();
        assert_eq!(asked(&transport, "MiradorIssues"), 7 + 5);
        let calls = transport.calls.lock().unwrap().clone();
        let last = &calls.last().unwrap().1["body"]["variables"]["filter"];
        assert_eq!(
            last["and"][0],
            serde_json::json!({ "assignee": { "isMe": { "eq": true } } })
        );
        let board = service.board(&mine, NOW).unwrap();
        assert!(
            board
                .columns
                .iter()
                .all(|c| !c.loading && c.cards.is_empty())
        );
        assert_eq!(
            board.columns[0].empty_label,
            "Aucune issue avec ces filtres."
        );
    }

    fn searching(text: &str) -> Shown {
        Shown {
            search: text.into(),
            ..Shown::default()
        }
    }

    fn hiding(columns: &[&str]) -> Shown {
        Shown {
            hidden_columns: columns.iter().map(ToString::to_string).collect(),
            ..Shown::default()
        }
    }

    /// The conditions of the last page asked, its states aside.
    fn last_conditions(transport: &FakeTransport) -> Vec<Value> {
        let calls = transport.calls.lock().unwrap();
        let (_, call) = calls.iter().rfind(|(op, _)| op == "MiradorIssues").unwrap();
        let mut all = call["body"]["variables"]["filter"]["and"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        all.retain(|c| !c.to_string().contains("\"state\""));
        all
    }

    #[test]
    fn a_search_narrows_at_once_then_asks_linear() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_PAGE);
        service.sync(NOW).unwrap();
        let read = asked(&transport, "MiradorIssues");

        // What is read and matches stays while Linear searches; the facets do not move.
        let before = service.board(&Shown::default(), NOW).unwrap();
        let search = searching("portail studio");
        let board = service.board(&search, NOW).unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["ELO-142"]);
        assert!(identifiers(&board, "In Review").is_empty());
        assert!(board.columns.iter().all(|c| c.loading && !c.more));
        assert_eq!(column(&board, "Done").empty_label, "Lecture…");
        assert_eq!(board.facets, before.facets);
        assert_eq!(board.to_launch, before.to_launch);

        // Linear finds JAL-12 too, by its description.
        service.read_pages(NOW).unwrap();
        assert_eq!(asked(&transport, "MiradorIssues"), 2 * read);
        assert_eq!(
            last_conditions(&transport),
            Search::parse("portail studio").unwrap().conditions()
        );
        let board = service.board(&search, NOW).unwrap();
        assert_eq!(identifiers(&board, "In Review"), ["JAL-12"]);
        assert!(board.columns.iter().all(|c| !c.loading));
        assert_eq!(
            column(&board, "Done").empty_label,
            "Aucune issue pour « portail studio »."
        );

        // A space more: the same search.
        service.board(&searching("portail studio "), NOW).unwrap();
        service.read_pages(NOW).unwrap();
        assert_eq!(asked(&transport, "MiradorIssues"), 2 * read);

        // Erased: what is there stays, the rest comes back.
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["ELO-142"]);
        assert!(column(&board, "Todo").loading);
        service.read_pages(NOW).unwrap();
        assert!(last_conditions(&transport).is_empty());
    }

    #[test]
    fn changes_keep_what_linear_found_in_a_description() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        let search = searching("oauth");
        service.board(&search, NOW).unwrap();
        service.sync(NOW).unwrap();
        assert_eq!(
            identifiers(&service.board(&search, NOW).unwrap(), "Todo"),
            ["STU-3"]
        );
        // STU-3 changed, as did issues that the search does not find.
        let changed = ISSUES_PAGE.replace("2026-12-10", "2026-12-11");
        only(&transport, "MiradorChanges", 200, &changed);
        service.sync(NOW + 60_000).unwrap();
        let moved = ISSUES_LAST_PAGE
            .replace("state-stu-todo", "state-stu-progress")
            .replace(r#""name": "Todo""#, r#""name": "In Progress""#)
            .replace("unstarted", "started")
            .replace("2026-12-07", "2026-12-11");
        only(&transport, "MiradorChanges", 200, &moved);
        service.sync(NOW + 120_000).unwrap();
        let board = service.board(&search, NOW + 120_000).unwrap();
        assert_eq!(identifiers(&board, "In Progress"), ["STU-3"]);
        let cards: usize = board.columns.iter().map(|c| c.cards.len()).sum();
        assert_eq!(cards, 1);
    }

    #[test]
    fn hidden_columns_are_read_when_shown_again() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_PAGE);
        let hidden = hiding(&["completed:done", "canceled:canceled", "started:gone"]);
        service.board(&hidden, NOW).unwrap();
        service.sync(NOW).unwrap();
        assert_eq!(asked(&transport, "MiradorIssues"), 5, "two less");
        let board = service.board(&hidden, NOW).unwrap();
        assert_eq!((board.columns.len(), board.column_options.len()), (5, 7));
        assert!(board.columns.iter().all(|c| !c.loading));

        // One more hidden: nothing to read, the others stay.
        let more = hiding(&["completed:done", "canceled:canceled", "unstarted:todo"]);
        let board = service.board(&more, NOW).unwrap();
        assert_eq!(identifiers(&board, "In Review"), ["JAL-12"]);
        assert!(!service.lock().pages_pending);

        // Shown again: the one already read is there at once, the other is read.
        let board = service
            .board(&hiding(&["completed:done", "canceled:canceled"]), NOW)
            .unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["ELO-142"]);
        assert!(!service.lock().pages_pending);
        let shown = hiding(&["canceled:canceled"]);
        let board = service.board(&shown, NOW).unwrap();
        assert!(column(&board, "Done").loading && !column(&board, "Todo").loading);
        assert!(service.lock().pages_pending);
        service.read_pages(NOW).unwrap();
        assert_eq!(asked(&transport, "MiradorIssues"), 6);
        assert!(!column(&service.board(&shown, NOW).unwrap(), "Done").loading);

        // Read again while hidden (« Actualiser »): it is when shown.
        service.board(&more, NOW).unwrap();
        service.request_refresh();
        service.sync(NOW + 1_000).unwrap();
        let board = service.board(&Shown::default(), NOW + 1_000).unwrap();
        assert!(column(&board, "Todo").loading);
        assert!(!column(&board, "In Review").loading);
    }

    #[test]
    fn an_issue_moved_to_a_hidden_column_is_not_lost() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        let hidden = hiding(&["completed:done"]);
        service.board(&hidden, NOW).unwrap();
        service.sync(NOW).unwrap();
        // Linear refuses: back from a column that was never read.
        transport.reply("MiradorMoveIssue", 401, AUTH_ERROR);
        service
            .move_issue("issue-stu-3", "completed:done")
            .unwrap_err();
        let board = service.board(&hidden, NOW).unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["STU-3"]);
        // Linear accepts: it waits there.
        only(
            &transport,
            "MiradorMoveIssue",
            200,
            r#"{"data":{"issueUpdate":{"success":true,"issue":{"state":{"id":"state-stu-done","name":"Done","type":"completed"}}}}}"#,
        );
        service.move_issue("issue-stu-3", "completed:done").unwrap();
        assert!(identifiers(&service.board(&hidden, NOW).unwrap(), "Todo").is_empty());
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(identifiers(&board, "Done"), ["STU-3"]);
        assert!(column(&board, "Done").loading, "still to read");
    }

    #[test]
    fn an_issue_in_full_refreshes_the_board() {
        let (service, transport, access, _) = setup(Some("k"));
        atelier(&transport, ISSUES_PAGE);
        service.sync(NOW).unwrap();
        transport.reply("MiradorIssueDetail", 200, ISSUE_DETAIL);
        let notices = access.notices.load(Ordering::SeqCst);
        let detail = service.issue_detail("issue-142", NOW).unwrap();
        assert_eq!(detail.card.identifier, "ELO-142");
        assert_eq!(detail.card.workspace_name.as_deref(), Some("portail"));
        assert!(!detail.card.columns.is_empty(), "where it can go");
        assert_eq!(detail.card.organization_name, None);
        assert_eq!(detail.comments.len(), 3);
        // Its title changed in Linear: the board follows, and says so once.
        let title = "Ajouter le scope studio au portail client";
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(column(&board, "Todo").cards[0].title, title);
        assert_eq!(access.notices.load(Ordering::SeqCst), notices + 1);
        service.issue_detail("issue-142", NOW).unwrap();
        assert_eq!(access.notices.load(Ordering::SeqCst), notices + 1);
    }

    #[test]
    fn an_issue_known_by_a_link_can_be_moved_and_launched() {
        let (service, transport, access, workspace) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        assert!(service.move_issue("issue-142", "completed:done").is_err());
        transport.reply("MiradorIssueDetail", 200, ISSUE_DETAIL);
        let notices = access.notices.load(Ordering::SeqCst);
        service.issue_detail("issue-142", NOW).unwrap();
        assert_eq!(access.notices.load(Ordering::SeqCst), notices);
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["STU-3"], "not on the board");

        transport.reply("MiradorMoveIssue", 200, ISSUE_MOVED);
        service
            .move_issue("issue-142", "started:in progress")
            .unwrap();
        assert_eq!(
            service.known_issue("issue-142", None).unwrap().state.name,
            "In Progress"
        );
        let said = service
            .launch("issue-142", workspace, "Cursor", NOW, |_, prompt| {
                assert!(prompt.contains("ELO-142"), "{prompt}");
                Ok(())
            })
            .unwrap();
        assert!(said.contains("ELO-142"), "{said}");
    }

    #[test]
    fn an_issue_in_full_comes_from_its_own_linear_workspace() {
        let (service, transport, _, _) = two_workspaces();
        let gone = r#"{"errors": [{"message": "Entity not found: Issue"}]}"#;
        transport.reply_to("lin_api_a", "MiradorIssueDetail", 200, ISSUE_DETAIL);
        transport.reply_to("lin_api_b", "MiradorIssueDetail", 200, gone);
        let detail = service.issue_detail("issue-142", NOW).unwrap();
        assert_eq!(
            detail.card.organization_name.as_deref(),
            Some("Atelier Nord")
        );
        let before = asked(&transport, "MiradorIssueDetail");
        // Known: only its own workspace is asked.
        transport.replace("lin_api_a", "MiradorIssueDetail", 200, gone);
        let error = service.issue_detail("issue-142", NOW).unwrap_err();
        assert!(error.starts_with("Issue introuvable"), "{error}");
        assert_eq!(asked(&transport, "MiradorIssueDetail"), before + 1);
        transport.replace("lin_api_a", "MiradorIssueDetail", 401, AUTH_ERROR);
        let error = service.issue_detail("issue-142", NOW).unwrap_err();
        assert!(error.starts_with("Clé Linear refusée"), "{error}");
        // No key: nothing is asked.
        service.remove_keys().unwrap();
        assert_eq!(
            service.issue_detail("issue-142", NOW).unwrap_err(),
            board::NO_KEY
        );
    }

    #[test]
    fn see_more_reads_the_next_page_of_a_column() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_PAGE);
        service.sync(NOW).unwrap();
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert!(column(&board, "Todo").more);
        let before = asked(&transport, "MiradorIssues");
        only(&transport, "MiradorIssues", 200, ISSUES_LAST_PAGE);
        service.load_more("unstarted:todo");
        assert!(column(&service.board(&Shown::default(), NOW).unwrap(), "Todo").loading);
        service.read_pages(NOW).unwrap();
        assert_eq!(asked(&transport, "MiradorIssues"), before + 1);
        let calls = transport.calls.lock().unwrap().clone();
        assert_eq!(
            calls.last().unwrap().1["body"]["variables"]["after"],
            "cursor-2"
        );
        let board = service.board(&Shown::default(), NOW).unwrap();
        let todo = column(&board, "Todo");
        assert!(!todo.more && !todo.loading);
        assert_eq!(identifiers(&board, "Todo"), ["ELO-142", "STU-3"]);
        // Nothing more anywhere: nothing asked.
        service.load_more("unstarted:todo");
        service.read_pages(NOW).unwrap();
        assert_eq!(asked(&transport, "MiradorIssues"), before + 1);
    }

    #[test]
    fn a_dropped_issue_moves_at_once_and_back_if_linear_refuses() {
        let (service, transport, access, _) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        transport.reply("MiradorMoveIssue", 200, r#"{"data":{"issueUpdate":{"success":true,"issue":{"state":{"id":"state-stu-progress","name":"In Progress","type":"started"}}}}}"#);
        let notices = access.notices.load(Ordering::SeqCst);
        service
            .move_issue("issue-stu-3", "started:in progress")
            .unwrap();
        assert!(access.notices.load(Ordering::SeqCst) >= notices + 2);
        let calls = transport.calls.lock().unwrap().clone();
        assert_eq!(
            calls.last().unwrap().1["body"]["variables"],
            serde_json::json!({"id": "issue-stu-3", "stateId": "state-stu-progress"})
        );
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert!(identifiers(&board, "Todo").is_empty());
        assert_eq!(identifiers(&board, "In Progress"), ["STU-3"]);

        // Team STU has no « Bloquée ».
        let error = service
            .move_issue("issue-stu-3", "started:bloquée")
            .unwrap_err();
        assert_eq!(
            error,
            "L'équipe Studio n'a pas cet état : STU-3 reste en In Progress."
        );
        // Linear refuses: back in its column.
        only(&transport, "MiradorMoveIssue", 401, AUTH_ERROR);
        let error = service
            .move_issue("issue-stu-3", "completed:done")
            .unwrap_err();
        assert!(
            error.starts_with("STU-3 reste en In Progress : "),
            "{error}"
        );
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(identifiers(&board, "In Progress"), ["STU-3"]);
        assert!(identifiers(&board, "Done").is_empty());
    }

    #[test]
    fn one_key_per_linear_workspace() {
        let (service, transport, _, _) = two_workspaces();
        assert_eq!(saved_keys(&service), ["lin_api_a", "lin_api_b"]);
        let board = service.board(&Shown::default(), NOW).unwrap();
        let cards = &column(&board, "Todo").cards;
        assert_eq!(cards.len(), 2);
        // The other workspace's was changed last.
        assert_eq!(cards[0].organization_name.as_deref(), Some("Studio Bleu"));
        assert_eq!(cards[1].organization_name.as_deref(), Some("Atelier Nord"));
        assert_eq!(board.to_launch, 1, "Studio Bleu's");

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
        assert_eq!(column(&board, "Todo").cards.len(), 1);
    }

    #[test]
    fn a_refused_key_does_not_stop_the_others() {
        let (service, transport, _, _) = two_workspaces();
        transport.replace("lin_api_a", "MiradorChanges", 401, AUTH_ERROR);
        transport.reply_to("lin_api_b", "MiradorChanges", 200, NO_ISSUES);
        assert!(service.sync(NOW + 60_000).is_err());
        let board = service.board(&Shown::default(), NOW + 60_000).unwrap();
        assert_eq!(
            column(&board, "Todo").cards.len(),
            2,
            "its last issues stay"
        );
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
            let cards = column(&board, "Todo").cards.clone();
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

        // The issue moves with its own workspace's key, to its team's state read with the
        // teams: no need to ask for them.
        transport.reply_to(
            "lin_api_b",
            "MiradorMoveIssue",
            200,
            r#"{"data":{"issueUpdate":{"success":true,"issue":{"state":{"id":"state-other-progress","name":"In Progress","type":"started"}}}}}"#,
        );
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
        assert_eq!(asked(&transport, "MiradorTeamStates"), 0);
        let calls = transport.calls.lock().unwrap().clone();
        let (_, call) = calls.last().unwrap();
        assert_eq!(call["key"], "lin_api_b");
        assert_eq!(call["body"]["variables"]["stateId"], "state-other-progress");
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
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let item = service.secrets.read().unwrap().unwrap();
        let saved = keys::decode(&item).unwrap();
        assert_eq!(saved[0].key, "lin_api_old");
        assert_eq!(
            saved[0].organization.as_ref().map(|o| o.name.as_str()),
            Some("Atelier Nord")
        );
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
        assert_eq!(board.subtitle, "Issues de Linear.");
    }

    #[test]
    fn a_failed_reading_keeps_the_last_issues() {
        let (service, transport, access, _) = setup(Some("lin_api_ok"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["STU-3"]);
        assert_eq!(service.key_status().label, "Connecté à Atelier Nord.");
        assert!(access.notices.load(Ordering::SeqCst) >= 2);
        let calls = transport.calls.lock().unwrap().clone();
        assert!(calls.iter().all(|(_, c)| c["key"] == "lin_api_ok"));

        // Offline: the issue stays, with a sentence.
        *transport.offline.lock().unwrap() = true;
        assert!(service.sync(NOW + 60_000).is_err());
        let board = service.board(&Shown::default(), NOW + 60_000).unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["STU-3"]);
        assert_eq!(
            board.error.as_deref(),
            Some("Linear injoignable : vérifier la connexion.")
        );
        assert_eq!(board.subtitle, "Issues lues il y a 1 min.");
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
        atelier(&transport, ISSUES_LAST_PAGE);
        transport.reply(
            "MiradorMoveIssue",
            200,
            r#"{"data":{"issueUpdate":{"success":true,"issue":{"state":{"id":"state-stu-progress","name":"In Progress","type":"started"}}}}}"#,
        );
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
        assert_eq!(transport.operations().last().unwrap(), "MiradorMoveIssue");
        let board = service.board(&Shown::default(), NOW + 1000).unwrap();
        let card = &column(&board, "In Progress").cards[0];
        assert_eq!(card.identifier, "STU-3");
        assert_eq!(card.state_label, "In Progress");
        assert!(!card.can_launch);
        assert_eq!(card.status_label.as_deref(), Some(board::SESSION_EXPECTED));
        assert_eq!(board.to_launch, 0, "a session is coming");
    }

    #[test]
    fn a_launch_that_cannot_open_is_forgotten() {
        let (service, transport, access, workspace) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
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
        let _ = ISSUE_MOVED;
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
        atelier(&transport, ISSUES_LAST_PAGE);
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
        let catalog_calls = || asked(&transport, "MiradorCatalog");
        assert_eq!(catalog_calls(), 1);
        service.request_refresh();
        for _ in 0..200 {
            if catalog_calls() == 2 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(catalog_calls(), 2, "« Actualiser » reads the teams again");
        // « Voir plus » wakes the thread too, without waiting a minute.
        only(&transport, "MiradorIssues", 200, ISSUES_PAGE);
        service.request_refresh();
        for _ in 0..200 {
            if column(&service.board(&Shown::default(), NOW).unwrap(), "Todo").more {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let before = asked(&transport, "MiradorIssues");
        service.load_more("unstarted:todo");
        for _ in 0..200 {
            if asked(&transport, "MiradorIssues") > before {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(asked(&transport, "MiradorIssues") > before);
    }
}
