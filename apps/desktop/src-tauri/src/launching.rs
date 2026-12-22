//! A new task from the chat's field: where « Lancer » starts it (Mirador, or one of the editors),
//! with which permission mode, and in an isolated copy of its project. These commands cross to
//! `mirador-ffi`'s calls, the Mac's own; each follows a click or ↩ of the user's.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use crate::views;
use mirador_ffi as ffi;
use tauri::State;

/// The editors « Lancer »'s menu offers after « Mirador »: the project's first, or the one of
/// Réglages without a project.
#[tauri::command]
pub async fn launch_editors(
    mirador: State<'_, Mirador>,
    workspace_id: Option<i64>,
) -> CommandResult<Vec<views::EditorView>> {
    off_main(&mirador, move |core| {
        let editors = core.launch_editors(workspace_id);
        Ok(editors.into_iter().map(views::editor).collect())
    })
    .await
}

/// « Autorisations » : Claude Code's own setting first, then its modes, each with what it means.
#[tauri::command]
pub async fn permission_modes(
    mirador: State<'_, Mirador>,
) -> CommandResult<Vec<ffi::PermissionModeOption>> {
    off_main(&mirador, |_| Ok(ffi::permission_mode_options())).await
}

/// What « Accès complet » means for a new task, in a copy or in the project itself.
#[tauri::command]
pub fn full_access_notice(in_copy: bool) -> String {
    ffi::full_access_notice(in_copy)
}

// MARK: An isolated copy

/// The project's repositories where a copy can be made; none without git.
#[tauri::command]
pub async fn copy_sources(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
) -> CommandResult<Vec<ffi::CopySourceView>> {
    off_main(&mirador, move |core| core.copy_sources(workspace_id)).await
}

/// Why a new task of this project starts in a copy unless the user says otherwise.
#[tauri::command]
pub async fn copy_by_default(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    mode: Option<ffi::PermissionModeKind>,
) -> CommandResult<Option<String>> {
    off_main(&mirador, move |core| {
        Ok(core.copy_by_default(workspace_id, mode))
    })
    .await
}

/// What the settings of a repository ask of its copies.
#[tauri::command]
pub async fn copy_settings(
    mirador: State<'_, Mirador>,
    repository: String,
) -> CommandResult<ffi::CopySettingsView> {
    off_main(&mirador, move |core| Ok(core.copy_settings(repository))).await
}

/// « Réglage du projet » or « Réglage personnel » : made when missing, opened in the editor.
#[tauri::command]
pub async fn open_copy_settings(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    repository: String,
    personal: bool,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.open_copy_settings(workspace_id, repository, personal)
    })
    .await
}

/// The commands a file of the repository asks its copies to run, while the user has not confirmed
/// them as they are. One of the two: the `repository` of a copy to make, the `folder` of one to
/// prepare again.
#[tauri::command]
pub async fn copy_commands_to_confirm(
    mirador: State<'_, Mirador>,
    repository: Option<String>,
    folder: Option<String>,
) -> CommandResult<Option<ffi::CopyCommandsView>> {
    off_main(&mirador, move |core| {
        Ok(match (repository, folder) {
            (Some(repository), _) => core.copy_commands_to_confirm(repository),
            (None, Some(folder)) => core.copy_commands_to_confirm_for_copy(folder),
            (None, None) => None,
        })
    })
    .await
}

/// « Lancer les commandes » : the ones the user read, remembered for the repository.
#[tauri::command]
pub async fn confirm_copy_commands(
    mirador: State<'_, Mirador>,
    commands: ffi::CopyCommandsView,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.confirm_copy_commands(commands.repository, commands.setup, commands.teardown)
    })
    .await
}

/// « Lancer » in a copy, first half: the copy, its request, its preparation started.
#[tauri::command]
pub async fn make_copy_for_task(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    copy: ffi::CopyChoice,
    task: ffi::CopyTask,
    suggested_id: Option<i64>,
    place: ffi::CopyPlace,
) -> CommandResult<ffi::CopyForTask> {
    off_main(&mirador, move |core| {
        core.make_copy_for_task(workspace_id, copy, task, suggested_id, place)
    })
    .await
}

/// Second half, in the editor: once the copy is ready (unless not `wait`), its window opens, then
/// takes the request; the user sends it there.
#[tauri::command]
pub async fn launch_in_copy(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    made: ffi::CopyForTask,
    editor_id: Option<String>,
    wait: bool,
) -> CommandResult<ffi::CopyLaunch> {
    off_main(&mirador, move |core| {
        core.launch_in_copy_and_fill(workspace_id, made.folder, made.request, editor_id, wait)
    })
    .await
}

/// Second half, in Mirador: once the copy is ready (unless not `wait`), the new session's id.
#[tauri::command]
pub async fn launch_hosted_in_copy(
    mirador: State<'_, Mirador>,
    made: ffi::CopyForTask,
    choice: ffi::ChatSessionChoice,
    wait: bool,
) -> CommandResult<String> {
    off_main(&mirador, move |core| {
        core.launch_hosted_in_copy(made.folder, made.request, choice, wait)
    })
    .await
}

/// Where a copy's preparation stands: the command running, what it said last.
#[tauri::command]
pub async fn copy_preparation(
    mirador: State<'_, Mirador>,
    folder: String,
) -> CommandResult<ffi::CopyPreparationView> {
    off_main(&mirador, move |core| Ok(core.copy_preparation(folder))).await
}

/// « Préparer à nouveau » : the files, then the project's commands, as they are now.
#[tauri::command]
pub async fn prepare_copy_again(mirador: State<'_, Mirador>, folder: String) -> CommandResult<()> {
    off_main(&mirador, move |core| core.prepare_copy_again(folder)).await
}

/// « Annuler » while a copy made for a task is prepared, « Supprimer la copie » after: taken back,
/// unless work would be lost.
#[tauri::command]
pub async fn discard_copy(mirador: State<'_, Mirador>, folder: String) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.discard_copy(folder);
        Ok(())
    })
    .await
}

/// « Journal » : what the copy's commands said, in the workspace's editor.
#[tauri::command]
pub async fn open_copy_log(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    folder: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.open_copy_log(workspace_id, folder)
    })
    .await
}

// MARK: The copies of a workspace

/// The copies of a workspace's repositories, the newest first.
#[tauri::command]
pub async fn workspace_copies(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
) -> CommandResult<Vec<ffi::CopyView>> {
    off_main(&mirador, move |core| core.workspace_copies(workspace_id)).await
}

#[tauri::command]
pub async fn open_copy(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    folder: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.open_copy(workspace_id, folder)).await
}

/// « Intégrer » : the copy's commits go to its starting branch. What was done, in a sentence.
#[tauri::command]
pub async fn integrate_copy(mirador: State<'_, Mirador>, folder: String) -> CommandResult<String> {
    off_main(&mirador, move |core| core.integrate_copy(folder)).await
}

/// « Supprimer » : `accepted` is the loss the user read and confirmed, `None` when nothing would
/// be lost; `skip_teardown`, « Supprimer sans le script de fin », after it failed.
#[tauri::command]
pub async fn remove_copy(
    mirador: State<'_, Mirador>,
    folder: String,
    accepted: Option<ffi::CopyLossView>,
    skip_teardown: bool,
) -> CommandResult<String> {
    off_main(&mirador, move |core| {
        core.remove_copy(folder, accepted, skip_teardown)
    })
    .await
}

// MARK: A task about a Linear issue

/// Before the editor opens with an issue's request: the next session of this workspace is the
/// issue's.
#[tauri::command]
pub async fn expect_linear_session(
    mirador: State<'_, Mirador>,
    issue_id: String,
    workspace_id: i64,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.expect_linear_session(issue_id, workspace_id)
    })
    .await
}

/// The editor did not open after `expect_linear_session`.
#[tauri::command]
pub async fn forget_linear_launch(
    mirador: State<'_, Mirador>,
    issue_id: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.forget_linear_launch(issue_id);
        Ok(())
    })
    .await
}

/// An issue was launched: in `session_id` when Mirador runs it, in the editor otherwise. What
/// became of its state in Linear, in a sentence; `None` when nothing changed.
#[tauri::command]
pub async fn linear_launched(
    mirador: State<'_, Mirador>,
    issue_id: String,
    workspace_id: Option<i64>,
    session_id: Option<String>,
) -> CommandResult<Option<String>> {
    off_main(&mirador, move |core| {
        core.linear_launched(issue_id, workspace_id, session_id)
    })
    .await
}

/// Whether Claude Code can read the issue itself, and the command that adds what it lacks.
#[tauri::command]
pub async fn linear_agent_tools(
    mirador: State<'_, Mirador>,
) -> CommandResult<ffi::LinearAgentTools> {
    off_main(&mirador, |_| Ok(ffi::linear_agent_tools())).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The names `src/chat/launch/types.ts` reads and sends.
    #[test]
    fn a_copy_crosses_both_ways() {
        let place: ffi::CopyPlace =
            serde_json::from_value(json!({"kind": "editor", "editorId": "cursor"})).unwrap();
        assert_eq!(
            place,
            ffi::CopyPlace::Editor {
                editor_id: Some("cursor".into())
            }
        );
        let place: ffi::CopyPlace = serde_json::from_value(json!({"kind": "mirador"})).unwrap();
        assert_eq!(place, ffi::CopyPlace::Mirador);

        let task: ffi::CopyTask = serde_json::from_value(json!({
            "text": "Corrige", "mentions": ["src/a.ts"], "attachments": [], "issueId": null,
        }))
        .unwrap();
        assert_eq!(task.mentions, ["src/a.ts"]);

        let choice: ffi::ChatSessionChoice = serde_json::from_value(json!({
            "model": "opus", "effort": null, "ultracode": true, "permissionMode": "fullAccess",
        }))
        .unwrap();
        assert_eq!(
            choice.permission_mode,
            Some(ffi::PermissionModeKind::FullAccess)
        );

        let made = ffi::CopyForTask {
            folder: "/c".into(),
            folder_label: "~/c".into(),
            request: "Corrige".into(),
            runs_commands: true,
        };
        assert_eq!(
            serde_json::to_value(&made).unwrap(),
            json!({"folder": "/c", "folderLabel": "~/c", "request": "Corrige", "runsCommands": true})
        );
    }
}
