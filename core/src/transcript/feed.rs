//! Merges what the transcripts say into the store. The hooks stay the source of truth: a
//! session they reported only gets what they leave empty (title, entry point, transcript) and
//! a later activity; its state and its requests are theirs alone.

use super::scan::Update;
use crate::detect::attach;
use crate::model::{AgentKind, Session, SessionSource, Workspace};
use crate::store::{Store, StoreError};

/// Saves one update, and the names its tool gives the session (`session_names`). Returns
/// whether something the apps show changed.
pub fn apply(store: &Store, workspaces: &[Workspace], update: &Update) -> Result<bool, StoreError> {
    let changed = apply_session(store, workspaces, update)?;
    let t = &update.transcript;
    let keep = match t.agent {
        AgentKind::ClaudeCode => crate::session_names::save,
        AgentKind::Codex => crate::session_names::replace,
    };
    let named = keep(store, &t.session_id, &t.names)?;
    Ok(changed || named)
}

fn apply_session(
    store: &Store,
    workspaces: &[Workspace],
    update: &Update,
) -> Result<bool, StoreError> {
    let t = &update.transcript;
    let Some(cwd) = t.cwd.clone() else {
        return Ok(false);
    };
    let last_activity_at = t.last_activity_at();
    match store.session_with_source(&t.session_id)? {
        None => {
            let session = Session {
                session_id: t.session_id.clone(),
                workspace_id: attach(workspaces, &cwd),
                title: t.title.clone(),
                state: update.state,
                cwd,
                transcript_path: Some(t.path.clone()),
                entrypoint: t.entrypoint.clone(),
                started_at: t
                    .started_at
                    .unwrap_or(last_activity_at)
                    .min(last_activity_at),
                last_activity_at,
                summary: update.summary.clone(),
                ended_at: None,
                last_prompt_at: t.last_prompt_at,
                agent: t.agent,
                mode: None,
            };
            store.insert_transcript_session(&session)
        }
        Some((existing, SessionSource::Transcript)) => {
            let session = Session {
                title: t.title.clone().or_else(|| existing.title.clone()),
                state: crate::review::keep_read(&existing, update.state, last_activity_at),
                transcript_path: Some(t.path.clone()),
                entrypoint: t.entrypoint.clone().or_else(|| existing.entrypoint.clone()),
                last_activity_at,
                // As with the hooks, a summary stays until the next turn ends.
                summary: update.summary.clone().or_else(|| existing.summary.clone()),
                last_prompt_at: existing.last_prompt_at.max(t.last_prompt_at),
                ..existing.clone()
            };
            if session == existing {
                return Ok(false);
            }
            store.update_transcript_session(&session)
        }
        Some((existing, SessionSource::Hook)) => {
            let session = Session {
                title: existing.title.clone().or_else(|| t.title.clone()),
                entrypoint: existing.entrypoint.clone().or_else(|| t.entrypoint.clone()),
                transcript_path: existing
                    .transcript_path
                    .clone()
                    .or_else(|| Some(t.path.clone())),
                last_activity_at: existing.last_activity_at.max(last_activity_at),
                last_prompt_at: existing.last_prompt_at.max(t.last_prompt_at),
                // The first hook Mirador heard may come long after the session began (Mirador
                // started later, or the hooks were installed during it): the transcript's first
                // line tells.
                started_at: t
                    .started_at
                    .map_or(existing.started_at, |at| at.min(existing.started_at)),
                ..existing.clone()
            };
            if session == existing {
                return Ok(false);
            }
            store.complete_hooked_session(&session)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::Candidate;
    use crate::engine::Engine;
    use crate::hook_event::{HookEvent, PERMISSION_REQUEST, USER_PROMPT_SUBMIT};
    use crate::model::SessionState;
    use crate::transcript::scan::{Last, Transcript};
    use serde_json::json;
    use std::path::PathBuf;

    fn store() -> Store {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_candidates(
                &[Candidate {
                    key: PathBuf::from("/w/app"),
                    name: "app".into(),
                    folders: vec![PathBuf::from("/w/app")],
                    ..Candidate::default()
                }],
                0,
            )
            .unwrap();
        store
    }

    fn update(state: SessionState, at: i64) -> Update {
        Update {
            transcript: Transcript {
                session_id: "s1".into(),
                path: PathBuf::from("/c/projects/-w-app/s1.jsonl"),
                modified_at: at,
                cwd: Some(PathBuf::from("/w/app/src")),
                entrypoint: Some("claude-vscode".into()),
                title: Some("Ajoute l'export CSV".into()),
                started_at: Some(at - 10),
                last: Last::Answer,
                last_entry_at: Some(at),
                ..Transcript::default()
            },
            state,
            summary: Some("Fait — Export ajouté.".into()),
        }
    }

    #[test]
    fn a_session_without_hooks_is_created_then_followed() {
        let store = store();
        let workspaces = store.workspaces().unwrap();
        assert!(apply(&store, &workspaces, &update(SessionState::Review, 1_000)).unwrap());
        let (session, source) = store.session_with_source("s1").unwrap().unwrap();
        assert_eq!(source, SessionSource::Transcript);
        assert_eq!(session.workspace_id, Some(workspaces[0].id));
        assert_eq!(session.state, SessionState::Review);
        assert_eq!(session.title.as_deref(), Some("Ajoute l'export CSV"));
        assert_eq!(session.started_at, 990);
        assert_eq!(session.ended_at, None);

        // Same again: nothing changes.
        assert!(!apply(&store, &workspaces, &update(SessionState::Review, 1_000)).unwrap());
        // Time goes by: « Au repos », the summary stays.
        let mut later = update(SessionState::Idle, 1_000);
        later.summary = None;
        assert!(apply(&store, &workspaces, &later).unwrap());
        let session = store.session("s1").unwrap().unwrap();
        assert_eq!(session.state, SessionState::Idle);
        assert_eq!(session.summary.as_deref(), Some("Fait — Export ajouté."));
        assert_eq!(store.snapshot(0).unwrap().sessions.len(), 1);
    }

    #[test]
    fn the_hooks_keep_the_upper_hand() {
        let store = store();
        let workspaces = store.workspaces().unwrap();
        apply(&store, &workspaces, &update(SessionState::Review, 1_000)).unwrap();

        // Mirador gets connected: the session's next hook event takes it over.
        let mut engine = Engine::new(store).unwrap();
        let event = |name: &str, extra: serde_json::Value| {
            let mut raw = json!({"session_id": "s1", "cwd": "/w/app/src", "hook_event_name": name});
            for (k, v) in extra.as_object().unwrap() {
                raw[k] = v.clone();
            }
            HookEvent::parse(raw).unwrap()
        };
        engine
            .handle(
                &event(USER_PROMPT_SUBMIT, json!({"prompt": "Et les filtres ?"})),
                None,
                2_000,
            )
            .unwrap();
        engine
            .handle(
                &event(
                    PERMISSION_REQUEST,
                    json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}),
                ),
                None,
                3_000,
            )
            .unwrap();
        let store = engine.store();
        let (session, source) = store.session_with_source("s1").unwrap().unwrap();
        assert_eq!(source, SessionSource::Hook);
        assert_eq!(session.state, SessionState::Waiting);
        // The title came from the transcript and stays.
        assert_eq!(session.title.as_deref(), Some("Ajoute l'export CSV"));

        // The transcript says the turn ended long ago: the hooks' state stays, the activity
        // only moves forward.
        assert!(!apply(store, &workspaces, &update(SessionState::Idle, 2_500)).unwrap());
        assert!(apply(store, &workspaces, &update(SessionState::Idle, 4_000)).unwrap());
        let session = store.session("s1").unwrap().unwrap();
        assert_eq!(session.state, SessionState::Waiting);
        assert_eq!(session.last_activity_at, 4_000);
        assert_eq!(store.pending_for_session("s1").unwrap().len(), 1);
    }

    #[test]
    fn a_hook_session_gets_what_it_lacks() {
        let store = store();
        let workspaces = store.workspaces().unwrap();
        let mut engine = Engine::new(store).unwrap();
        let raw = json!({"session_id": "s1", "cwd": "/w/app", "hook_event_name": "SessionStart"});
        engine
            .handle(&HookEvent::parse(raw).unwrap(), None, 5_000)
            .unwrap();
        let store = engine.store();
        assert!(apply(store, &workspaces, &update(SessionState::Review, 1_000)).unwrap());
        let session = store.session("s1").unwrap().unwrap();
        assert_eq!(session.title.as_deref(), Some("Ajoute l'export CSV"));
        assert_eq!(session.entrypoint.as_deref(), Some("claude-vscode"));
        assert_eq!(session.state, SessionState::Idle, "the hooks' state");
        assert_eq!(session.last_activity_at, 5_000);
        assert_eq!(
            session.started_at, 990,
            "the transcript's first line, not the first hook"
        );
        assert!(!apply(store, &workspaces, &update(SessionState::Review, 1_000)).unwrap());
    }
}
