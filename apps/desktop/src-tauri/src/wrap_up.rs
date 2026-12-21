//! « Suivi », the queue of tasks and the alerts: the commands cross to the bridge's calls
//! (`ffi/src/wrap_up.rs`, `task_queue.rs`, `alerts.rs`), whose views go to the interface as they
//! are. A task of the queue leaves on a click only.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use tauri::State;

// « Suivi »

/// « À valider » of every project not hidden, the file last written first. Reads the core's base
/// and the files that changed: quick.
#[tauri::command]
pub async fn validations(
    mirador: State<'_, Mirador>,
) -> CommandResult<Vec<ffi::ValidationGroupView>> {
    off_main(&mirador, |core| core.validations()).await
}

/// Ticks or unticks an item: Mirador alone remembers it, the `STATUS.md` is not written.
#[tauri::command]
pub async fn set_validated(
    mirador: State<'_, Mirador>,
    folder: String,
    text: String,
    validated: bool,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.set_validated(folder, text, validated)
    })
    .await
}

/// « Répondre » : the start of a message about an item, for the user to finish and send.
#[tauri::command]
pub fn validation_reply_draft(text: String) -> String {
    ffi::validation_reply_draft(text)
}

/// « Non publié ». Runs git in every project.
#[tauri::command]
pub async fn work_left(mirador: State<'_, Mirador>) -> CommandResult<Vec<ffi::WorkLeftView>> {
    off_main(&mirador, |core| core.work_left()).await
}

/// The user's open pull requests. Asks GitHub through the user's `gh`.
#[tauri::command]
pub async fn pull_requests(mirador: State<'_, Mirador>) -> CommandResult<ffi::PullRequestsView> {
    off_main(&mirador, |core| core.pull_requests()).await
}

/// « Fusionner », once the user answered yes to `merge.question`: GitHub refuses it if anything
/// was pushed since `merge` was shown.
#[tauri::command]
pub async fn merge_pull_request(
    mirador: State<'_, Mirador>,
    merge: ffi::MergeView,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.merge_pull_request(merge)).await
}

/// « Supprimer la copie » of a merged pull request; what was done, in a sentence.
#[tauri::command]
pub async fn remove_merged_copy(
    mirador: State<'_, Mirador>,
    folder: String,
) -> CommandResult<String> {
    off_main(&mirador, move |core| core.remove_merged_copy(folder)).await
}

// The queue of tasks

/// Every workspace's tasks, each workspace's in order.
#[tauri::command]
pub async fn queued_tasks(mirador: State<'_, Mirador>) -> CommandResult<Vec<ffi::QueuedTaskView>> {
    off_main(&mirador, |core| core.queued_tasks()).await
}

/// The next task of each workspace whose session just finished.
#[tauri::command]
pub async fn proposed_tasks(
    mirador: State<'_, Mirador>,
) -> CommandResult<Vec<ffi::TaskProposalView>> {
    off_main(&mirador, |core| core.proposed_tasks()).await
}

/// « Mettre en file » : after the workspace's other tasks; nothing starts.
#[tauri::command]
pub async fn queue_task(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    text: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.queue_task(workspace_id, text)).await
}

#[tauri::command]
pub async fn edit_queued_task(
    mirador: State<'_, Mirador>,
    id: i64,
    text: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.edit_queued_task(id, text)).await
}

/// To `index` in its workspace's queue (0 is first).
#[tauri::command]
pub async fn move_queued_task(
    mirador: State<'_, Mirador>,
    id: i64,
    index: u32,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.move_queued_task(id, index)).await
}

#[tauri::command]
pub async fn remove_queued_task(mirador: State<'_, Mirador>, id: i64) -> CommandResult<()> {
    off_main(&mirador, move |core| core.remove_queued_task(id)).await
}

/// « Lancer », on the user's click: a session starts in Mirador with the task as its first message
/// (its id comes back), or, while « Sessions sans éditeur » is off, the editor opens with the task
/// filled in for the user to send (`None`). Then it leaves the queue; it stays if that failed.
#[tauri::command]
pub async fn launch_queued_task(
    mirador: State<'_, Mirador>,
    id: i64,
) -> CommandResult<Option<String>> {
    off_main(&mirador, move |core| {
        if core.settings()?.hosted_sessions {
            core.launch_queued_task_hosted(id).map(Some)
        } else {
            core.launch_queued_task(id).map(|()| None)
        }
    })
    .await
}

// The alerts

/// What stands out now, the sessions' first, without what was dismissed. Quick.
#[tauri::command]
pub async fn alerts(mirador: State<'_, Mirador>) -> CommandResult<Vec<ffi::AlertView>> {
    off_main(&mirador, |core| core.alerts()).await
}

/// « Ignorer » : this alert no longer shows, even if it goes on.
#[tauri::command]
pub async fn dismiss_alert(
    mirador: State<'_, Mirador>,
    alert: ffi::AlertView,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.dismiss_alert(alert)).await
}

// « Créer une issue » from an item or an alert

/// Whether issues can be written: a Linear key is saved. What the core holds: no network.
#[tauri::command]
pub async fn wrapup_writes_issues(mirador: State<'_, Mirador>) -> CommandResult<bool> {
    off_main(&mirador, |core| Ok(!core.linear_connections().is_empty())).await
}

#[tauri::command]
pub fn linear_draft_from_validation(text: String, project: String) -> ffi::LinearIssueDraft {
    ffi::linear_draft_from_validation(text, project)
}

#[tauri::command]
pub fn linear_draft_from_alert(sentence: String, session: String) -> ffi::LinearIssueDraft {
    ffi::linear_draft_from_alert(sentence, session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde_json::{Value, json};

    /// The names `src/wrapup/types.ts` reads: a field renamed in the bridge fails here.
    fn same(view: impl Serialize, expected: Value) {
        assert_eq!(serde_json::to_value(view).unwrap(), expected);
    }

    #[test]
    fn the_validations_in_json() {
        same(
            ffi::ValidationGroupView {
                workspace_id: 3,
                title: "Atelier · portail".into(),
                folder: "/w/portail".into(),
                folder_label: "~/portail".into(),
                updated_at: Some(1_000),
                items: vec![ffi::ValidationItemView {
                    text: "Le menu".into(),
                    is_validated: true,
                }],
                left_count: 2,
                reply_session_id: Some("s1".into()),
            },
            json!({
                "workspaceId": 3,
                "title": "Atelier · portail",
                "folder": "/w/portail",
                "folderLabel": "~/portail",
                "updatedAt": 1_000,
                "items": [{"text": "Le menu", "isValidated": true}],
                "leftCount": 2,
                "replySessionId": "s1",
            }),
        );
    }

    #[test]
    fn the_work_left_in_json() {
        same(
            ffi::WorkLeftView {
                workspace_id: 3,
                title: "portail".into(),
                folder_label: "~/portail".into(),
                lines: vec![ffi::WorkLineView {
                    branch: "essai".into(),
                    detail: "2 fichiers modifiés".into(),
                    worktree_label: Some("~/copies/essai".into()),
                    at: Some(900),
                }],
                at: Some(1_000),
            },
            json!({
                "workspaceId": 3,
                "title": "portail",
                "folderLabel": "~/portail",
                "lines": [{
                    "branch": "essai",
                    "detail": "2 fichiers modifiés",
                    "worktreeLabel": "~/copies/essai",
                    "at": 900,
                }],
                "at": 1_000,
            }),
        );
    }

    #[test]
    fn the_pull_requests_in_json() {
        let merge = json!({
            "repository": "exemple/portail",
            "number": 12,
            "head": "abc",
            "method": "squash",
            "question": "Fusionner ?",
            "detail": "Dans main.",
        });
        same(
            ffi::PullRequestsView {
                is_available: true,
                items: vec![ffi::PullRequestView {
                    workspace_id: 3,
                    project: "portail".into(),
                    number: 12,
                    title: "La recherche".into(),
                    url: "https://github.com/exemple/portail/pull/12".into(),
                    state_label: "Approuvée".into(),
                    is_blocked: false,
                    at: Some(1_000),
                    // Handed back by « Fusionner » as it was given.
                    merge: Some(serde_json::from_value(merge.clone()).unwrap()),
                    copy_folder: Some("/copies/recherche".into()),
                }],
            },
            json!({
                "isAvailable": true,
                "items": [{
                    "workspaceId": 3,
                    "project": "portail",
                    "number": 12,
                    "title": "La recherche",
                    "url": "https://github.com/exemple/portail/pull/12",
                    "stateLabel": "Approuvée",
                    "isBlocked": false,
                    "at": 1_000,
                    "merge": merge,
                    "copyFolder": "/copies/recherche",
                }],
            }),
        );
        let method = ffi::MergeMethodKind::Rebase;
        assert_eq!(serde_json::to_value(method).unwrap(), "rebase");
    }

    #[test]
    fn a_proposed_task_in_json() {
        same(
            ffi::TaskProposalView {
                session_id: "s1".into(),
                task: ffi::QueuedTaskView {
                    id: 7,
                    workspace_id: 3,
                    text: "Trier par date".into(),
                    created_at: 1_000,
                },
                then: 2,
            },
            json!({
                "sessionId": "s1",
                "task": {"id": 7, "workspaceId": 3, "text": "Trier par date", "createdAt": 1_000},
                "then": 2,
            }),
        );
    }

    #[test]
    fn an_alert_crosses_both_ways() {
        let alert = json!({
            "sessionId": "s1",
            "kind": "repeated_failure",
            "since": 1_000,
            "sentence": "La commande « make » a échoué 3 fois de suite.",
        });
        let view: ffi::AlertView = serde_json::from_value(alert.clone()).unwrap();
        same(view, alert);
        same(
            ffi::LinearIssueDraft {
                title: "Le menu".into(),
                description: "À valider".into(),
            },
            json!({"title": "Le menu", "description": "À valider"}),
        );
    }
}
