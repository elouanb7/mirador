//! « Épingler » : the sessions the user keeps at hand, Mirador's own (Claude Code has no such
//! thing). Kept in the base (`session_pins`), in the order they were pinned. A pinned session
//! stays listed past the 7 days of the lists, until the user takes the pin off; the chat shows
//! the pinned ones first, under « Épinglées ».

use crate::model::Snapshot;
use crate::store::{Store, StoreError};

#[derive(Debug, thiserror::Error)]
pub enum PinError {
    #[error("{}", tr!("Session introuvable."))]
    UnknownSession,
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// « Épingler » (`true`) or « Retirer l’épingle » (`false`). Returns whether it changed.
pub fn set(store: &Store, session_id: &str, pinned: bool, now: i64) -> Result<bool, PinError> {
    if store.session(session_id)?.is_none() {
        return Err(PinError::UnknownSession);
    }
    Ok(store.set_session_pinned(session_id, pinned, now)?)
}

/// Fills `snapshot.pinned`.
pub fn apply(store: &Store, snapshot: &mut Snapshot) -> Result<(), StoreError> {
    let pinned = store.pinned_sessions()?;
    snapshot.pinned = snapshot
        .sessions
        .iter()
        .filter(|s| pinned.contains(&s.session_id))
        .map(|s| s.session_id.clone())
        .collect();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Session, SessionState};
    use std::path::PathBuf;

    fn session(id: &str, at: i64) -> Session {
        Session {
            session_id: id.into(),
            workspace_id: None,
            title: None,
            state: SessionState::Idle,
            cwd: PathBuf::from("/w/app"),
            transcript_path: None,
            entrypoint: None,
            started_at: at,
            last_activity_at: at,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    #[test]
    fn pinning_and_unpinning() {
        let store = Store::open_in_memory().unwrap();
        store.save_session(&session("s1", 10)).unwrap();
        store.save_session(&session("s2", 10)).unwrap();
        assert!(set(&store, "s1", true, 100).unwrap());
        assert!(!set(&store, "s1", true, 200).unwrap());
        let mut snapshot = store.snapshot(0).unwrap();
        apply(&store, &mut snapshot).unwrap();
        assert!(snapshot.is_pinned("s1"));
        assert!(!snapshot.is_pinned("s2"));
        assert!(set(&store, "s1", false, 300).unwrap());
        assert!(!set(&store, "s1", false, 300).unwrap());
        let mut snapshot = store.snapshot(0).unwrap();
        apply(&store, &mut snapshot).unwrap();
        assert!(snapshot.pinned.is_empty());
        assert!(matches!(
            set(&store, "absent", true, 1),
            Err(PinError::UnknownSession)
        ));
    }

    #[test]
    fn a_pinned_session_stays_listed_past_the_window() {
        let store = Store::open_in_memory().unwrap();
        store.save_session(&session("old", 10)).unwrap();
        store.save_session(&session("older", 5)).unwrap();
        store.save_session(&session("new", 1_000)).unwrap();
        set(&store, "old", true, 2_000).unwrap();
        let ids: Vec<String> = store
            .snapshot(500)
            .unwrap()
            .sessions
            .into_iter()
            .map(|s| s.session_id)
            .collect();
        assert_eq!(ids, ["new", "old"]);
    }
}
