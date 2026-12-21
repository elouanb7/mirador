//! « File de tâches » of a workspace, as Swift sees it. The work is in
//! `mirador_core::task_queue`; this file crosses the bridge and starts a task the way any
//! request starts, on the user's click only.

use super::chat_tools::{ChatSessionChoice, ChatTarget};
use super::{CoreError, MiradorCore, failed};
use mirador_core::task_queue::QueuedTask;
use serde::{Deserialize, Serialize};

/// A task written ahead for a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct QueuedTaskView {
    pub id: i64,
    pub workspace_id: i64,
    /// The request as it will be handed over.
    pub text: String,
    /// Milliseconds.
    pub created_at: i64,
}

impl From<QueuedTask> for QueuedTaskView {
    fn from(task: QueuedTask) -> Self {
        Self {
            id: task.id,
            workspace_id: task.workspace_id,
            text: task.text,
            created_at: task.created_at,
        }
    }
}

/// The next task of a workspace, beside its session that just finished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct TaskProposalView {
    pub session_id: String,
    pub task: QueuedTaskView,
    /// The tasks after this one.
    pub then: u32,
}

#[uniffi::export]
impl MiradorCore {
    /// Every workspace's queued tasks, each workspace's in order.
    pub fn queued_tasks(&self) -> Result<Vec<QueuedTaskView>, CoreError> {
        let tasks = self.handle.queued_tasks().map_err(failed)?;
        Ok(tasks.into_iter().map(Into::into).collect())
    }

    /// The next task of each workspace whose session just finished (« À relire »).
    pub fn proposed_tasks(&self) -> Result<Vec<TaskProposalView>, CoreError> {
        let proposals = self.handle.proposed_tasks().map_err(failed)?;
        Ok(proposals
            .into_iter()
            .map(|proposal| TaskProposalView {
                session_id: proposal.session_id,
                task: proposal.task.into(),
                then: u32::try_from(proposal.then).unwrap_or(u32::MAX),
            })
            .collect())
    }

    /// « Mettre en file » : after the workspace's other tasks; nothing starts.
    pub fn queue_task(&self, workspace_id: i64, text: String) -> Result<(), CoreError> {
        self.handle
            .queue_task(workspace_id, &text)
            .map(|_| ())
            .map_err(failed)
    }

    pub fn edit_queued_task(&self, id: i64, text: String) -> Result<(), CoreError> {
        self.handle.edit_queued_task(id, &text).map_err(failed)
    }

    /// Moves a task to `index` in its workspace's queue (0 is first).
    pub fn move_queued_task(&self, id: i64, index: u32) -> Result<(), CoreError> {
        self.handle
            .move_queued_task(id, index as usize)
            .map_err(failed)
    }

    pub fn remove_queued_task(&self, id: i64) -> Result<(), CoreError> {
        self.handle.remove_queued_task(id).map_err(failed)
    }

    /// « Lancer » on a queued task: the editor opens with it filled in, as with `launch` (the
    /// user sends it there). It leaves the queue once the editor opened. Waits for the editor:
    /// call it off the main thread.
    pub fn launch_queued_task(&self, id: i64) -> Result<(), CoreError> {
        self.handle
            .launch_queued_task(id, |task| {
                self.keep_files_of(task);
                self.launch(
                    task.workspace_id,
                    task.text.clone(),
                    Some(task.workspace_id),
                    None,
                )
                .map_err(|e| e.to_string())
            })
            .map_err(failed)
    }

    /// « Lancer » on a queued task with « Lancer dans Mirador » chosen: as with
    /// `launch_hosted`, the task is the session's first message. Returns the session id. Call
    /// it off the main thread.
    pub fn launch_queued_task_hosted(&self, id: i64) -> Result<String, CoreError> {
        self.handle
            .launch_queued_task(id, |task| {
                self.keep_files_of(task);
                self.launch_hosted(
                    ChatTarget::Workspace {
                        workspace_id: task.workspace_id,
                    },
                    task.text.clone(),
                    Some(task.workspace_id),
                    ChatSessionChoice::default(),
                )
                .map_err(|e| e.to_string())
            })
            .map_err(failed)
    }
}

impl MiradorCore {
    /// The session just started reads the task's files: their copies stay a week more.
    fn keep_files_of(&self, task: &QueuedTask) {
        let target = ChatTarget::Workspace {
            workspace_id: task.workspace_id,
        };
        if let Some(folder) = self.chat_folder(&target) {
            self.handle.keep_queued_files(&folder);
        }
    }
}
