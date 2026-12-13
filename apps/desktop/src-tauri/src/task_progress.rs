//! « En cours » of the `STATUS.md` files, as JSON for the web interface: the task Claude works
//! on, its steps and how far it is, and each folder's file on a workspace's page. The core reads
//! and words them (`mirador_ffi::TaskProgressView`, `FolderStatusView`); this module only lays
//! them out for TypeScript, and answers the chat's « which tasks for this session ».

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use crate::views::ProjectStatusView;
use mirador_ffi as ffi;
use serde::Serialize;
use tauri::State;

/// « ## En cours : Renommer les sessions » and its checklist.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProgressView {
    /// « Renommer les sessions »; empty when the heading names no task.
    pub title: String,
    pub steps: Vec<TaskStepView>,
    pub done_count: u32,
    pub total_count: u32,
    /// « 3/7 ».
    pub progress_label: String,
    /// « Renommer les sessions · 3 étapes faites sur 7 »: the help and the screen reader.
    pub summary_label: String,
    /// The session known to write this section; `None` when none is (by hand, `sed`, before
    /// Mirador).
    pub session_id: Option<String>,
    /// That session's name, as the lists show it; `None` without one.
    pub session_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStepView {
    pub text: String,
    pub done: bool,
    /// The first step not ticked: the one under way.
    pub current: bool,
}

/// The `STATUS.md` of one folder of a workspace.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderStatusView {
    /// « portail »: the block's title.
    pub name: String,
    /// `~/Code/atelier/portail`.
    pub folder: String,
    pub status: ProjectStatusView,
    /// « 2 à valider · 1 bloquant » on the folded block; empty when nothing asks for the user.
    pub counts_label: String,
    /// « 2 tâches en cours » when the file has several « En cours » sections.
    pub tasks_label: Option<String>,
}

pub fn task(view: ffi::TaskProgressView) -> TaskProgressView {
    let current = view.steps.iter().position(|step| !step.done);
    TaskProgressView {
        steps: view
            .steps
            .into_iter()
            .enumerate()
            .map(|(index, step)| TaskStepView {
                text: step.text,
                done: step.done,
                current: Some(index) == current,
            })
            .collect(),
        title: view.title,
        done_count: view.done_count,
        total_count: view.total_count,
        progress_label: view.progress_label,
        summary_label: view.summary_label,
        session_id: view.session_id,
        session_name: view.session_name,
    }
}

pub fn project_status(status: ffi::ProjectStatusView, now: i64) -> ProjectStatusView {
    ProjectStatusView {
        updated_label: status.updated_at.map(|at| ffi::time_ago(now, at)),
        done: status.done,
        to_validate: status.to_validate,
        next: status.next,
        blockers: status.blockers,
        updated_at: status.updated_at,
        tasks: status.tasks.into_iter().map(task).collect(),
    }
}

pub fn folder_status(view: ffi::FolderStatusView, now: i64) -> FolderStatusView {
    FolderStatusView {
        name: view.name,
        folder: view.folder,
        status: project_status(view.status, now),
        counts_label: view.counts_label,
        tasks_label: view.tasks_label,
    }
}

/// The tasks the chat's header shows for session `session_id` of `workspace_id`, working in
/// `folder`: the sections it writes, else the only one nobody is known to write (the core
/// chooses). Only tasks with steps.
#[tauri::command]
pub async fn session_tasks(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    session_id: String,
    folder: String,
) -> CommandResult<Vec<TaskProgressView>> {
    off_main(&mirador, move |core| {
        let workspace = core
            .workspaces()?
            .into_iter()
            .find(|w| w.id == workspace_id);
        Ok(workspace
            .map(|w| ffi::tasks_for_session(w, session_id, folder))
            .unwrap_or_default()
            .into_iter()
            .map(task)
            .collect())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(text: &str, done: bool) -> ffi::TaskStepView {
        ffi::TaskStepView {
            text: text.into(),
            done,
        }
    }

    #[test]
    fn marks_the_step_under_way() {
        let view = task(ffi::TaskProgressView {
            title: "Jauge".into(),
            steps: vec![step("Cœur", true), step("FFI", false), step("App", false)],
            done_count: 1,
            total_count: 3,
            progress_label: "1/3".into(),
            summary_label: "Jauge · 1 étape faite sur 3".into(),
            session_id: Some("s1".into()),
            session_name: Some("Jauge d'avancement".into()),
        });
        let current: Vec<bool> = view.steps.iter().map(|s| s.current).collect();
        assert_eq!(current, [false, true, false]);
        assert_eq!(view.progress_label, "1/3");
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["doneCount"], 1);
        assert_eq!(json["steps"][1]["current"], true);
        assert_eq!(json["sessionId"], "s1");
        assert_eq!(json["sessionName"], "Jauge d'avancement");
    }

    #[test]
    fn every_step_done_has_none_under_way() {
        let view = task(ffi::TaskProgressView {
            title: String::new(),
            steps: vec![step("Cœur", true)],
            done_count: 1,
            total_count: 1,
            progress_label: "1/1".into(),
            summary_label: "1 étape faite sur 1".into(),
            session_id: None,
            session_name: None,
        });
        assert!(view.steps.iter().all(|s| !s.current));
    }
}
