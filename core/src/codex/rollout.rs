//! The records of a Codex session's file, and what they say in the conversation.
//!
//! A line is `{"timestamp": …, "type": …, "payload": {…}}`. The types read here:
//! `session_meta` (the first line: thread, folder, where it was started), `turn_context` (the
//! model and the effort of a turn), `event_msg` (what Codex shows: messages, commands, edits,
//! the start and the end of a turn, the tokens) and `response_item` (what goes to the model).
//!
//! Codex has two ways of keeping the conversation, told by the first line's `history_mode`:
//! - « paginated », for the sessions the current versions start: each message, command and
//!   edit is an `item_completed` event;
//! - « legacy »: an event of its own for each message and edit, and the commands only in the
//!   `response_item`s.

use crate::transcript::{
    Block, Content, Hunk, Line, Message, ToolUseResult, lines_forward, parse_timestamp,
};
use memchr::memmem;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

/// The first line holds Codex's instructions: tens of kilobytes.
pub(super) const HEAD_BUDGET: u64 = 2 * 1024 * 1024;
/// What the editor extension puts between its context and what the user typed.
const REQUEST_MARK: &str = "## My request for Codex:";
/// `rollout-2026-12-16T10-04-31-`: what comes before the thread's id in a file's name.
const NAME_PREFIX: &str = "rollout-";
const NAME_DATE_CHARS: usize = 19;
const THREAD_ID_CHARS: usize = 36;

/// The thread a session's file belongs to, from its name; `None` for any other file. A session
/// taken back to an earlier message goes on in a file named `…-<thread id>_<file id>.jsonl`.
pub fn thread_id_of(path: &Path) -> Option<&str> {
    let stem = path.file_name()?.to_str()?.strip_suffix(".jsonl")?;
    let rest = stem.strip_prefix(NAME_PREFIX)?;
    let ids = rest.get(NAME_DATE_CHARS..)?.strip_prefix('-')?;
    let thread = ids.split('_').next()?;
    (thread.len() == THREAD_ID_CHARS && thread.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        .then_some(thread)
}

pub fn is_rollout(path: &Path) -> bool {
    thread_id_of(path).is_some()
}

/// A record Mirador reads.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub kind: Kind,
    /// As written, for [`Line::timestamp`].
    pub timestamp: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    SessionMeta,
    TurnContext,
    Event,
    ResponseItem,
}

impl Record {
    /// `None` for a record of another type (skipped without decoding its content), or a line
    /// that is no record.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        #[derive(Deserialize)]
        struct Head {
            #[serde(rename = "type")]
            kind: String,
        }
        #[derive(Deserialize)]
        struct Whole {
            #[serde(default)]
            timestamp: Value,
            #[serde(default)]
            payload: Value,
        }
        let head: Head = serde_json::from_slice(bytes).ok()?;
        let kind = match head.kind.as_str() {
            "session_meta" => Kind::SessionMeta,
            "turn_context" => Kind::TurnContext,
            "event_msg" => Kind::Event,
            "response_item" => Kind::ResponseItem,
            _ => return None,
        };
        let whole: Whole = serde_json::from_slice(bytes).ok()?;
        Some(Self {
            kind,
            timestamp: whole.timestamp.as_str().map(str::to_string),
            payload: whole.payload,
        })
    }

    /// When it was written, in milliseconds.
    pub fn at(&self) -> Option<i64> {
        self.timestamp.as_deref().and_then(parse_timestamp)
    }

    /// The event's or the item's own type.
    pub fn name(&self) -> &str {
        text(&self.payload, "type").unwrap_or_default()
    }

    /// Where it stands in a turn.
    pub fn turn(&self) -> Option<Turn> {
        if self.kind != Kind::Event {
            return None;
        }
        let failed = self.payload.get("error").is_some_and(|e| !e.is_null());
        match self.name() {
            "task_started" | "turn_started" => Some(Turn::Started),
            "task_complete" | "turn_complete" if failed => Some(Turn::Failed),
            "task_complete" | "turn_complete" => Some(Turn::Finished),
            "turn_aborted" if failed => Some(Turn::Failed),
            "turn_aborted" => Some(Turn::Interrupted),
            _ => None,
        }
    }

    /// What the user wrote, without the context the editor extension adds, and the images sent
    /// with it.
    pub fn prompt(&self) -> Option<(String, Vec<Block>)> {
        if self.kind != Kind::Event {
            return None;
        }
        let (message, images) = match self.name() {
            "user_message" => {
                let inline = strings(&self.payload, "images");
                let local = strings(&self.payload, "local_images");
                let images: Vec<Block> = inline
                    .iter()
                    .map(|url| image_block(Some(url)))
                    .chain(local.iter().map(|_| image_block(None)))
                    .collect();
                let message = self.payload.get("message").and_then(Value::as_str);
                (message.unwrap_or_default().to_string(), images)
            }
            "item_completed" => {
                let item = self.item("UserMessage")?;
                let parts = list(item, "content");
                let words: Vec<&str> = parts
                    .iter()
                    .filter(|part| text(part, "type") == Some("text"))
                    .filter_map(|part| text(part, "text"))
                    .collect();
                let images = parts
                    .iter()
                    .filter_map(|part| match text(part, "type")? {
                        "image" => Some(image_block(text(part, "image_url"))),
                        "local_image" => Some(image_block(None)),
                        _ => None,
                    })
                    .collect();
                (words.join("\n"), images)
            }
            _ => return None,
        };
        let typed = match message.split_once(REQUEST_MARK) {
            Some((_, typed)) => typed,
            None => &message,
        };
        let typed = typed.trim().to_string();
        (!typed.is_empty() || !images.is_empty()).then_some((typed, images))
    }

    /// What Codex answered, and whether it ends the turn (`None` when it does not tell).
    pub fn answer(&self) -> Option<(String, Option<bool>)> {
        if self.kind != Kind::Event {
            return None;
        }
        let (message, phase) = match self.name() {
            "agent_message" => (
                text(&self.payload, "message")?.to_string(),
                text(&self.payload, "phase"),
            ),
            "item_completed" => match self.item("AgentMessage") {
                Some(item) => (joined_text(item), text(item, "phase")),
                None => (text(self.item("Plan")?, "text")?.to_string(), None),
            },
            _ => return None,
        };
        let finished = phase.map(|phase| phase == "final_answer");
        (!message.trim().is_empty()).then_some((message, finished))
    }

    /// The item of an `item_completed` event, when it is of this type.
    fn item(&self, kind: &str) -> Option<&Value> {
        let item = self.payload.get("item")?;
        (text(item, "type") == Some(kind)).then_some(item)
    }
}

/// The marks of a turn in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Started,
    Finished,
    Failed,
    Interrupted,
}

/// How a session's file keeps the conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rollout {
    /// The commands are items (« paginated »): those of the `response_item`s repeat them.
    paginated: bool,
}

impl Rollout {
    /// Reads the file's first line.
    pub fn of(path: &Path) -> Self {
        let mut rollout = Self::default();
        lines_forward(path, HEAD_BUDGET, |bytes| {
            if let Some(meta) = Record::parse(bytes).filter(|r| r.kind == Kind::SessionMeta) {
                rollout.paginated = text(&meta.payload, "history_mode") == Some("paginated");
            }
            false
        });
        rollout
    }

    /// A record as the conversation's readers know them: a message, the model of a turn, a call
    /// then its result. Tools take the names Claude Code gives to the same ones (`Bash`,
    /// `Edit`, `Write`, `WebSearch`): the thread, the links and the changes read them alike.
    pub fn lines(self, bytes: &[u8], offset: u64) -> Vec<Line> {
        let Some(record) = Record::parse(bytes) else {
            return Vec::new();
        };
        let mut lines = Lines {
            record: &record,
            offset,
            out: Vec::new(),
        };
        match record.kind {
            Kind::SessionMeta => {}
            Kind::TurnContext => lines.turn_context(),
            Kind::Event => lines.event(),
            Kind::ResponseItem if self.paginated => {}
            Kind::ResponseItem => lines.response_item(),
        }
        lines.out
    }
}

/// The lines worth decoding for a search over the messages.
pub fn may_hold_words(line: &[u8]) -> bool {
    let has = |needle: &[u8]| memmem::find(line, needle).is_some();
    has(br#""event_msg""#)
        && (has(br#""user_message""#)
            || has(br#""agent_message""#)
            || has(br#""UserMessage""#)
            || has(br#""AgentMessage""#)
            || has(br#""Plan""#))
}

/// What a record becomes, line by line.
struct Lines<'a> {
    record: &'a Record,
    offset: u64,
    out: Vec<Line>,
}

impl Lines<'_> {
    fn push(&mut self, kind: &str, message: Message) -> &mut Line {
        // The record's place in the file: unique, and it never changes.
        let id = match self.out.len() {
            0 => format!("line-{}", self.offset),
            rank => format!("line-{}.{rank}", self.offset),
        };
        self.out.push(Line {
            kind: Some(kind.to_string()),
            timestamp: self.record.timestamp.clone(),
            uuid: Some(id),
            message: Some(message),
            ..Line::default()
        });
        self.out.last_mut().expect("a line was just pushed")
    }

    fn turn_context(&mut self) {
        let model = text(&self.record.payload, "model").map(str::to_string);
        let effort = text(&self.record.payload, "effort").map(str::to_string);
        if model.is_none() && effort.is_none() {
            return;
        }
        let line = self.push(
            "assistant",
            Message {
                model,
                ..Message::default()
            },
        );
        line.effort = effort;
    }

    fn event(&mut self) {
        let record = self.record;
        if let Some((typed, images)) = record.prompt() {
            let mut blocks = images;
            if !typed.is_empty() {
                blocks.insert(0, text_block(typed));
            }
            self.push(
                "user",
                Message {
                    content: Content::Blocks(blocks),
                    ..Message::default()
                },
            );
            return;
        }
        if let Some((message, finished)) = record.answer() {
            let stop_reason = finished.map(|f| if f { "end_turn" } else { "tool_use" });
            self.push(
                "assistant",
                Message {
                    stop_reason: stop_reason.map(str::to_string),
                    content: Content::Blocks(vec![text_block(message)]),
                    ..Message::default()
                },
            );
            return;
        }
        let payload = &record.payload;
        match record.name() {
            "item_completed" => self.item(&payload["item"]),
            "patch_apply_end" => {
                self.edits(
                    id_of(payload, "call_id"),
                    payload,
                    payload["success"] == false,
                );
            }
            "mcp_tool_call_end" => {
                let call = &payload["invocation"];
                let result = &payload["result"];
                let (result, error) = match result.get("Err") {
                    Some(error) => (&Value::Null, error.as_str()),
                    None => (result.get("Ok").unwrap_or(result), None),
                };
                self.server_tool(id_of(payload, "call_id"), call, result, error);
            }
            "web_search_end" => self.web_search(id_of(payload, "call_id"), payload),
            _ => {}
        }
    }

    /// « paginated »: one item of the turn, done.
    fn item(&mut self, item: &Value) {
        let id = id_of(item, "id");
        match text(item, "type").unwrap_or_default() {
            "CommandExecution" => {
                // What is typed into a command already running, no command of its own.
                if text(item, "source") == Some("unified_exec_interaction") {
                    return;
                }
                let output = text(item, "aggregated_output").unwrap_or_default();
                let code = item.get("exit_code").and_then(Value::as_i64);
                let failed = text(item, "status").is_some_and(|s| s != "completed");
                self.call(
                    &id,
                    "Bash",
                    json!({"command": command_line(&item["command"])}),
                );
                self.command_result(&id, output, code, failed);
            }
            "FileChange" => {
                let failed = text(item, "status").is_some_and(|s| s != "completed");
                self.edits(id, item, failed);
            }
            "McpToolCall" => {
                let error = item.get("error").and_then(|e| text(e, "message"));
                self.server_tool(id, item, &item["result"], error);
            }
            "WebSearch" => self.web_search(id, item),
            _ => {}
        }
    }

    /// « legacy »: the commands, kept only as the model asked for them, and their results.
    fn response_item(&mut self) {
        let item = &self.record.payload;
        let id = id_of(item, "call_id");
        match self.record.name() {
            "function_call" => {
                let name = text(item, "name").unwrap_or_default();
                if !matches!(
                    name,
                    "shell" | "shell_command" | "exec_command" | "container.exec"
                ) {
                    return;
                }
                let arguments: Value = text(item, "arguments")
                    .and_then(|a| serde_json::from_str(a).ok())
                    .unwrap_or_default();
                let command = arguments.get("cmd").or_else(|| arguments.get("command"));
                let command = command_line(command.unwrap_or(&Value::Null));
                self.call(&id, "Bash", json!({"command": command}));
            }
            "local_shell_call" => {
                let command = command_line(&item["action"]["command"]);
                self.call(&id, "Bash", json!({"command": command}));
            }
            "function_call_output" => {
                let output = match &item["output"] {
                    Value::String(output) => output.clone(),
                    parts => texts_of(parts),
                };
                let (output, code) = command_output(&output);
                self.command_result(&id, &output, code, false);
            }
            _ => {}
        }
    }

    fn call(&mut self, id: &str, name: &str, input: Value) {
        self.push(
            "assistant",
            Message {
                stop_reason: Some("tool_use".to_string()),
                content: Content::Blocks(vec![Block {
                    kind: Some("tool_use".to_string()),
                    id: Some(id.to_string()),
                    name: Some(name.to_string()),
                    input: Some(input),
                    ..Block::default()
                }]),
                ..Message::default()
            },
        );
    }

    fn result(&mut self, id: &str, output: String, failed: bool) -> &mut Line {
        self.push(
            "user",
            Message {
                content: Content::Blocks(vec![Block {
                    kind: Some("tool_result".to_string()),
                    tool_use_id: Some(id.to_string()),
                    content: Content::Text(output),
                    is_error: failed,
                    ..Block::default()
                }]),
                ..Message::default()
            },
        )
    }

    /// A failed command's code goes first, as Claude Code words it: « Exit code 1 ». One whose
    /// code is not told must not read as a success.
    fn command_result(&mut self, id: &str, output: &str, code: Option<i64>, failed: bool) {
        match code {
            Some(0) => self.result(id, output.to_string(), failed),
            Some(code) => self.result(id, format!("Exit code {code}\n{output}"), true),
            None => {
                let line = self.result(id, output.to_string(), failed);
                line.tool_use_result = Some(ToolUseResult {
                    code_unknown: true,
                    ..ToolUseResult::default()
                });
                line
            }
        };
    }

    /// One call per file changed (`changes`: the path, then what happened to it).
    fn edits(&mut self, id: String, from: &Value, failed: bool) {
        let Some(changes) = from.get("changes").and_then(Value::as_object) else {
            return;
        };
        let mut files: Vec<(&String, &Value)> = changes.iter().collect();
        files.sort_by_key(|(path, _)| *path);
        for (rank, (path, change)) in files.into_iter().enumerate() {
            let id = format!("{id}#{rank}");
            let path = text(change, "move_path").unwrap_or(path);
            let content = text(change, "content").unwrap_or_default();
            let mut kept = ToolUseResult::default();
            match text(change, "type") {
                Some("add") => {
                    self.call(&id, "Write", json!({"file_path": path, "content": content}));
                    kept.kind = Some("create".to_string());
                }
                Some("delete") => {
                    self.call(&id, "Edit", json!({"file_path": path}));
                    kept.kind = Some("delete".to_string());
                    kept.patch = removed(content);
                }
                Some("update") => {
                    self.call(&id, "Edit", json!({"file_path": path}));
                    kept.patch = hunks(text(change, "unified_diff").unwrap_or_default());
                }
                _ => continue,
            }
            self.result(&id, String::new(), failed).tool_use_result = Some(kept);
        }
    }

    /// A tool of an MCP server.
    fn server_tool(&mut self, id: String, call: &Value, result: &Value, error: Option<&str>) {
        let server = text(call, "server").unwrap_or_default();
        let tool = text(call, "tool").unwrap_or_default();
        let input = call.get("arguments").cloned().unwrap_or_default();
        self.call(&id, &format!("mcp__{server}__{tool}"), input);
        let output = match error {
            Some(error) => error.to_string(),
            None => texts_of(&result["content"]),
        };
        let failed = error.is_some() || result["isError"] == true;
        self.result(&id, output, failed);
    }

    fn web_search(&mut self, id: String, from: &Value) {
        let action = &from["action"];
        let query = text(from, "query")
            .or_else(|| text(action, "query"))
            .unwrap_or_default();
        match text(action, "url").filter(|_| text(action, "type") == Some("open_page")) {
            Some(url) => self.call(&id, "WebFetch", json!({"url": url})),
            None if query.is_empty() => {}
            None => self.call(&id, "WebSearch", json!({"query": query})),
        }
    }
}

pub(super) fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn strings(value: &Value, key: &str) -> Vec<String> {
    list(value, key)
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn id_of(value: &Value, key: &str) -> String {
    text(value, key).unwrap_or_default().to_string()
}

/// The `text` of each part of a list, one under the other.
fn texts_of(parts: &Value) -> String {
    parts
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| text(part, "text"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn joined_text(item: &Value) -> String {
    list(item, "content")
        .iter()
        .filter_map(|part| text(part, "text"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn text_block(words: String) -> Block {
    Block {
        kind: Some("text".to_string()),
        text: Some(words),
        ..Block::default()
    }
}

/// An image of the user's: drawn when the record holds it (`data:image/png;base64,…`), only
/// told otherwise.
fn image_block(url: Option<&str>) -> Block {
    let source = url
        .and_then(|url| url.strip_prefix("data:")?.split_once(";base64,"))
        .map(
            |(media_type, data)| json!({"type": "base64", "media_type": media_type, "data": data}),
        );
    Block {
        kind: Some("image".to_string()),
        source,
        ..Block::default()
    }
}

/// A command as typed: `["/bin/zsh", "-lc", "npm test"]` is `npm test`.
fn command_line(command: &Value) -> String {
    let Some(parts) = command.as_array() else {
        return command.as_str().unwrap_or_default().to_string();
    };
    let parts: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
    match parts.as_slice() {
        [_, flag, script] if matches!(*flag, "-lc" | "-c" | "-Command" | "/c") => {
            (*script).to_string()
        }
        _ => parts.join(" "),
    }
}

/// What a command printed and its code, out of the text handed to the model: either
/// `{"output": …, "metadata": {"exit_code": 0}}`, or a few lines (« Exit code: 0 »,
/// « Process exited with code 0 », « Wall time… ») before « Output: ».
fn command_output(handed: &str) -> (String, Option<i64>) {
    if handed.starts_with('{') {
        if let Ok(value) = serde_json::from_str::<Value>(handed) {
            if let Some(output) = value.get("output").and_then(Value::as_str) {
                let code = value["metadata"]["exit_code"].as_i64();
                return (output.to_string(), code);
            }
        }
    }
    let mut code = None;
    let mut rest = handed;
    for _ in 0..8 {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        if line.trim_end() == "Output:" {
            return (after.to_string(), code);
        }
        for said in ["Exit code: ", "Process exited with code "] {
            if let Some(number) = line.strip_prefix(said) {
                code = number.trim().parse().ok();
            }
        }
        if after.is_empty() {
            break;
        }
        rest = after;
    }
    (handed.to_string(), code)
}

/// A unified diff's hunks, without its file names.
fn hunks(diff: &str) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ ") {
            let mut ranges = header.split_whitespace();
            let (old, new) = (ranges.next(), ranges.next());
            let (old_start, old_lines) = range(old, '-');
            let (new_start, new_lines) = range(new, '+');
            hunks.push(Hunk {
                old_start,
                old_lines,
                new_start,
                new_lines,
                lines: Vec::new(),
            });
        } else if let Some(hunk) = hunks.last_mut() {
            // « \ No newline at end of file » is no line of the file.
            if line.starts_with(['+', '-', ' ']) {
                hunk.lines.push(line.to_string());
            }
        }
    }
    hunks
}

/// `-12,4` is (12, 4); `-12` is (12, 1).
fn range(text: Option<&str>, sign: char) -> (u64, u64) {
    let text = text.and_then(|t| t.strip_prefix(sign)).unwrap_or_default();
    let (start, count) = text.split_once(',').unwrap_or((text, "1"));
    (start.parse().unwrap_or(0), count.parse().unwrap_or(1))
}

/// A deleted file: all its lines, removed.
fn removed(content: &str) -> Vec<Hunk> {
    let lines: Vec<String> = content.lines().map(|l| format!("-{l}")).collect();
    if lines.is_empty() {
        return Vec::new();
    }
    vec![Hunk {
        old_start: 1,
        old_lines: lines.len() as u64,
        new_start: 0,
        new_lines: 0,
        lines,
    }]
}

#[cfg(test)]
mod tests {
    use super::super::samples::{
        START, answer, append, event, finished, item, meta, path, prompt, record, started, thread,
    };
    use super::*;
    use crate::chat_tools::links::{LinkFilter, LinkReader};
    use crate::conversation::{ChatMessage, ChatRole, MessageReader};
    use crate::model::AgentKind;
    use crate::transcript::format::Format;

    fn read(path: &Path) -> (Vec<ChatMessage>, MessageReader) {
        let mut reader = MessageReader::default();
        let messages = reader.read(path, Some(Path::new("/w/app")), 50).unwrap();
        (messages, reader)
    }

    fn said(messages: &[ChatMessage]) -> Vec<(ChatRole, &str)> {
        messages.iter().map(|m| (m.role, m.text.as_str())).collect()
    }

    #[test]
    fn a_thread_is_named_by_its_file() {
        let name = |n: &str| thread_id_of(Path::new(n)).map(str::to_string);
        let id = thread(7);
        let start = "/h/sessions/2026/12/16/rollout-2026-12-16T11-00-00";
        assert_eq!(name(&format!("{start}-{id}.jsonl")), Some(id.clone()));
        let other = thread(8);
        assert_eq!(
            name(&format!("{start}-{id}_{other}.jsonl")),
            Some(id.clone())
        );
        // Claude Code's, a compressed one, anything else.
        assert_eq!(name(&format!("/h/projects/-w-app/{id}.jsonl")), None);
        assert_eq!(name(&format!("{start}-{id}.jsonl.zst")), None);
        assert_eq!(name("rollout-é.jsonl"), None);
        assert_eq!(name("rollout-2026-12-16T11-00-00.jsonl"), None);
    }

    #[test]
    fn a_paginated_session_reads_as_a_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let path = path(dir.path(), 1);
        let diff = "--- a/src/export.rs\n+++ b/src/export.rs\n@@ -10,3 +10,4 @@ fn export() {\n a\n-b\n+c\n+d\n e\n\\ No newline at end of file\n";
        append(
            &path,
            &[
                meta(1, "/w/app", json!({})),
                started(START + 1_000),
                record(
                    "turn_context",
                    START + 1_000,
                    json!({"cwd": "/w/app", "model": "gpt-5.5-codex", "effort": "high"}),
                ),
                prompt(START + 1_100, "Ajoute l'export CSV"),
                // What the model got is not shown twice.
                record(
                    "response_item",
                    START + 1_200,
                    json!({"type": "function_call", "name": "exec_command", "call_id": "c1",
                           "arguments": "{\"cmd\":\"npm test\"}"}),
                ),
                answer(START + 2_000, "Je regarde les tests.", "commentary"),
                item(
                    START + 3_000,
                    json!({"type": "CommandExecution", "id": "c1", "cwd": "/w/app",
                           "command": ["/bin/zsh", "-lc", "npm test"], "parsed_cmd": [],
                           "source": "agent", "status": "failed", "exit_code": 1,
                           "aggregated_output": "1 test en échec\n"}),
                ),
                item(
                    START + 4_000,
                    json!({"type": "FileChange", "id": "c2", "status": "completed", "changes": {
                        "/w/app/src/export.rs": {"type": "update", "unified_diff": diff, "move_path": null},
                        "/w/app/src/new.rs": {"type": "add", "content": "un\ndeux\n"}}}),
                ),
                item(
                    START + 5_000,
                    json!({"type": "McpToolCall", "id": "c3", "server": "linear", "tool": "get_issue",
                           "arguments": {"id": "ABC-1"}, "status": "completed",
                           "result": {"content": [{"type": "text", "text": "ABC-1"}]}}),
                ),
                item(
                    START + 6_000,
                    json!({"type": "WebSearch", "id": "c4", "query": "csv rfc",
                           "action": {"type": "search", "query": "csv rfc"}}),
                ),
                answer(START + 7_000, "Export ajouté.", "final_answer"),
                finished(START + 7_100, "Export ajouté."),
            ],
        );
        assert_eq!(Format::of(&path).agent(), AgentKind::Codex);
        let (messages, reader) = read(&path);
        assert_eq!(
            said(&messages),
            vec![
                (ChatRole::User, "Ajoute l'export CSV"),
                (ChatRole::Assistant, "Je regarde les tests."),
                (ChatRole::Tool, "Bash · npm test"),
                (ChatRole::Tool, "Modification · src/export.rs"),
                (ChatRole::Tool, "Écriture · src/new.rs"),
                (ChatRole::Tool, "get_issue (linear)"),
                (ChatRole::Tool, "Recherche web · csv rfc"),
                (ChatRole::Assistant, "Export ajouté."),
            ]
        );
        let command = &messages[2];
        assert!(command.output_error);
        assert_eq!(command.tool_meta.as_deref(), Some("code 1"));
        assert!(
            command
                .output
                .as_deref()
                .unwrap()
                .contains("1 test en échec")
        );
        let edit = &messages[3];
        assert_eq!((edit.added, edit.removed), (2, 1));
        assert_eq!(edit.diff[0], "@@ -10,3 +10,4 @@");
        assert_eq!(edit.diff.len(), 6);
        assert_eq!((messages[4].added, messages[4].removed), (2, 0));
        assert_eq!(messages[5].output.as_deref(), Some("ABC-1"));
        assert_eq!(
            reader.model_of(&path),
            (Some("gpt-5.5-codex".into()), Some("high".into()))
        );
        // Every message has an id of its own, which a bookmark can keep.
        let ids: std::collections::HashSet<&str> = messages.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids.len(), messages.len());
        assert!(crate::bookmarks::uuid_of(&messages[1].id).is_some());
    }

    #[test]
    fn reading_back_by_pages_keeps_the_order_and_the_ids() {
        let dir = tempfile::tempdir().unwrap();
        let path = path(dir.path(), 1);
        let edit = |n: i64| {
            item(
                START + n,
                json!({"type": "FileChange", "id": format!("c{n}"), "status": "completed", "changes": {
                    "/w/app/a.rs": {"type": "add", "content": "a"},
                    "/w/app/b.rs": {"type": "add", "content": "b"}}}),
            )
        };
        append(
            &path,
            &[
                meta(1, "/w/app", json!({})),
                prompt(START, "Deux fichiers"),
                edit(1),
                edit(2),
            ],
        );
        let (whole, _) = read(&path);
        assert_eq!(whole.len(), 5);
        let mut reader = MessageReader::default();
        for limit in 1..=5 {
            let page = reader
                .read(&path, Some(Path::new("/w/app")), limit)
                .unwrap();
            assert_eq!(page, whole[5 - limit..], "{limit} messages");
        }
    }

    #[test]
    fn a_legacy_session_reads_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let path = path(dir.path(), 2);
        let output = "Exit code: 0\nWall time: 0.4 seconds\nOutput:\ntout passe\n";
        append(
            &path,
            &[
                meta(
                    2,
                    "/w/app",
                    json!({"history_mode": "legacy", "source": "vscode"}),
                ),
                event(
                    START,
                    json!({"type": "user_message", "images": ["data:image/png;base64,iVBORw0KGgo="],
                           "message": "# Context from my IDE setup:\n\n## Active file: src/a.rs\n\n## My request for Codex:\nCorrige le test\n"}),
                ),
                record(
                    "response_item",
                    START + 1,
                    json!({"type": "message", "role": "user",
                           "content": [{"type": "input_text", "text": "Corrige le test"}]}),
                ),
                record(
                    "response_item",
                    START + 2,
                    json!({"type": "function_call", "name": "shell", "call_id": "c1",
                           "arguments": "{\"command\":[\"bash\",\"-lc\",\"cargo test\"]}"}),
                ),
                record(
                    "response_item",
                    START + 3,
                    json!({"type": "function_call_output", "call_id": "c1", "output": output}),
                ),
                record(
                    "response_item",
                    START + 4,
                    json!({"type": "function_call", "name": "update_plan", "call_id": "c2", "arguments": "{}"}),
                ),
                event(
                    START + 5,
                    json!({"type": "patch_apply_end", "call_id": "c3", "success": true, "stdout": "", "stderr": "",
                           "changes": {"/w/app/old.rs": {"type": "delete", "content": "x\ny\n"}}}),
                ),
                event(
                    START + 6,
                    json!({"type": "mcp_tool_call_end", "call_id": "c4", "duration": "1s",
                           "invocation": {"server": "linear", "tool": "search", "arguments": {}},
                           "result": {"Err": "refusé"}}),
                ),
                event(
                    START + 7,
                    json!({"type": "agent_message", "message": "Corrigé.", "phase": null}),
                ),
            ],
        );
        let (messages, _) = read(&path);
        assert_eq!(
            said(&messages),
            vec![
                (ChatRole::User, "Corrige le test"),
                (ChatRole::Tool, "Bash · cargo test"),
                (ChatRole::Tool, "Modification · old.rs"),
                (ChatRole::Tool, "search (linear)"),
                (ChatRole::Assistant, "Corrigé."),
            ]
        );
        assert_eq!(messages[1].output.as_deref(), Some("tout passe"));
        assert_eq!(messages[1].tool_meta.as_deref(), Some("code 0"));
        assert_eq!((messages[2].added, messages[2].removed), (0, 2));
        assert!(messages[3].output_error);
    }

    #[test]
    fn an_image_alone_is_a_message() {
        let line = event(
            START,
            json!({"type": "user_message", "message": "", "images": ["data:image/png;base64,iVBORw0KGgo="]}),
        );
        let (typed, images) = Record::parse(line.as_bytes()).unwrap().prompt().unwrap();
        assert_eq!((typed.as_str(), images.len()), ("", 1));
        let lines = Rollout::default().lines(line.as_bytes(), 12);
        assert_eq!(
            lines[0].prompt_images(),
            vec![("image/png", "iVBORw0KGgo=")]
        );
    }

    #[test]
    fn what_does_not_read_as_expected_is_left_out() {
        let rollout = Rollout::default();
        for line in [
            "not json",
            "[1,2]",
            r#"{"type":"event_msg"}"#,
            r#"{"type":"event_msg","payload":[1]}"#,
            r#"{"type":"event_msg","payload":{"type":"item_completed","item":7}}"#,
            r#"{"type":"event_msg","payload":{"type":"patch_apply_end","changes":[]}}"#,
            r#"{"type":"event_msg","payload":{"type":"a_new_event","message":"x"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{"}}"#,
            r#"{"type":"world_state","payload":{}}"#,
        ] {
            // Nothing to show, and no panic.
            let shown: Vec<ChatMessage> = rollout
                .lines(line.as_bytes(), 0)
                .iter()
                .flat_map(|line| crate::conversation::messages_of(line, 0, None))
                .filter(|m| m.role != ChatRole::Tool)
                .collect();
            assert!(shown.is_empty(), "{line}");
        }
    }

    #[test]
    fn links_and_changes_name_codex() {
        let dir = tempfile::tempdir().unwrap();
        let path = path(dir.path(), 1);
        append(
            &path,
            &[
                meta(1, "/w/app", json!({})),
                prompt(START, "Ajoute une page"),
                item(
                    START + 1,
                    json!({"type": "FileChange", "id": "c1", "status": "completed",
                           "changes": {"/w/app/page.html": {"type": "add", "content": "un\n"}}}),
                ),
                item(
                    START + 2,
                    json!({"type": "FileChange", "id": "c2", "status": "declined",
                           "changes": {"/w/app/refused.html": {"type": "add", "content": "un\n"}}}),
                ),
                answer(
                    START + 3,
                    "Page prête : https://example.com/page",
                    "final_answer",
                ),
            ],
        );
        let mut reader = LinkReader::default();
        let cwd = Some(Path::new("/w/app"));
        let links = reader.read(&path, cwd, LinkFilter::All).unwrap();
        assert_eq!(links.items.len(), 1);
        assert_eq!(links.items[0].sender_label, "Codex");
        let changes = reader.changes(&path, cwd).unwrap();
        let names: Vec<&str> = changes.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["page.html"]);
    }

    #[test]
    fn a_command_output_loses_its_header() {
        assert_eq!(
            command_output(
                "Chunk ID: a1\nWall time: 1.2 seconds\nProcess exited with code 3\nOriginal token count: 4\nOutput:\nraté"
            ),
            ("raté".to_string(), Some(3))
        );
        assert_eq!(
            command_output(
                r#"{"output":"ok\n","metadata":{"exit_code":0,"duration_seconds":0.1}}"#
            ),
            ("ok\n".to_string(), Some(0))
        );
        assert_eq!(command_output("brut"), ("brut".to_string(), None));
    }
}
