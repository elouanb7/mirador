//! The blocking screens of the hosted sessions in the queue of what waits for the user: the
//! notch, the window and the counts take them as they take the requests, by time of arrival.
//!
//! - A screen joins the queue once shown for [`super::REVEAL_DELAY`], as a request does: a
//!   redraw that flashes it by, or a permission whose hook is on its way, never shows.
//! - A permission prompt the hooks hold (a request of the same session still pending, in its
//!   reveal delay or not) is left out: its card is the hook's. Once the user answered that
//!   card, the server marks the prompt answered ([`super::HostedSessions::hook_answered`]);
//!   once the hook gave up (its wait ran out), the prompt shows, answered on its own card.
//! - Its session is « En attente », and a notice of that session (the `Notification` hook,
//!   « Claude needs your permission ») is left out: the screen says the same, with its buttons.
//!
//! Nothing here answers: a screen's key goes only on the user's click
//! ([`super::HostedSessions::answer_dialog`]).

use super::screen::{DialogKind, ShownDialog};
use crate::engine::REVEAL_DELAY_MS;
use crate::model::{RequestKind, SessionState, Snapshot, TerminalDialog};
use std::cmp::Reverse;
use std::collections::HashSet;

/// A running hosted session stopped on a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocked {
    pub session_id: String,
    pub dialog: ShownDialog,
    /// A permission prompt's own lines (the tool, the command); empty otherwise.
    pub prompt: Vec<String>,
}

/// A permission prompt whose hook still waits (`hook_waits`): answered on the hook's card, not
/// shown twice.
pub fn held_by_hook(dialog: &ShownDialog, hook_waits: bool) -> bool {
    dialog.kind == DialogKind::Permission && hook_waits
}

/// The screens that join the queue at `now`, most recent first (the requests' order).
/// `hook_waits(session_id)`: a request of that session still waits on its hook.
pub fn listed(
    blocked: Vec<Blocked>,
    now: i64,
    hook_waits: impl Fn(&str) -> bool,
) -> Vec<TerminalDialog> {
    let mut listed: Vec<TerminalDialog> = blocked
        .into_iter()
        .filter(|b| now - b.dialog.since >= REVEAL_DELAY_MS)
        .filter(|b| !held_by_hook(&b.dialog, hook_waits(&b.session_id)))
        .map(|b| TerminalDialog {
            id: b.dialog.id,
            session_id: b.session_id,
            kind: b.dialog.kind,
            since: b.dialog.since,
            prompt: b.prompt,
        })
        .collect();
    listed.sort_by_key(|d| (Reverse(d.since), Reverse(d.id)));
    listed
}

/// Puts the listed screens in the snapshot: their sessions « En attente », their notices out.
pub fn apply(snapshot: &mut Snapshot, dialogs: Vec<TerminalDialog>) {
    let blocked: HashSet<String> = dialogs.iter().map(|d| d.session_id.clone()).collect();
    snapshot
        .pending
        .retain(|r| !(r.kind == RequestKind::Notice && blocked.contains(&r.session_id)));
    for session in &mut snapshot.sessions {
        if blocked.contains(&session.session_id) {
            session.state = SessionState::Waiting;
        }
    }
    snapshot.terminal_dialogs = dialogs;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Request, RequestStatus, Session};
    use std::path::PathBuf;

    fn blocked(session_id: &str, kind: DialogKind, id: u64, since: i64) -> Blocked {
        Blocked {
            session_id: session_id.to_string(),
            dialog: ShownDialog { kind, id, since },
            prompt: Vec::new(),
        }
    }

    fn session(id: &str, state: SessionState) -> Session {
        Session {
            session_id: id.to_string(),
            workspace_id: Some(1),
            title: None,
            state,
            cwd: PathBuf::from("/code/portail"),
            transcript_path: None,
            entrypoint: Some("cli".into()),
            started_at: 0,
            last_activity_at: 0,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    fn request(id: i64, session_id: &str, kind: RequestKind, at: i64) -> Request {
        Request {
            id,
            session_id: session_id.to_string(),
            agent_id: None,
            kind,
            tool_name: None,
            tool_input: serde_json::Value::Null,
            suggestions: Vec::new(),
            text: "Claude needs your permission".into(),
            received_at: at,
            status: RequestStatus::Pending,
            answer: None,
            answered_at: None,
            channel: None,
            in_editor: false,
        }
    }

    #[test]
    fn a_screen_joins_the_queue_after_its_reveal_delay() {
        let shown = vec![blocked("a", DialogKind::FolderTrust, 7, 10_000)];
        assert!(listed(shown.clone(), 10_000 + REVEAL_DELAY_MS - 1, |_| false).is_empty());
        let queue = listed(shown, 10_000 + REVEAL_DELAY_MS, |_| false);
        assert_eq!(queue.len(), 1);
        assert_eq!(
            (queue[0].id, queue[0].session_id.as_str(), queue[0].since),
            (7, "a", 10_000)
        );
    }

    #[test]
    fn a_permission_the_hooks_hold_is_left_out() {
        let shown = vec![
            blocked("hooked", DialogKind::Permission, 1, 0),
            blocked("timed-out", DialogKind::Permission, 2, 0),
            blocked("trust", DialogKind::FolderTrust, 3, 0),
        ];
        let queue = listed(shown, 60_000, |id| id != "timed-out");
        let ids: Vec<u64> = queue.iter().map(|d| d.id).collect();
        // The trust prompt has no hook: a pending request does not hide it.
        assert_eq!(ids, [3, 2]);
        assert!(held_by_hook(
            &ShownDialog {
                kind: DialogKind::Permission,
                id: 1,
                since: 0
            },
            true
        ));
    }

    #[test]
    fn the_queue_goes_most_recent_first() {
        let shown = vec![
            blocked("a", DialogKind::Continue, 1, 1_000),
            blocked("b", DialogKind::FolderTrust, 2, 5_000),
            blocked("c", DialogKind::Theme, 3, 3_000),
        ];
        let order: Vec<String> = listed(shown, 60_000, |_| false)
            .into_iter()
            .map(|d| d.session_id)
            .collect();
        assert_eq!(order, ["b", "c", "a"]);
    }

    #[test]
    fn its_session_waits_and_its_notice_steps_aside() {
        let mut snapshot = Snapshot {
            sessions: vec![
                session("hosted", SessionState::Running),
                session("other", SessionState::Running),
            ],
            pending: vec![
                request(1, "hosted", RequestKind::Notice, 2_000),
                request(2, "other", RequestKind::Notice, 2_000),
                request(3, "hosted", RequestKind::Question, 1_000),
            ],
            ..Snapshot::default()
        };
        let queue = listed(
            vec![blocked("hosted", DialogKind::Permission, 9, 0)],
            60_000,
            |_| false,
        );
        apply(&mut snapshot, queue);
        assert_eq!(snapshot.sessions[0].state, SessionState::Waiting);
        assert_eq!(snapshot.sessions[1].state, SessionState::Running);
        let left: Vec<i64> = snapshot.pending.iter().map(|r| r.id).collect();
        assert_eq!(left, [2, 3], "only the blocked session's notice goes");
        assert_eq!(snapshot.terminal_dialogs.len(), 1);
        assert_eq!(snapshot.waiting_count(), 3);
        assert!(snapshot.waits("hosted"));
    }
}
