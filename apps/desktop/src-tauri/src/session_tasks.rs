//! « Agents et tâches » : the agents a session started and what it left running in the background,
//! as JSON for the chat's side panel. The core reads and words them (`ffi::SessionTaskView`); this
//! module only lays an agent's messages out as the thread takes them.
//!
//! Read only: nothing here stops, sends or answers anything.

use crate::chat::{ChatMessageView, message_view};
use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use serde::Serialize;
use std::collections::HashMap;
use tauri::State;

/// One agent or task, and what it did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskContentView {
    pub task: ffi::SessionTaskView,
    /// The whole command; `None` for an agent.
    pub command: Option<String>,
    /// For an agent: its conversation, oldest first.
    pub messages: Vec<ChatMessageView>,
    /// For the others: the end of what it printed, in plain text.
    pub output: String,
    /// Said beside the output, or in its place.
    pub output_note: Option<String>,
}

/// The agents and the background tasks of a session, those at work first.
#[tauri::command]
pub async fn chat_tasks(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<ffi::SessionTasksView> {
    off_main(&mirador, move |core| core.session_tasks(session_id)).await
}

/// One of them: an agent's last `limit` messages, or the end of what a command printed.
#[tauri::command]
pub async fn chat_task_content(
    mirador: State<'_, Mirador>,
    session_id: String,
    task_id: String,
    limit: u32,
) -> CommandResult<TaskContentView> {
    off_main(&mirador, move |core| {
        let now = ffi::current_time_ms();
        let content = core.session_task_content(session_id, task_id, limit)?;
        Ok(TaskContentView {
            task: content.task,
            command: content.command,
            messages: content
                .messages
                .into_iter()
                .map(|m| message_view!(m, now))
                .collect(),
            output: content.output,
            output_note: content.output_note,
        })
    })
    .await
}

/// What the live sessions have at work, by session id; those with nothing are left out.
#[tauri::command]
pub async fn chat_tasks_at_work(
    mirador: State<'_, Mirador>,
) -> CommandResult<HashMap<String, ffi::TasksAtWorkView>> {
    off_main(&mirador, move |core| Ok(core.tasks_at_work())).await
}
