//! What Claude Code tells the agent about the work it left running, in a `<task-notification>`:
//! the end of a background command, of a subagent or of a monitor, and a monitor's events.
//!
//! ```text
//! <task-notification>
//! <task-id>b1x2y3z4w</task-id>
//! <tool-use-id>toolu_…</tool-use-id>
//! <output-file>…/tasks/b1x2y3z4w.output</output-file>
//! <status>completed</status>
//! <summary>Background command "Run the tests" completed (exit code 0)</summary>
//! </task-notification>
//! ```
//!
//! The same note is written on several lines: when it is queued (`queue-operation`), then when
//! the agent gets it (an `attachment` during its turn, a `user` line after it).

use super::Line;
use serde_json::Value;
use std::hash::{DefaultHasher, Hash, Hasher};

const OPEN: &str = "<task-notification>";
const CLOSE: &str = "</task-notification>";

/// One `<task-notification>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskNote {
    /// The tasks it is about: one, or several that a previous process left unfinished.
    pub task_ids: Vec<String>,
    /// The call that started the task.
    pub tool_use_id: Option<String>,
    /// `completed`, `failed`, `killed`, `stopped`; `None` for a monitor's event.
    pub status: Option<String>,
    /// `Background command "…" completed (exit code 0)`, `Agent "…" finished`…
    pub summary: String,
    /// What a monitor saw.
    pub event: Option<String>,
    /// The same for every copy of the note.
    pub fingerprint: u64,
}

impl TaskNote {
    fn parse(note: &str) -> Option<Self> {
        // Claude Code's own fields come first: what follows the summary may quote anything.
        let (head, rest) = note.split_once("<summary>")?;
        let (summary, rest) = rest.split_once("</summary>")?;
        let mut hasher = DefaultHasher::new();
        note.trim().hash(&mut hasher);
        Some(Self {
            task_ids: fields(head, "task-id").map(str::to_string).collect(),
            tool_use_id: fields(head, "tool-use-id").next().map(str::to_string),
            status: fields(head, "status").next().map(str::to_string),
            summary: summary.trim().to_string(),
            event: fields(rest, "event").next().map(str::to_string),
            fingerprint: hasher.finish(),
        })
    }

    /// What the summary says of the end, after the task's own name, which may hold anything.
    pub fn outcome(&self) -> &str {
        self.summary
            .rsplit('"')
            .next()
            .unwrap_or(&self.summary)
            .trim()
    }

    /// The task's name in the summary.
    pub fn name(&self) -> Option<&str> {
        let (_, rest) = self.summary.split_once('"')?;
        let (name, _) = rest.rsplit_once('"')?;
        Some(name.trim()).filter(|name| !name.is_empty())
    }

    /// A command's exit code; `None` when it is not told, or is no error (« exit code 1: No
    /// matches found »).
    pub fn exit_code(&self) -> Option<i32> {
        let (_, code) = self.outcome().split_once("exit code ")?;
        code.trim_end_matches([')', '.', ' ']).parse().ok()
    }
}

/// The values of `<name>…</name>` in `text`, in order.
fn fields<'a>(text: &'a str, name: &str) -> impl Iterator<Item = &'a str> {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    let mut rest = text;
    std::iter::from_fn(move || {
        let (_, after) = rest.split_once(&open)?;
        let (value, after) = after.split_once(&close)?;
        rest = after;
        Some(value.trim())
    })
}

impl Line {
    /// The notes this line holds. Only what Claude Code writes itself: the agent may quote one.
    pub fn task_notes(&self) -> Vec<TaskNote> {
        if self.kind.as_deref() == Some("assistant") {
            return Vec::new();
        }
        let mut texts: Vec<&str> = self.raw_texts();
        texts.extend(self.content.as_deref());
        if let Some(prompt) = self.attachment.as_ref().and_then(|a| a.prompt.as_ref()) {
            texts.extend(prompt.as_str());
            texts.extend(
                prompt
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|block| block.get("text").and_then(Value::as_str)),
            );
        }
        texts.into_iter().flat_map(notes_at_start).collect()
    }
}

/// The notes `text` starts with, one after the other. One quoted further on (in an agent's
/// report) says nothing.
fn notes_at_start(text: &str) -> Vec<TaskNote> {
    let mut notes = Vec::new();
    let mut rest = text;
    while let Some(note) = rest.trim_start().strip_prefix(OPEN) {
        let (note, after) = note.split_once(CLOSE).unwrap_or((note, ""));
        notes.extend(TaskNote::parse(note));
        rest = after;
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn note(text: &str) -> TaskNote {
        TaskNote::parse(text).unwrap()
    }

    #[test]
    fn reads_the_end_of_a_command_and_its_exit_code() {
        let end = note(
            "<task-id>b1</task-id>\n<tool-use-id>t1</tool-use-id>\n<status>failed</status>\n\
             <summary>Background command \"say \"hi\" (exit code 0)\" failed with exit code 3</summary>",
        );
        assert_eq!(end.task_ids, ["b1"]);
        assert_eq!(end.tool_use_id.as_deref(), Some("t1"));
        assert_eq!(end.status.as_deref(), Some("failed"));
        assert_eq!(end.exit_code(), Some(3));
        assert_eq!(end.name(), Some("say \"hi\" (exit code 0)"));
        let found_nothing = note(
            "<task-id>b2</task-id><status>completed</status>\
             <summary>Background command \"x\" completed (exit code 1: No matches found)</summary>",
        );
        assert_eq!(found_nothing.exit_code(), None);
    }

    /// What a task printed is not Claude Code speaking.
    #[test]
    fn a_monitors_event_cannot_end_a_task() {
        let event = note(
            "<task-id>m1</task-id><summary>Monitor event: \"log\"</summary>\
             <event><task-id>b9</task-id><status>completed</status></event>",
        );
        assert_eq!(event.task_ids, ["m1"]);
        assert_eq!(event.status, None);
        assert!(event.event.is_some());
    }

    #[test]
    fn a_note_quoted_in_a_report_is_not_one() {
        let one = |id: &str, more: &str| {
            format!(
                "<task-notification><task-id>{id}</task-id><status>completed</status>\
                 <summary>Agent \"x\" finished</summary>{more}</task-notification>"
            )
        };
        let ids = |text: &str| -> Vec<String> {
            notes_at_start(text)
                .into_iter()
                .flat_map(|n| n.task_ids)
                .collect()
        };
        assert_eq!(ids(&(one("a1", "") + "\n" + &one("a2", ""))), ["a1", "a2"]);
        let quoting = one("a1", &format!("<result>I saw {}</result>", one("a9", "")));
        assert_eq!(ids(&quoting), ["a1"]);
        assert!(ids(&format!("Look: {}", one("a1", ""))).is_empty());
    }

    #[test]
    fn several_tasks_in_one_note_and_the_same_note_on_two_lines() {
        let text = "<task-notification>\n<task-id>b1</task-id>\n<task-id>b2</task-id>\n\
                    <status>stopped</status>\n<summary>2 background shell command tasks didn't \
                    finish before the previous session ended</summary>\n</task-notification>";
        let queued = json!({"type": "queue-operation", "operation": "enqueue", "content": text});
        let given = json!({"type": "user", "message": {"role": "user", "content": text}});
        let quoted =
            json!({"type": "assistant", "message": {"role": "assistant", "content": text}});
        let read = |line: Value| {
            Line::parse(line.to_string().as_bytes())
                .unwrap()
                .task_notes()
        };
        assert_eq!(read(queued.clone())[0].task_ids, ["b1", "b2"]);
        assert_eq!(read(queued), read(given));
        assert!(read(quoted).is_empty());
    }
}
