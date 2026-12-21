//! When « À relire » ends: as soon as the user looks at the session from Mirador (its
//! conversation opened), or a day after its last activity. Then « Au repos », until Claude does
//! something new.

use crate::model::{Session, SessionState};
use crate::store::{Store, StoreError};

/// A finished turn stays « À relire » this long without activity, then « Au repos ».
pub const REVIEW_MS: i64 = 24 * 3600 * 1000;

/// The sessions « À relire » with no activity for `REVIEW_MS`, put « Au repos ». Returns whether
/// one changed.
pub fn settle(store: &Store, now: i64) -> Result<bool, StoreError> {
    let mut changed = false;
    for session in store.all_sessions()? {
        if session.state == SessionState::Review && now - session.last_activity_at >= REVIEW_MS {
            store.save_session(&at_rest(session))?;
            changed = true;
        }
    }
    Ok(changed)
}

/// The user opened the session from Mirador: « À relire » becomes « Au repos ». Other states
/// stay (a session that waits or runs still does). Returns whether it changed.
pub fn mark_read(store: &Store, session_id: &str) -> Result<bool, StoreError> {
    match store.session(session_id)? {
        Some(session) if session.state == SessionState::Review => {
            store.save_session(&at_rest(session))?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// What a transcript says about a session no hook reported, once read: a session put « Au
/// repos » stays so while nothing new happened in it, even if the transcript still reads as a
/// fresh answer.
pub fn keep_read(
    existing: &Session,
    computed: SessionState,
    last_activity_at: i64,
) -> SessionState {
    let read = existing.state == SessionState::Idle
        && computed == SessionState::Review
        && last_activity_at <= existing.last_activity_at;
    if read { SessionState::Idle } else { computed }
}

fn at_rest(session: Session) -> Session {
    Session {
        state: SessionState::Idle,
        ..session
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn session(id: &str, state: SessionState, last_activity_at: i64) -> Session {
        Session {
            session_id: id.into(),
            workspace_id: None,
            title: None,
            state,
            cwd: PathBuf::from("/w/app"),
            transcript_path: None,
            entrypoint: None,
            started_at: 0,
            last_activity_at,
            summary: Some("Fait.".into()),
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    #[test]
    fn review_ends_a_day_later() {
        let store = Store::open_in_memory().unwrap();
        store
            .save_session(&session("old", SessionState::Review, 1_000))
            .unwrap();
        store
            .save_session(&session("fresh", SessionState::Review, 1_000 + REVIEW_MS))
            .unwrap();
        store
            .save_session(&session("busy", SessionState::Running, 1_000))
            .unwrap();
        let now = 1_000 + REVIEW_MS + 1;
        assert!(settle(&store, now).unwrap());
        let state = |id: &str| store.session(id).unwrap().unwrap().state;
        assert_eq!(state("old"), SessionState::Idle);
        assert_eq!(state("fresh"), SessionState::Review);
        assert_eq!(state("busy"), SessionState::Running);
        assert_eq!(
            store.session("old").unwrap().unwrap().summary.as_deref(),
            Some("Fait.")
        );
        assert!(!settle(&store, now).unwrap());
    }

    #[test]
    fn opening_a_session_reads_it() {
        let store = Store::open_in_memory().unwrap();
        store
            .save_session(&session("s1", SessionState::Review, 5))
            .unwrap();
        store
            .save_session(&session("s2", SessionState::Waiting, 5))
            .unwrap();
        assert!(mark_read(&store, "s1").unwrap());
        assert_eq!(
            store.session("s1").unwrap().unwrap().state,
            SessionState::Idle
        );
        assert!(!mark_read(&store, "s1").unwrap());
        assert!(!mark_read(&store, "s2").unwrap());
        assert!(!mark_read(&store, "nobody").unwrap());
    }

    #[test]
    fn a_read_session_stays_at_rest_until_something_new() {
        let read = session("s1", SessionState::Idle, 100);
        assert_eq!(
            keep_read(&read, SessionState::Review, 100),
            SessionState::Idle
        );
        assert_eq!(
            keep_read(&read, SessionState::Review, 101),
            SessionState::Review
        );
        assert_eq!(
            keep_read(&read, SessionState::Running, 100),
            SessionState::Running
        );
        let unread = session("s1", SessionState::Review, 100);
        assert_eq!(
            keep_read(&unread, SessionState::Review, 100),
            SessionState::Review
        );
    }
}
