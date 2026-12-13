//! An issue launched from Mirador is linked to its session as soon as the session shows up
//! (cahier des charges: « la lie à la session dès SessionStart »).
//!
//! - `SessionStart` of a new session in the workspace an issue was launched in: the oldest
//!   launch still waiting there gets it (sessions resumed or compacted are not new).
//! - `UserPromptSubmit` naming the issue (« Prends l'issue ELO-142… », Mirador's own prompt):
//!   catches a session that attached to another workspace than the launch's (nested folders).
//!
//! A launch waits [`LINK_WINDOW_MS`]: past that, a prompt never sent no longer holds the issue.

use super::{Link, mentions};
use crate::hook_event::{HookEvent, SESSION_START, USER_PROMPT_SUBMIT};
use crate::model::Session;
use crate::store::{Store, StoreError};

pub const LINK_WINDOW_MS: i64 = 30 * 60 * 1000;

/// Launched recently, no session yet.
pub fn is_pending(link: &Link, now: i64) -> bool {
    link.session_id.is_none() && now - link.launched_at <= LINK_WINDOW_MS
}

/// Called by the engine after each hook event, once the session is saved. Returns the issue
/// linked, if any.
pub fn on_event(
    store: &Store,
    event: &HookEvent,
    session: &Session,
    now: i64,
) -> Result<Option<String>, StoreError> {
    let candidate = match event.name.as_str() {
        SESSION_START => {
            if matches!(event.text("source"), Some("resume" | "compact")) {
                return Ok(None);
            }
            let Some(workspace_id) = session.workspace_id else {
                return Ok(None);
            };
            if store.linear_link_of_session(&session.session_id)?.is_some() {
                return Ok(None);
            }
            store
                .pending_linear_launches(now - LINK_WINDOW_MS)?
                .into_iter()
                .find(|link| link.workspace_id == Some(workspace_id))
        }
        USER_PROMPT_SUBMIT => {
            let Some(prompt) = event.text("prompt") else {
                return Ok(None);
            };
            if store.linear_link_of_session(&session.session_id)?.is_some() {
                return Ok(None);
            }
            store
                .pending_linear_launches(now - LINK_WINDOW_MS)?
                .into_iter()
                .find(|link| mentions(prompt, &link.identifier))
        }
        _ => None,
    };
    match candidate {
        Some(link) if store.link_linear_session(&link.issue_id, &session.session_id, now)? => {
            Ok(Some(link.identifier))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use crate::detect::Candidate;
    use crate::engine::Engine;
    use crate::hook_event::HookEvent;
    use crate::linear::launch_prompt;
    use crate::model::WorkspaceStatus;
    use crate::store::Store;
    use serde_json::json;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    const NOW: i64 = 1_000_000_000;

    /// Two workspaces, `/w/portail` and `/w/bornes`, validated.
    fn engine() -> (Engine, i64, i64) {
        let store = Store::open_in_memory().unwrap();
        let candidate = |key: &str| Candidate {
            key: PathBuf::from(key),
            name: key.rsplit('/').next().unwrap().into(),
            folders: vec![PathBuf::from(key)],
            sources: BTreeSet::from(["cursor".to_string()]),
            ..Candidate::default()
        };
        store
            .upsert_candidates(&[candidate("/w/portail"), candidate("/w/bornes")], 1)
            .unwrap();
        let id = |key: &str| {
            store
                .workspaces()
                .unwrap()
                .into_iter()
                .find(|w| w.key == key)
                .unwrap()
                .id
        };
        let (portail, bornes) = (id("/w/portail"), id("/w/bornes"));
        store
            .set_workspace_status(portail, WorkspaceStatus::Validated)
            .unwrap();
        store
            .set_workspace_status(bornes, WorkspaceStatus::Validated)
            .unwrap();
        (Engine::new(store).unwrap(), portail, bornes)
    }

    fn event(name: &str, session: &str, cwd: &str, extra: serde_json::Value) -> HookEvent {
        let mut raw = json!({
            "hook_event_name": name,
            "session_id": session,
            "cwd": cwd,
        });
        if let (Some(raw), Some(extra)) = (raw.as_object_mut(), extra.as_object()) {
            raw.extend(extra.clone());
        }
        HookEvent::parse(raw).unwrap()
    }

    fn session_of(engine: &Engine, identifier: &str) -> Option<String> {
        engine
            .store()
            .linear_links()
            .unwrap()
            .into_iter()
            .find(|l| l.identifier == identifier)
            .and_then(|l| l.session_id)
    }

    #[test]
    fn links_the_launch_on_session_start() {
        let (mut engine, portail, bornes) = engine();
        let store = engine.store();
        store
            .record_linear_launch("issue-142", "ELO-142", portail, NOW)
            .unwrap();
        store
            .record_linear_launch("issue-143", "ELO-143", bornes, NOW + 1)
            .unwrap();

        // A session resumed in the workspace is not the launched one.
        let resumed = event(
            "SessionStart",
            "old",
            "/w/portail",
            json!({"source": "resume"}),
        );
        engine.handle(&resumed, None, NOW + 5).unwrap();
        assert_eq!(session_of(&engine, "ELO-142"), None);

        let start = event(
            "SessionStart",
            "s1",
            "/w/portail/src",
            json!({"source": "startup"}),
        );
        engine
            .handle(&start, Some("claude-vscode"), NOW + 10)
            .unwrap();
        assert_eq!(session_of(&engine, "ELO-142").as_deref(), Some("s1"));
        assert_eq!(session_of(&engine, "ELO-143"), None, "another workspace");

        // The same session starting again (clear) takes nothing more.
        let again = event(
            "SessionStart",
            "s1",
            "/w/portail",
            json!({"source": "clear"}),
        );
        engine.handle(&again, None, NOW + 20).unwrap();
        let links = engine.store().linear_links().unwrap();
        assert_eq!(
            links
                .iter()
                .filter(|l| l.session_id.as_deref() == Some("s1"))
                .count(),
            1
        );
    }

    #[test]
    fn links_by_the_prompt_when_the_session_lands_elsewhere() {
        let (mut engine, portail, _) = engine();
        engine
            .store()
            .record_linear_launch("issue-142", "ELO-142", portail, NOW)
            .unwrap();
        // The session runs in a folder no workspace covers.
        let start = event("SessionStart", "s2", "/elsewhere", json!({}));
        engine.handle(&start, None, NOW + 10).unwrap();
        assert_eq!(session_of(&engine, "ELO-142"), None);
        let prompt = event(
            "UserPromptSubmit",
            "s2",
            "/elsewhere",
            json!({"prompt": launch_prompt("ELO-142", None)}),
        );
        engine.handle(&prompt, None, NOW + 20).unwrap();
        assert_eq!(session_of(&engine, "ELO-142").as_deref(), Some("s2"));
    }

    #[test]
    fn an_old_launch_is_not_linked() {
        let (mut engine, portail, _) = engine();
        engine
            .store()
            .record_linear_launch("issue-142", "ELO-142", portail, NOW)
            .unwrap();
        let late = NOW + super::LINK_WINDOW_MS + 1;
        let start = event("SessionStart", "s3", "/w/portail", json!({}));
        engine.handle(&start, None, late).unwrap();
        assert_eq!(session_of(&engine, "ELO-142"), None);
    }

    #[test]
    fn launching_again_waits_for_a_new_session() {
        let (mut engine, portail, bornes) = engine();
        let store = engine.store();
        store
            .record_linear_launch("issue-142", "ELO-142", portail, NOW)
            .unwrap();
        let start = event("SessionStart", "s1", "/w/portail", json!({}));
        engine.handle(&start, None, NOW + 1).unwrap();
        assert_eq!(session_of(&engine, "ELO-142").as_deref(), Some("s1"));
        // Launched again, in another workspace: the link starts over.
        engine
            .store()
            .record_linear_launch("issue-142", "ELO-142", bornes, NOW + 100)
            .unwrap();
        let link = engine.store().linear_links().unwrap().remove(0);
        assert_eq!(link.workspace_id, Some(bornes));
        assert_eq!(link.session_id, None);
        assert_eq!(link.launched_at, NOW + 100);
    }
}
