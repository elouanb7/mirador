//! The agents a session started and what it left running in the background, as Swift sees them.
//! The work is in `mirador_core::session_tasks`; this file only crosses the bridge.
//!
//! Read only: nothing here stops, sends or answers anything.

use super::conversation::{ChatMessageView, chat_message_view};
use super::{CoreError, MiradorCore, failed};
use mirador_core::session_tasks::{AtWork, SessionTask, TaskContent, TaskKind, TaskState};
use mirador_core::util::now_ms;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SessionTaskKind {
    /// Another agent, with its own conversation: its content is messages. The other kinds' is an
    /// output.
    Agent,
    /// A command left running in the background.
    Command,
    /// A command, or an address, watched line by line.
    Monitor,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum SessionTaskState {
    AtWork,
    Done,
    Failed,
    /// By the user, or by the agent that started it.
    Stopped,
    /// The session ended before it: nothing tells how far it went.
    Lost,
}

/// An agent or a background task of a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SessionTaskView {
    /// Stable from one read to the next; what `session_task_content` takes.
    pub id: String,
    pub kind: SessionTaskKind,
    /// What it is for, in the agent's words (« Run the tests »), else the command. One line.
    pub title: String,
    /// « Explore · Opus 5.5 » for an agent, the command's first line for a command. The same as
    /// `title` for a command nobody described.
    pub detail: Option<String>,
    pub state: SessionTaskState,
    /// « En cours », « Terminé », « Échec · code 1 », « Arrêté », « Interrompu ».
    pub state_label: String,
    /// Milliseconds; 0 when nothing tells. For an agent put back to work, its latest start.
    pub started_at: i64,
    /// `None` at work, and when nothing tells.
    pub ended_at: Option<i64>,
    /// « En cours depuis 4 min », « Terminé il y a 12 min, en 3 min »: as of this read.
    pub time_label: String,
    /// « 12 s », « 4 min »: how long it lasted, or has lasted so far.
    pub duration_label: Option<String>,
    /// For an agent: its tokens, as Claude Code counts them for it.
    pub tokens: Option<u64>,
    /// « 380 k tokens ».
    pub tokens_label: Option<String>,
    /// At work only, what it does now: « Lecture · src/main.rs », a monitor's last line.
    pub activity: Option<String>,
    /// The agent that started it, an `id` that may be in the same list; `None`: the session
    /// itself.
    pub parent_id: Option<String>,
    /// « Lancé par Revue du cœur ».
    pub parent_label: Option<String>,
}

/// What a session has at work now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct TasksAtWorkView {
    pub agents: u32,
    pub commands: u32,
    pub monitors: u32,
    pub others: u32,
    pub total: u32,
    /// « 3 agents, 1 commande »; empty when nothing is at work.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct SessionTasksView {
    /// Those at work first, the latest started first; then the ended ones, the latest ended
    /// first, 100 at most.
    pub items: Vec<SessionTaskView>,
    pub at_work: TasksAtWorkView,
    /// « 45 plus anciens », under the list; `None` when every one is in it.
    pub older_label: Option<String>,
}

/// One agent or task, and what it did.
#[derive(Debug, Clone, uniffi::Record)]
pub struct SessionTaskContentView {
    /// As it is now: a panel showing one task needs no other call.
    pub task: SessionTaskView,
    /// The whole command; `None` for an agent.
    pub command: Option<String>,
    /// For an agent: its conversation, oldest first, for the chat's own thread. Its first message
    /// is what it was asked.
    pub messages: Vec<ChatMessageView>,
    /// For the others: the end of what it printed (200 lines, 64 KB at most), plain text without
    /// a terminal's colors; empty when there is none.
    pub output: String,
    /// Said beside the output, or in its place: « Rien d’affiché pour l’instant. », « Seule la
    /// fin de la sortie est affichée. »…
    pub output_note: Option<String>,
}

#[uniffi::export]
impl MiradorCore {
    /// The agents and the background tasks of a session, those at work first. Empty for a tool
    /// that has none. Reads its transcript and its agents' files (whole the first time, then only
    /// what was appended): call it off the main thread, every 2 or 3 s while it is on screen.
    pub fn session_tasks(&self, session_id: String) -> Result<SessionTasksView, CoreError> {
        let tasks = self.handle.session_tasks(&session_id).map_err(failed)?;
        let now = now_ms();
        Ok(SessionTasksView {
            at_work: at_work_view(tasks.at_work),
            older_label: tasks.older_label(),
            items: tasks.items.iter().map(|t| task_view(t, now)).collect(),
        })
    }

    /// One agent or task of the session, by its `id`, and what it did: an agent's last
    /// `message_limit` messages, or the end of what a command printed. Reads files: call it off
    /// the main thread, every 2 or 3 s while it is on screen and at work.
    pub fn session_task_content(
        &self,
        session_id: String,
        task_id: String,
        message_limit: u32,
    ) -> Result<SessionTaskContentView, CoreError> {
        let (task, content) = self
            .handle
            .session_task_content(&session_id, &task_id, message_limit as usize)
            .map_err(failed)?;
        let mut view = SessionTaskContentView {
            task: task_view(&task, now_ms()),
            command: task.command.clone(),
            messages: Vec::new(),
            output: String::new(),
            output_note: None,
        };
        match content {
            TaskContent::Messages(messages) => {
                view.messages = messages.into_iter().map(chat_message_view).collect();
            }
            TaskContent::Output(output) => {
                view.output_note = output.note(task.is_at_work());
                view.output = output.text;
            }
        }
        Ok(view)
    }

    /// What the live sessions have at work, by session id, for a list or a chat's header:
    /// sessions with nothing at work are not in it. From memory, read again every 3 s in the
    /// background: can be called from the main thread. The listener is told when it changes.
    pub fn tasks_at_work(&self) -> HashMap<String, TasksAtWorkView> {
        self.handle
            .tasks_at_work()
            .into_iter()
            .map(|(session_id, count)| (session_id, at_work_view(count)))
            .collect()
    }
}

fn at_work_view(count: AtWork) -> TasksAtWorkView {
    TasksAtWorkView {
        agents: count.agents,
        commands: count.commands,
        monitors: count.monitors,
        others: count.others,
        total: count.total(),
        label: count.label(),
    }
}

fn task_view(task: &SessionTask, now: i64) -> SessionTaskView {
    SessionTaskView {
        id: task.id.clone(),
        kind: match task.kind {
            TaskKind::Agent => SessionTaskKind::Agent,
            TaskKind::Command => SessionTaskKind::Command,
            TaskKind::Monitor => SessionTaskKind::Monitor,
            TaskKind::Other => SessionTaskKind::Other,
        },
        title: task.title.clone(),
        detail: task.detail.clone(),
        state: match task.state {
            TaskState::AtWork => SessionTaskState::AtWork,
            TaskState::Done => SessionTaskState::Done,
            TaskState::Failed => SessionTaskState::Failed,
            TaskState::Stopped => SessionTaskState::Stopped,
            TaskState::Lost => SessionTaskState::Lost,
        },
        state_label: task.state_label(),
        started_at: task.started_at,
        ended_at: task.ended_at,
        time_label: task.time_label(now),
        duration_label: task.duration_label(now),
        tokens: task.tokens,
        tokens_label: task.tokens_label(),
        activity: task.activity.clone(),
        parent_id: task.parent_id.clone(),
        parent_label: task.parent_label(),
    }
}
