//! « File de tâches » : the tasks written ahead for a workspace, in the order to do them.
//!
//! Mirador starts none of them by itself. When a session of the workspace finishes, the first
//! task is *proposed* ([`proposals`]); it starts on the user's click, through the same launch
//! as any request, and leaves the queue once that launch went through ([`remove`]). No timer
//! and no event ever reads the queue to act on it.
//!
//! A workspace with a task is validated, as a pinned or a tagged one: detection then keeps it,
//! and its queue with it.

use crate::chat_tools::links::{ATTACHMENTS_FOLDER, mentions_in};
use crate::model::{SessionState, Snapshot, WorkspaceStatus};
use crate::store::{Store, StoreError};
use rusqlite::{OptionalExtension, Row, params};
use std::fs::File;
use std::path::Path;
use std::time::SystemTime;

/// A task written ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedTask {
    pub id: i64,
    pub workspace_id: i64,
    /// The request as it will be handed over, trimmed, never empty.
    pub text: String,
    /// Milliseconds.
    pub created_at: i64,
}

#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("{}", tr!("Cette tâche est vide."))]
    Empty,
    /// Removed or started meanwhile.
    #[error("{}", tr!("Cette tâche n’est plus dans la file."))]
    Gone,
    #[error("{}", tr!("Workspace introuvable."))]
    NoWorkspace,
    /// A second click while the first one opens the editor.
    #[error("{}", tr!("Cette tâche est déjà en cours de lancement."))]
    Launching,
}

impl From<rusqlite::Error> for QueueError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(error.into())
    }
}

type Result<T, E = QueueError> = std::result::Result<T, E>;

const SELECT: &str = "SELECT id, workspace_id, text, created_at FROM queued_tasks";

fn from_row(row: &Row) -> rusqlite::Result<QueuedTask> {
    Ok(QueuedTask {
        id: row.get(0)?,
        workspace_id: row.get(1)?,
        text: row.get(2)?,
        created_at: row.get(3)?,
    })
}

/// Every workspace's tasks, each workspace's in order.
pub fn all(store: &Store) -> Result<Vec<QueuedTask>> {
    let mut statement = store
        .connection()
        .prepare(&format!("{SELECT} ORDER BY workspace_id, position, id"))?;
    let rows = statement.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn task(store: &Store, id: i64) -> Result<Option<QueuedTask>> {
    Ok(store
        .connection()
        .query_row(&format!("{SELECT} WHERE id = ?1"), [id], from_row)
        .optional()?)
}

/// « Mettre en file » : after the workspace's other tasks. Returns the task as kept.
pub fn add(store: &Store, workspace_id: i64, text: &str, now: i64) -> Result<QueuedTask> {
    let text = clean(text)?;
    let workspace = store
        .workspace(workspace_id)?
        .ok_or(QueueError::NoWorkspace)?;
    if workspace.status != WorkspaceStatus::Validated {
        store.set_workspace_status(workspace_id, WorkspaceStatus::Validated)?;
    }
    let conn = store.connection();
    conn.execute(
        "INSERT INTO queued_tasks (workspace_id, position, text, created_at)
         SELECT ?1, COALESCE(MAX(position), -1) + 1, ?2, ?3
         FROM queued_tasks WHERE workspace_id = ?1",
        params![workspace_id, text, now],
    )?;
    Ok(QueuedTask {
        id: conn.last_insert_rowid(),
        workspace_id,
        text: text.to_string(),
        created_at: now,
    })
}

/// Rewrites a task, at its place.
pub fn edit(store: &Store, id: i64, text: &str) -> Result<()> {
    let text = clean(text)?;
    let changed = store.connection().execute(
        "UPDATE queued_tasks SET text = ?2 WHERE id = ?1",
        params![id, text],
    )?;
    if changed == 0 {
        return Err(QueueError::Gone);
    }
    Ok(())
}

/// Moves a task to `index` in its workspace's queue (0 is first; past the end is last).
pub fn move_to(store: &Store, id: i64, index: usize) -> Result<()> {
    let workspace_id = task(store, id)?.ok_or(QueueError::Gone)?.workspace_id;
    let tx = store.connection().unchecked_transaction()?;
    let mut ids: Vec<i64> = tx
        .prepare("SELECT id FROM queued_tasks WHERE workspace_id = ?1 ORDER BY position, id")?
        .query_map([workspace_id], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    ids.retain(|other| *other != id);
    ids.insert(index.min(ids.len()), id);
    for (position, id) in ids.iter().enumerate() {
        tx.execute(
            "UPDATE queued_tasks SET position = ?2 WHERE id = ?1",
            params![id, position as i64],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Takes a task out: removed by the user, or started. Returns whether it was there.
pub fn remove(store: &Store, id: i64) -> Result<bool> {
    let removed = store
        .connection()
        .execute("DELETE FROM queued_tasks WHERE id = ?1", [id])?;
    Ok(removed > 0)
}

fn clean(text: &str) -> Result<&str> {
    let text = text.trim();
    if text.is_empty() {
        return Err(QueueError::Empty);
    }
    Ok(text)
}

/// The files joined to waiting tasks are copies in the project's folder, removed a week after
/// they were made (`chat_tools::compose`). A task may wait longer: the week of its files starts
/// again. Called before each cleanup of `folder`, and when a task starts.
pub fn keep_joined_files(folder: &Path, tasks: &[QueuedTask]) {
    let now = SystemTime::now();
    let joined = tasks.iter().flat_map(|task| mentions_in(&task.text));
    for path in joined {
        let copy = Path::new(&path)
            .strip_prefix(ATTACHMENTS_FOLDER)
            .is_ok_and(|name| name.components().count() == 1);
        if !copy {
            continue;
        }
        // Gone, or of another project: nothing to keep here.
        if let Ok(file) = File::options().write(true).open(folder.join(&path)) {
            let _ = file.set_modified(now);
        }
    }
}

/// The next task of a workspace, beside its session that just finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub session_id: String,
    pub task: QueuedTask,
    /// The tasks after this one.
    pub then: usize,
}

/// What to propose: for each workspace with a queue, its first task, beside the workspace's
/// session that finished last and was not looked at yet (« À relire »). Once it is read, or at
/// work again, the proposal goes; the queue stays on the workspace's page.
/// `tasks` as [`all`] gives them.
pub fn proposals(snapshot: &Snapshot, tasks: &[QueuedTask]) -> Vec<Proposal> {
    tasks
        .chunk_by(|a, b| a.workspace_id == b.workspace_id)
        .filter_map(|queue| {
            let next = queue.first()?;
            let finished = snapshot
                .sessions
                .iter()
                .filter(|s| {
                    s.workspace_id == Some(next.workspace_id) && s.state == SessionState::Review
                })
                .max_by_key(|s| s.last_activity_at)?;
            Some(Proposal {
                session_id: finished.session_id.clone(),
                task: next.clone(),
                then: queue.len() - 1,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Candidate;
    use crate::model::Session;
    use std::path::PathBuf;

    const NOW: i64 = 1_797_000_000_000;

    /// A base with the suggested workspaces `/w/portail` and `/w/studio`.
    fn store() -> (Store, i64, i64) {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_candidates(&[candidate("portail"), candidate("studio")], NOW)
            .unwrap();
        let id = |name: &str| {
            let workspaces = store.workspaces().unwrap();
            workspaces.iter().find(|w| w.name == name).unwrap().id
        };
        let (portail, studio) = (id("portail"), id("studio"));
        (store, portail, studio)
    }

    fn candidate(name: &str) -> Candidate {
        Candidate {
            key: PathBuf::from(format!("/w/{name}")),
            name: name.into(),
            folders: vec![PathBuf::from(format!("/w/{name}"))],
            ..Candidate::default()
        }
    }

    fn texts(store: &Store, workspace_id: i64) -> Vec<String> {
        all(store)
            .unwrap()
            .into_iter()
            .filter(|t| t.workspace_id == workspace_id)
            .map(|t| t.text)
            .collect()
    }

    fn session(id: &str, workspace_id: i64, state: SessionState, at: i64) -> Session {
        Session {
            session_id: id.into(),
            workspace_id: Some(workspace_id),
            title: None,
            state,
            cwd: PathBuf::from("/w"),
            transcript_path: None,
            entrypoint: None,
            started_at: 0,
            last_activity_at: at,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    #[test]
    fn a_queue_keeps_its_order_through_edits_moves_and_removals() {
        let (store, portail, studio) = store();
        let first = add(&store, portail, "  Corriger l'export PDF \n", NOW).unwrap();
        assert_eq!(first.text, "Corriger l'export PDF");
        assert_eq!(task(&store, first.id).unwrap(), Some(first.clone()));
        let second = add(&store, portail, "Mettre à jour les tests", NOW).unwrap();
        let third = add(&store, portail, "Relire la page des tarifs", NOW).unwrap();
        add(&store, studio, "Ajouter le thème sombre", NOW).unwrap();

        move_to(&store, third.id, 0).unwrap();
        move_to(&store, first.id, 99).unwrap();
        edit(&store, second.id, "Mettre à jour les tests du panier").unwrap();
        assert_eq!(
            texts(&store, portail),
            [
                "Relire la page des tarifs",
                "Mettre à jour les tests du panier",
                "Corriger l'export PDF"
            ]
        );
        assert!(remove(&store, third.id).unwrap());
        assert!(!remove(&store, third.id).unwrap());
        // Added after a removal: still last.
        add(&store, portail, "Publier", NOW).unwrap();
        assert_eq!(
            texts(&store, portail),
            [
                "Mettre à jour les tests du panier",
                "Corriger l'export PDF",
                "Publier"
            ]
        );
        assert_eq!(texts(&store, studio), ["Ajouter le thème sombre"]);
    }

    #[test]
    fn an_empty_text_a_removed_task_and_an_unknown_workspace_are_refused() {
        let (store, portail, _) = store();
        assert!(matches!(
            add(&store, portail, " \n ", NOW),
            Err(QueueError::Empty)
        ));
        assert!(matches!(
            add(&store, 999, "Publier", NOW),
            Err(QueueError::NoWorkspace)
        ));
        let kept = add(&store, portail, "Publier", NOW).unwrap();
        assert!(matches!(
            edit(&store, kept.id, "  "),
            Err(QueueError::Empty)
        ));
        remove(&store, kept.id).unwrap();
        assert!(matches!(
            edit(&store, kept.id, "Publier la page"),
            Err(QueueError::Gone)
        ));
        assert!(matches!(move_to(&store, kept.id, 0), Err(QueueError::Gone)));
    }

    #[test]
    fn a_workspace_with_a_task_outlives_a_detection_that_misses_it() {
        let (store, portail, studio) = store();
        add(&store, portail, "Corriger l'export PDF", NOW).unwrap();
        // Neither is found any more: only the one without a task goes.
        store
            .upsert_candidates(&[candidate("autre")], NOW + 1)
            .unwrap();
        assert!(store.workspace(portail).unwrap().is_some());
        assert!(store.workspace(studio).unwrap().is_none());
        assert_eq!(texts(&store, portail), ["Corriger l'export PDF"]);
    }

    #[test]
    fn the_files_joined_to_a_waiting_task_outlive_the_weekly_cleanup() {
        use crate::chat_tools::compose::{Cited, compose};
        let dir = tempfile::tempdir().unwrap();
        let (project, desk) = (dir.path().join("portail"), dir.path().join("bureau"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&desk).unwrap();
        let joined = |name: &str| {
            let file = desk.join(name);
            std::fs::write(&file, "x").unwrap();
            let text = compose(
                &project,
                "Comme sur la maquette",
                &[],
                &[file],
                Cited::FromFolder,
            )
            .unwrap();
            let copy = project.join(&mentions_in(&text)[0]);
            let ten_days = std::time::Duration::from_secs(10 * 24 * 3600);
            let file = File::options().write(true).open(&copy).unwrap();
            file.set_modified(SystemTime::now() - ten_days).unwrap();
            (text, copy)
        };
        let (_, sent) = joined("envoyee.png");
        let (store, portail, _) = store();
        let task = |text: &str| add(&store, portail, text, NOW).unwrap();
        // Made before the next cleanup, which the second file would start.
        std::fs::write(desk.join("maquette.png"), "x").unwrap();
        let (text, waiting) = joined("maquette.png");
        assert!(!sent.exists());
        let tasks = [task(&text), task("Voir @../../secret.txt et @notes.md")];
        keep_joined_files(&project, &tasks);
        compose(
            &project,
            "Autre",
            &[],
            &[desk.join("envoyee.png")],
            Cited::FromFolder,
        )
        .unwrap();
        assert!(waiting.exists());
    }

    #[test]
    fn the_first_task_is_proposed_beside_the_session_that_just_finished() {
        let (store, portail, studio) = store();
        let first = add(&store, portail, "Corriger l'export PDF", NOW).unwrap();
        add(&store, portail, "Mettre à jour les tests", NOW).unwrap();
        add(&store, studio, "Ajouter le thème sombre", NOW).unwrap();
        let tasks = all(&store).unwrap();
        let mut snapshot = Snapshot {
            sessions: vec![
                session("older", portail, SessionState::Review, 10),
                session("latest", portail, SessionState::Review, 20),
                session("busy", studio, SessionState::Running, 30),
            ],
            ..Snapshot::default()
        };
        // One proposal per workspace, and none while nothing is finished there.
        assert_eq!(
            proposals(&snapshot, &tasks),
            [Proposal {
                session_id: "latest".into(),
                task: first,
                then: 1
            }]
        );
        // Read: the proposal goes with « À relire », the queue stays.
        for session in &mut snapshot.sessions {
            session.state = SessionState::Idle;
        }
        assert!(proposals(&snapshot, &tasks).is_empty());
        assert_eq!(all(&store).unwrap(), tasks);
    }
}
