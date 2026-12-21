//! « Ponctuelle » : the sessions without workspace the user sets apart from « Non classé ». A
//! one-off request typed in some folder should neither wait there to be sorted nor ask for a
//! workspace of its own.
//!
//! - A workspace shown always wins: a session it covers is never one-off.
//! - Otherwise the user's choice on the session decides (« Marquer ponctuelle », « Remettre dans
//!   Non classé »), kept in the store (`session_one_off`).
//! - Without a choice, its folder does: one of the « Dossiers ponctuels » (« Toujours ponctuel
//!   dans ce dossier ») or the scratch folder where « Sans workspace » starts a conversation
//!   (`~/Mirador` by default). The exact folder only, not its subfolders.
//! - The folders live in the `settings` table apart from the app's settings, so that adding one
//!   from a session never races with Réglages saving the whole set.
//!
//! A one-off session stays in « Sessions » and in the chat's list, labelled « Ponctuelle », and
//! its requests reach the notch as before; « Journée » gathers them in a row of their own, last.

use crate::model::{Session, Snapshot};
use crate::store::{Store, StoreError};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// The `settings` key of the « Dossiers ponctuels »: a JSON list of absolute paths.
pub const FOLDERS_SETTING: &str = "one_off_folders";
/// The `settings` key of the scratch folder: an absolute path; missing or empty, the default.
pub const SCRATCH_SETTING: &str = "scratch_folder";
/// The scratch folder's name in the home folder, by default (`~/Mirador`).
pub const SCRATCH_DEFAULT_NAME: &str = "Mirador";
/// The list stays a list one can read in Réglages.
const MAX_FOLDERS: usize = 200;

#[derive(Debug, thiserror::Error)]
pub enum OneOffError {
    #[error("{}", tr!("Session introuvable."))]
    UnknownSession,
    #[error(
        "{}",
        tr!("« {0} » n'est pas un chemin complet : il faut la forme ~/Mirador ou /chemin/du/dossier.", .0)
    )]
    NotAbsolute(String),
    #[error("{}", tr!("Le dossier racine ne peut pas servir de dossier sans workspace."))]
    Root,
    #[error("{}", tr!("Impossible de créer {0} : {1}", .folder, .source))]
    Create {
        folder: String,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The folders whose sessions are one-off when the user did not say otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// « Dossiers ponctuels », in the order they were added.
    pub folders: Vec<PathBuf>,
    /// Where « Sans workspace » starts a conversation.
    pub scratch: PathBuf,
}

impl Rules {
    pub fn load(store: &Store, home: &Path) -> Result<Self, StoreError> {
        Ok(Self {
            folders: folders(store)?,
            scratch: scratch_folder(store, home)?,
        })
    }

    /// The exact folder only: `/w/notes` covers neither `/w` nor `/w/notes/sub`.
    pub fn covers(&self, cwd: &Path) -> bool {
        let cwd = clean(cwd);
        cwd == clean(&self.scratch) || self.folders.iter().any(|f| clean(f) == cwd)
    }

    /// Whether a session no workspace covers is one-off: the user's choice (`mark`), else its
    /// folder.
    pub fn is_one_off(&self, session: &Session, mark: Option<bool>) -> bool {
        mark.unwrap_or_else(|| self.covers(&session.cwd))
    }
}

/// Fills `snapshot.one_off`: the sessions without workspace shown that are one-off.
pub fn apply(store: &Store, snapshot: &mut Snapshot, home: &Path) -> Result<(), StoreError> {
    let rules = Rules::load(store, home)?;
    let marks = store.session_one_off_marks()?;
    let one_off: BTreeSet<String> = snapshot
        .sessions
        .iter()
        .filter(|s| snapshot.workspace(s.workspace_id).is_none())
        .filter(|s| rules.is_one_off(s, marks.get(&s.session_id).copied()))
        .map(|s| s.session_id.clone())
        .collect();
    snapshot.one_off = one_off;
    Ok(())
}

/// « Marquer ponctuelle » (`true`) or « Remettre dans Non classé » (`false`) on a session. A
/// choice that matches its folder's rule is not kept: the folder decides again (taking the
/// folder out of the list later moves the session back too).
pub fn mark(
    store: &Store,
    session_id: &str,
    one_off: bool,
    home: &Path,
) -> Result<(), OneOffError> {
    let session = store
        .session(session_id)?
        .ok_or(OneOffError::UnknownSession)?;
    let by_folder = Rules::load(store, home)?.covers(&session.cwd);
    let mark = (one_off != by_folder).then_some(one_off);
    store.set_session_one_off(session_id, mark)?;
    Ok(())
}

/// « Toujours ponctuel dans ce dossier » on a session: its folder joins the list, and the
/// sessions of that very folder put back in « Non classé » by hand follow the folder from now
/// on (the newer, broader choice). Those marked « Ponctuelle » by hand stay so, even if the
/// folder leaves the list later. Returns the folder.
pub fn keep_folder_of(store: &Store, session_id: &str) -> Result<PathBuf, OneOffError> {
    let session = store
        .session(session_id)?
        .ok_or(OneOffError::UnknownSession)?;
    let folder = clean(&session.cwd);
    add_folder(store, &folder)?;
    let marks = store.session_one_off_marks()?;
    for other in store.all_sessions()? {
        if clean(&other.cwd) == folder && marks.get(&other.session_id) == Some(&false) {
            store.set_session_one_off(&other.session_id, None)?;
        }
    }
    Ok(folder)
}

/// « Dossiers ponctuels », in the order they were added.
pub fn folders(store: &Store) -> Result<Vec<PathBuf>, StoreError> {
    Ok(store
        .setting(FOLDERS_SETTING)?
        .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
        .unwrap_or_default()
        .into_iter()
        .filter(|f| !f.trim().is_empty())
        .map(PathBuf::from)
        .collect())
}

/// Adds a folder to the list; false when it was there already.
pub fn add_folder(store: &Store, folder: &Path) -> Result<bool, StoreError> {
    let folder = clean(folder);
    let mut list = folders(store)?;
    if list.iter().any(|f| clean(f) == folder) {
        return Ok(false);
    }
    list.push(folder);
    let excess = list.len().saturating_sub(MAX_FOLDERS);
    list.drain(..excess);
    save_folders(store, &list)?;
    Ok(true)
}

/// Takes a folder out of the list (Réglages › Workspaces); false when it was not there. Its
/// sessions go back to « Non classé », unless the user marked them one by one.
pub fn remove_folder(store: &Store, folder: &Path) -> Result<bool, StoreError> {
    let folder = clean(folder);
    let mut list = folders(store)?;
    let before = list.len();
    list.retain(|f| clean(f) != folder);
    if list.len() == before {
        return Ok(false);
    }
    save_folders(store, &list)?;
    Ok(true)
}

fn save_folders(store: &Store, list: &[PathBuf]) -> Result<(), StoreError> {
    let text: Vec<String> = list
        .iter()
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    store.set_setting(
        FOLDERS_SETTING,
        &serde_json::to_string(&text).unwrap_or_else(|_| "[]".into()),
    )
}

/// `~/Mirador`: where « Sans workspace » starts a conversation unless Réglages says otherwise.
pub fn default_scratch_folder(home: &Path) -> PathBuf {
    home.join(SCRATCH_DEFAULT_NAME)
}

/// The scratch folder of the settings, else the default.
pub fn scratch_folder(store: &Store, home: &Path) -> Result<PathBuf, StoreError> {
    Ok(store
        .setting(SCRATCH_SETTING)?
        .filter(|text| !text.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_scratch_folder(home)))
}

/// Whether the scratch folder is the default one (nothing set in Réglages).
pub fn scratch_is_default(store: &Store) -> Result<bool, StoreError> {
    Ok(store
        .setting(SCRATCH_SETTING)?
        .is_none_or(|text| text.trim().is_empty()))
}

/// Sets the scratch folder from what the user typed or chose: `~/…` stands for the home
/// folder; empty (or `None`) goes back to the default. Returns the folder now in use.
pub fn set_scratch_folder(
    store: &Store,
    text: Option<&str>,
    home: &Path,
) -> Result<PathBuf, OneOffError> {
    let text = text.map(str::trim).unwrap_or_default();
    if text.is_empty() {
        store.set_setting(SCRATCH_SETTING, "")?;
        return Ok(default_scratch_folder(home));
    }
    let folder = expand(text, home).ok_or_else(|| OneOffError::NotAbsolute(text.to_string()))?;
    if folder.parent().is_none() {
        return Err(OneOffError::Root);
    }
    let value = if folder == default_scratch_folder(home) {
        String::new()
    } else {
        folder.to_string_lossy().into_owned()
    };
    store.set_setting(SCRATCH_SETTING, &value)?;
    Ok(folder)
}

/// The scratch folder, created when it does not exist yet (« Sans workspace » is about to use
/// it).
pub fn ready_scratch_folder(store: &Store, home: &Path) -> Result<PathBuf, OneOffError> {
    let folder = scratch_folder(store, home)?;
    std::fs::create_dir_all(&folder).map_err(|source| OneOffError::Create {
        folder: crate::present::tilde(&folder.to_string_lossy()),
        source,
    })?;
    Ok(folder)
}

/// What Réglages › Workspaces shows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// « Dossiers ponctuels », in the order they were added.
    pub folders: Vec<PathBuf>,
    /// Where « Sans workspace » starts a conversation.
    pub scratch: PathBuf,
    /// Nothing set: the default, [`default_scratch_folder`].
    pub scratch_is_default: bool,
    pub default_scratch: PathBuf,
}

pub fn settings(store: &Store, home: &Path) -> Result<Settings, StoreError> {
    let rules = Rules::load(store, home)?;
    Ok(Settings {
        folders: rules.folders,
        scratch: rules.scratch,
        scratch_is_default: scratch_is_default(store)?,
        default_scratch: default_scratch_folder(home),
    })
}

/// The folders detection never proposes as workspaces: the list and the scratch folder (the
/// exact folders; a project inside one still is).
pub fn never_workspaces(store: &Store, home: &Path) -> Result<Vec<PathBuf>, StoreError> {
    let rules = Rules::load(store, home)?;
    Ok(rules
        .folders
        .into_iter()
        .chain(std::iter::once(rules.scratch))
        .collect())
}

/// `~` and `~/…` under the home folder, an absolute path as it is; `None` otherwise.
fn expand(text: &str, home: &Path) -> Option<PathBuf> {
    let path = if text == "~" {
        home.to_path_buf()
    } else if let Some(rest) = text.strip_prefix("~/").or_else(|| text.strip_prefix("~\\")) {
        home.join(rest)
    } else {
        PathBuf::from(text)
    };
    path.is_absolute().then(|| clean(&path))
}

/// Without `.` parts nor a trailing separator, so two spellings of a folder compare equal.
fn clean(path: &Path) -> PathBuf {
    path.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SessionState, Workspace, WorkspaceStatus};

    fn session(id: &str, cwd: &str, workspace_id: Option<i64>) -> Session {
        Session {
            session_id: id.into(),
            workspace_id,
            title: Some(format!("Tâche {id}")),
            state: SessionState::Review,
            cwd: PathBuf::from(cwd),
            transcript_path: None,
            entrypoint: Some("claude-vscode".into()),
            started_at: 0,
            last_activity_at: 10,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    fn workspace(id: i64, folder: &str) -> Workspace {
        Workspace {
            id,
            key: folder.into(),
            name: "app".into(),
            client: None,
            folders: vec![PathBuf::from(folder)],
            code_workspace: None,
            keywords: vec![],
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Validated,
            sources: vec![],
            pinned: false,
            tags: Vec::new(),
        }
    }

    /// The store's snapshot with the one-off sessions filled in, as the engine gives it.
    fn snapshot(store: &Store, home: &Path) -> Snapshot {
        let mut snapshot = store.snapshot(0).unwrap();
        apply(store, &mut snapshot, home).unwrap();
        snapshot
    }

    const HOME: &str = "/home/u";

    #[test]
    fn marking_a_session_sets_it_apart_and_back() {
        let store = Store::open_in_memory().unwrap();
        let home = Path::new(HOME);
        store
            .save_session(&session("s1", "/tmp/essai", None))
            .unwrap();
        store
            .save_session(&session("s2", "/tmp/essai", None))
            .unwrap();
        assert!(snapshot(&store, home).one_off.is_empty());

        mark(&store, "s1", true, home).unwrap();
        let shown = snapshot(&store, home);
        assert!(shown.is_one_off(shown.session("s1").unwrap()));
        assert!(
            !shown.is_one_off(shown.session("s2").unwrap()),
            "one session, not its folder"
        );
        assert_eq!(
            shown.group(shown.session("s2").unwrap()),
            crate::model::SessionGroup::Unsorted
        );

        // « Remettre dans Non classé »: nothing kept, the folder decides again.
        mark(&store, "s1", false, home).unwrap();
        assert!(snapshot(&store, home).one_off.is_empty());
        assert!(store.session_one_off_marks().unwrap().is_empty());
        assert!(matches!(
            mark(&store, "nobody", true, home),
            Err(OneOffError::UnknownSession)
        ));
    }

    #[test]
    fn a_folder_rule_covers_its_exact_folder_only() {
        let store = Store::open_in_memory().unwrap();
        let home = Path::new(HOME);
        store.save_session(&session("a", "/w/notes", None)).unwrap();
        store
            .save_session(&session("b", "/w/notes/", None))
            .unwrap();
        store
            .save_session(&session("sub", "/w/notes/sub", None))
            .unwrap();
        store.save_session(&session("up", "/w", None)).unwrap();
        // « Remettre dans Non classé » on « a » before the rule: the rule is broader and newer.
        store.set_session_one_off("a", Some(false)).unwrap();

        assert_eq!(
            keep_folder_of(&store, "b").unwrap(),
            PathBuf::from("/w/notes")
        );
        assert_eq!(folders(&store).unwrap(), vec![PathBuf::from("/w/notes")]);
        let shown = snapshot(&store, home);
        assert_eq!(
            shown.one_off,
            BTreeSet::from(["a".to_string(), "b".to_string()])
        );

        // A future session started in that folder is one-off at once.
        store
            .save_session(&session("later", "/w/notes", None))
            .unwrap();
        assert!(snapshot(&store, home).one_off.contains("later"));

        // Put back by hand, against the rule: kept as a choice.
        mark(&store, "later", false, home).unwrap();
        assert!(!snapshot(&store, home).one_off.contains("later"));
        assert_eq!(
            store.session_one_off_marks().unwrap().get("later"),
            Some(&false)
        );

        // Out of the list: its sessions are « Non classé » again.
        assert!(!add_folder(&store, Path::new("/w/notes/")).unwrap());
        assert!(remove_folder(&store, Path::new("/w/notes")).unwrap());
        assert!(!remove_folder(&store, Path::new("/w/notes")).unwrap());
        assert!(snapshot(&store, home).one_off.is_empty());
    }

    #[test]
    fn a_workspace_always_wins() {
        let store = Store::open_in_memory().unwrap();
        let home = Path::new(HOME);
        let mut covered = session("w", "/w/app", None);
        store.save_session(&covered).unwrap();
        add_folder(&store, Path::new("/w/app")).unwrap();
        mark(&store, "w", true, home).unwrap();
        assert!(snapshot(&store, home).one_off.contains("w"));

        // A workspace now covers the folder: the session is the workspace's.
        let mut shown = snapshot(&store, home);
        shown.workspaces.push(workspace(7, "/w"));
        covered.workspace_id = Some(7);
        shown.sessions = vec![covered];
        apply(&store, &mut shown, home).unwrap();
        assert!(shown.one_off.is_empty());
        assert!(!shown.is_one_off(&shown.sessions[0]));
        assert_eq!(
            shown.group(&shown.sessions[0]),
            crate::model::SessionGroup::Workspace(7)
        );
    }

    #[test]
    fn the_scratch_folder_is_one_off_and_set_in_the_settings() {
        let store = Store::open_in_memory().unwrap();
        // `/home/u` and `/` are no absolute paths under Windows.
        let (home, root) = if cfg!(windows) {
            (Path::new(r"C:\Users\u"), r"C:\")
        } else {
            (Path::new(HOME), "/")
        };
        let scratch = home.join("Mirador");
        assert_eq!(scratch_folder(&store, home).unwrap(), scratch);
        assert!(scratch_is_default(&store).unwrap());
        store
            .save_session(&session("s", &scratch.to_string_lossy(), None))
            .unwrap();
        store
            .save_session(&session("t", &scratch.join("sub").to_string_lossy(), None))
            .unwrap();
        assert_eq!(
            snapshot(&store, home).one_off,
            BTreeSet::from(["s".to_string()])
        );

        assert_eq!(
            set_scratch_folder(&store, Some("~/brouillons/"), home).unwrap(),
            home.join("brouillons")
        );
        assert!(!scratch_is_default(&store).unwrap());
        assert!(snapshot(&store, home).one_off.is_empty());
        assert!(matches!(
            set_scratch_folder(&store, Some("brouillons"), home),
            Err(OneOffError::NotAbsolute(_))
        ));
        assert!(matches!(
            set_scratch_folder(&store, Some(root), home),
            Err(OneOffError::Root)
        ));
        // The default typed out, or nothing: back to the default.
        set_scratch_folder(&store, Some("~/Mirador"), home).unwrap();
        assert!(scratch_is_default(&store).unwrap());
        set_scratch_folder(&store, None, home).unwrap();
        assert_eq!(never_workspaces(&store, home).unwrap(), vec![scratch]);
    }

    #[test]
    fn the_scratch_folder_is_created_on_demand() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_in_memory().unwrap();
        let folder = ready_scratch_folder(&store, dir.path()).unwrap();
        assert_eq!(folder, dir.path().join("Mirador"));
        assert!(folder.is_dir());
    }
}
