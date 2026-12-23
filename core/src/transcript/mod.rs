//! Claude Code's transcripts, read only: `<claude home>/projects/<folder>/<session id>.jsonl`.
//!
//! They let Mirador see the sessions its hooks do not report (started before « Connecter
//! Claude Code », or while Mirador was not connected), and read a conversation for the chat.
//!
//! The format is internal to Claude Code and changes between versions, so reading is
//! tolerant: each line is decoded on its own, a field of an unexpected type reads as absent, a
//! line Mirador does not know is skipped, and nothing here ever fails hard. Only the start and
//! the end of a file are read: transcripts grow to hundreds of megabytes.
//!
//! - [`Line`] decodes one line, [`Line::entry`] tells what it is in the conversation.
//! - [`scan`] keeps the list of recent transcripts and what each says about its session.
//! - [`feed`] merges that into the store, under what the hooks reported.
//! - [`format`] tells which tool wrote a file: Codex's lines read as these ones (`codex`).
//! - [`work`] reads a conversation's work for « À relire ».
//! - [`tasks`] reads the subagents and the background tasks of a session, [`notes`] what Claude
//!   Code writes when one of them ends.

pub mod feed;
pub mod format;
pub mod notes;
pub mod scan;
pub mod tasks;
pub mod tokens;
pub mod work;

use crate::conversation::patch_lines;
use crate::review_sheet::FileChange;
use serde::Deserialize;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::fmt;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// One line of a transcript, as far as Mirador cares; every other field is skipped unread.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Line {
    #[serde(rename = "type", deserialize_with = "lenient_string")]
    pub kind: Option<String>,
    #[serde(rename = "sessionId", deserialize_with = "lenient_string")]
    pub session_id: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub cwd: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub timestamp: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub uuid: Option<String>,
    /// `claude-vscode` (editor extension), `cli` (terminal), `claude-desktop`, `sdk-…`.
    #[serde(deserialize_with = "lenient_string")]
    pub entrypoint: Option<String>,
    /// A subagent's line (older versions wrote them in the parent's file).
    #[serde(rename = "isSidechain", deserialize_with = "lenient_flag")]
    pub sidechain: bool,
    /// Text Claude Code adds for Claude, never typed by the user.
    #[serde(rename = "isMeta", deserialize_with = "lenient_flag")]
    pub meta: bool,
    /// « This session is being continued from a previous conversation… ».
    #[serde(rename = "isCompactSummary", deserialize_with = "lenient_flag")]
    pub compact_summary: bool,
    #[serde(
        rename = "isVisibleInTranscriptOnly",
        deserialize_with = "lenient_flag"
    )]
    pub transcript_only: bool,
    #[serde(rename = "isApiErrorMessage", deserialize_with = "lenient_flag")]
    pub api_error: bool,
    /// The result of a tool call, sent back to Claude as a user line.
    /// What Claude Code kept of a tool's result (`toolUseResult`): a command's output, an edit's
    /// patch. `Some` as soon as the field is there, whatever its shape.
    #[serde(rename = "toolUseResult", deserialize_with = "lenient_tool_use_result")]
    pub tool_use_result: Option<ToolUseResult>,
    /// `sdk`, `typed`, `system`…: who wrote a user line.
    #[serde(rename = "promptSource", deserialize_with = "lenient_string")]
    pub prompt_source: Option<String>,
    /// `origin.kind`: `human`, `task-notification`…; `Some("")` for an origin without kind.
    #[serde(deserialize_with = "lenient_origin")]
    pub origin: Option<String>,
    #[serde(deserialize_with = "lenient_message")]
    pub message: Option<Message>,
    /// The reasoning effort the line ran with: `low`, `medium`, `high`, `xhigh`, `max`.
    #[serde(deserialize_with = "lenient_string")]
    pub effort: Option<String>,
    /// `local_command`…: what a `system` line is.
    #[serde(deserialize_with = "lenient_string")]
    pub subtype: Option<String>,
    /// A `system` line's text (a user's or Claude's are in `message`).
    #[serde(deserialize_with = "lenient_string")]
    pub content: Option<String>,
    /// What Claude Code attached to a prompt, on a line of its own (`type: attachment`): a file
    /// the user mentioned with `@`, among others. Only its kind and its path are read.
    #[serde(deserialize_with = "lenient_attachment")]
    pub attachment: Option<AttachmentRef>,
}

/// An `attachment` line's object, as far as the chat's « Liens et fichiers » cares: `file`
/// and `directory` (mentioned with `@`), `compact_file_reference`, `edited_text_file`…; the
/// file's content is skipped unread.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct AttachmentRef {
    #[serde(rename = "type", deserialize_with = "lenient_string")]
    pub kind: Option<String>,
    /// The absolute path.
    #[serde(deserialize_with = "lenient_string")]
    pub filename: Option<String>,
    /// The path as the user wrote it, relative to the session's folder.
    #[serde(rename = "displayPath", deserialize_with = "lenient_string")]
    pub display_path: Option<String>,
    /// `queued_command`: what the user typed while Claude worked, as text or text blocks.
    pub prompt: Option<Value>,
    /// `queued_command`: `origin.kind`, `human` for what the user typed (absent before
    /// Claude Code 2.1.3xx).
    #[serde(deserialize_with = "lenient_origin")]
    pub origin: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Message {
    #[serde(deserialize_with = "lenient_string")]
    pub id: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub role: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub stop_reason: Option<String>,
    /// `claude-opus-5-5`; `<synthetic>` for the lines Claude Code writes itself.
    #[serde(deserialize_with = "lenient_string")]
    pub model: Option<String>,
    pub content: Content,
}

/// A message's content: plain text (typed prompts), or blocks.
#[derive(Debug, Default)]
pub enum Content {
    #[default]
    None,
    Text(String),
    Blocks(Vec<Block>),
}

/// One content block. Tool results, thinking and images keep only their type.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Block {
    #[serde(rename = "type", deserialize_with = "lenient_string")]
    pub kind: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub text: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub id: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub name: Option<String>,
    pub input: Option<Value>,
    /// A `tool_result` block: the call it answers.
    #[serde(deserialize_with = "lenient_string")]
    pub tool_use_id: Option<String>,
    /// A `tool_result` block: the result sent back to Claude (text, or text blocks).
    pub content: Content,
    #[serde(deserialize_with = "lenient_flag")]
    pub is_error: bool,
    /// An `image` block: `{"type": "base64", "media_type": "image/png", "data": "…"}`.
    pub source: Option<Value>,
}

/// The parts of `toolUseResult` the chat shows; the rest (a whole file's text, for one) is
/// skipped unread.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct ToolUseResult {
    /// `create` or `update` for a write, `text` or `image` for a read.
    #[serde(rename = "type", deserialize_with = "lenient_string")]
    pub kind: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub stdout: Option<String>,
    #[serde(deserialize_with = "lenient_string")]
    pub stderr: Option<String>,
    #[serde(rename = "structuredPatch", deserialize_with = "lenient_hunks")]
    pub patch: Vec<Hunk>,
    /// The files a command changed, with their lines (`bashEditDiff`).
    #[serde(rename = "bashEditDiff", deserialize_with = "lenient_command_changes")]
    pub command_changes: Vec<FileChange>,
    #[serde(deserialize_with = "lenient_flag")]
    pub interrupted: bool,
    /// The command was left running: its end comes in a `<task-notification>`.
    #[serde(rename = "backgroundTaskId", deserialize_with = "lenient_string")]
    pub background_task: Option<String>,
    /// Where the output of that command goes.
    #[serde(rename = "backgroundOutputPath", deserialize_with = "lenient_string")]
    pub background_output: Option<String>,
    /// The monitor started (`Monitor`).
    #[serde(rename = "taskId", deserialize_with = "lenient_string")]
    pub monitor_task: Option<String>,
    /// The subagent started (`Agent`).
    #[serde(rename = "agentId", deserialize_with = "lenient_string")]
    pub agent: Option<String>,
    /// For an agent: `completed` with its report, `async_launched` when it goes on by itself.
    #[serde(deserialize_with = "lenient_string")]
    pub status: Option<String>,
    /// `tests`, `other`: the output tells of a failure the exit code does not.
    #[serde(rename = "hiddenRunFailure", deserialize_with = "lenient_string")]
    pub hidden_failure: Option<String>,
    /// « No matches found »: an exit code other than 0 that is no error.
    #[serde(
        rename = "returnCodeInterpretation",
        deserialize_with = "lenient_string"
    )]
    pub code_meaning: Option<String>,
    /// The command ran, and its tool did not keep how it ended. Claude Code always tells: set by
    /// the translation of the others' lines (`format`).
    #[serde(skip)]
    pub code_unknown: bool,
}

/// One hunk of an edit: its place in the old and the new file, and its lines (`+`, `-` or ` `
/// then the text).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: u64,
    pub old_lines: u64,
    pub new_start: u64,
    pub new_lines: u64,
    pub lines: Vec<String>,
}

/// A tool's result, for the call `tool_use_id`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolOutput {
    pub tool_use_id: String,
    /// What the tool printed (a command's stdout then stderr), or the text sent back to Claude.
    pub text: String,
    pub is_error: bool,
    /// An edit's patch, when Claude Code kept it.
    pub patch: Vec<Hunk>,
}

/// A tool Claude called.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub name: String,
    pub input: Value,
    /// Its id, which its result names (`tool_use_id`).
    pub id: Option<String>,
}

/// What a line is in the conversation. Everything else (Claude Code's own records, subagents,
/// notes for Claude, slash commands) is no entry.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// A prompt from the user, cleaned of the editor's context tags.
    Prompt { text: String },
    /// Claude's words and tool calls from one line. `finished`: the message ended the turn
    /// (`end_turn`), `Some(false)` when it goes on (`tool_use`), `None` when the line does not
    /// tell.
    Assistant {
        texts: Vec<String>,
        tools: Vec<ToolCall>,
        finished: Option<bool>,
        error: bool,
    },
    /// Tool results sent back to Claude: the turn goes on.
    ToolResult,
    /// The user stopped Claude (« [Request interrupted by user] »).
    Interrupted,
}

/// A setting of the session changed by a command of the user's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionSetting {
    /// « Opus 5.5 », as Claude Code says it.
    Model(String),
    /// `xhigh`.
    Effort(String),
    Ultracode(bool),
}

/// Text blocks of a user line that are context the editor attached, not the prompt.
const CONTEXT_TAGS: &[&str] = &[
    "ide_opened_file",
    "ide_selection",
    "ide_diagnostics",
    "system-reminder",
];
/// A user line starting with one of these is a slash command, its output, a note from Claude
/// Code, or a message another session or an agent sent: not a prompt of the user's.
const NOT_A_PROMPT: &[&str] = &[
    "<cross-session-message",
    "<agent-message",
    "Another Claude session sent a message:",
    "<command-name>",
    "<command-message>",
    "<command-args>",
    "<local-command-",
    "<task-notification>",
    "<bash-input>",
    "<bash-stdout>",
    "<bash-stderr>",
    "<user-prompt-submit-hook>",
    "Caveat: The messages below",
];
const INTERRUPTED: &str = "[Request interrupted by user";
/// What a prompt made only of images reads.
pub const IMAGE_ONLY_PROMPT: &str = "Image jointe.";

impl Line {
    /// The model that wrote this answer of the main conversation (not a subagent's, nor a line
    /// Claude Code wrote itself).
    pub fn model(&self) -> Option<&str> {
        if self.sidechain || self.kind.as_deref() != Some("assistant") {
            return None;
        }
        self.message
            .as_ref()?
            .model
            .as_deref()
            .filter(|m| !m.is_empty() && !m.starts_with('<'))
    }

    /// The effort of a line of the main conversation.
    pub fn main_effort(&self) -> Option<&str> {
        if self.sidechain {
            return None;
        }
        self.effort.as_deref().filter(|e| !e.is_empty())
    }

    /// What `/model` or `/effort` answered in the conversation: the model or the effort from
    /// there on, before an answer tells.
    pub fn session_setting(&self) -> Option<SessionSetting> {
        if self.sidechain
            || self.kind.as_deref() != Some("system")
            || self.subtype.as_deref() != Some("local_command")
        {
            return None;
        }
        let said = self
            .content
            .as_deref()?
            .trim()
            .strip_prefix("<local-command-stdout>")?;
        if let Some(rest) = said.strip_prefix("Set model to ") {
            // « `Opus 5.5 (default)` for this session only »; in bold in a terminal.
            let rest = without_styles(rest).replace('`', "");
            let name = rest.split(" for this").next()?.split(" and saved").next()?;
            let name = name.trim().trim_end_matches(" (default)");
            return (!name.is_empty()).then(|| SessionSetting::Model(name.to_string()));
        }
        if let Some(rest) = said.strip_prefix("Set effort level to ") {
            let level = rest.split([' ', ':', '<']).next()?;
            return (!level.is_empty()).then(|| SessionSetting::Effort(level.to_string()));
        }
        if said.starts_with("Ultracode on") {
            return Some(SessionSetting::Ultracode(true));
        }
        said.starts_with("Ultracode off")
            .then_some(SessionSetting::Ultracode(false))
    }

    /// Decodes one line; `None` for anything that is not a JSON object.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let bytes = trim_ascii(bytes);
        if bytes.first() != Some(&b'{') {
            return None;
        }
        serde_json::from_slice(bytes).ok()
    }

    /// The line of a subagent's own file, as a line of the conversation it is: what the agent
    /// that started it tells it later reads as a prompt.
    pub(crate) fn of_agent(mut self) -> Self {
        const COORDINATOR: &str = "coordinator";
        const OPEN: &str = "The coordinator sent a message while you were working:";
        const CLOSE: &str = "\n\nAddress this before compl";
        let human = || Some("human".to_string());
        self.sidechain = false;
        if self.origin.as_deref() == Some(COORDINATOR) {
            self.origin = human();
            self.meta = false;
            if let Some(Message {
                content: Content::Text(text),
                ..
            }) = &mut self.message
                && let Some(said) = text.strip_prefix(OPEN)
            {
                let said = said.rsplit_once(CLOSE).map_or(said, |(said, _)| said);
                *text = said.trim().to_string();
            }
        }
        if let Some(attachment) = &mut self.attachment
            && attachment.origin.as_deref() == Some(COORDINATOR)
        {
            attachment.origin = human();
        }
        self
    }

    /// When the line was written, in milliseconds.
    pub fn at(&self) -> Option<i64> {
        self.timestamp.as_deref().and_then(parse_timestamp)
    }

    /// The images the user joined to a prompt (pasted in the editor), in order: each one's
    /// media type (`image/png`) and its bytes in base64. Empty for any other line.
    pub fn prompt_images(&self) -> Vec<(&str, &str)> {
        if self.sidechain || self.kind.as_deref() != Some("user") {
            return Vec::new();
        }
        self.blocks()
            .iter()
            .filter(|b| b.kind.as_deref() == Some("image"))
            .filter_map(|b| {
                let source = b.source.as_ref()?;
                (source.get("type")?.as_str()? == "base64").then_some(())?;
                Some((
                    source.get("media_type")?.as_str()?,
                    source.get("data")?.as_str()?,
                ))
            })
            .collect()
    }

    /// The results this line sends back to Claude, one per tool call it answers.
    pub fn tool_outputs(&self) -> Vec<ToolOutput> {
        if self.sidechain || self.kind.as_deref() != Some("user") {
            return Vec::new();
        }
        let results: Vec<&Block> = self
            .blocks()
            .iter()
            .filter(|b| b.kind.as_deref() == Some("tool_result"))
            .collect();
        let kept = self.tool_use_result.as_ref();
        results
            .iter()
            .filter_map(|block| {
                let tool_use_id = block.tool_use_id.clone()?;
                // A command's own output when Claude Code kept it (one result per line then).
                let printed = kept.filter(|_| results.len() == 1).and_then(|r| {
                    let out = r.stdout.as_deref().unwrap_or_default();
                    let err = r.stderr.as_deref().unwrap_or_default();
                    (r.stdout.is_some() || r.stderr.is_some()).then(|| {
                        match (out.trim_end().is_empty(), err.trim_end().is_empty()) {
                            (false, false) => format!("{}\n{}", out.trim_end(), err.trim_end()),
                            (true, false) => err.trim_end().to_string(),
                            _ => out.trim_end().to_string(),
                        }
                    })
                });
                let text = printed.unwrap_or_else(|| block_text(&block.content));
                let patch = kept
                    .filter(|_| results.len() == 1)
                    .map(|r| r.patch.clone())
                    .unwrap_or_default();
                Some(ToolOutput {
                    tool_use_id,
                    text,
                    is_error: block.is_error,
                    patch,
                })
            })
            .collect()
    }

    pub fn entry(&self) -> Option<Entry> {
        if self.sidechain {
            return None;
        }
        match self.kind.as_deref()? {
            "user" => self.user_entry(),
            "assistant" => Some(self.assistant_entry()),
            _ => None,
        }
    }

    /// A message the user typed while Claude worked, when Claude Code hands it over during the
    /// turn: an `attachment` line (`queued_command`) and not a `user` line. Cleaned like a
    /// prompt; `None` for what the user did not type (a task's notification, a command).
    pub fn queued_prompt(&self) -> Option<String> {
        if self.sidechain || self.kind.as_deref() != Some("attachment") {
            return None;
        }
        let attachment = self.attachment.as_ref()?;
        if attachment.kind.as_deref() != Some("queued_command")
            || attachment
                .origin
                .as_deref()
                .is_some_and(|kind| kind != "human")
        {
            return None;
        }
        let text = match attachment.prompt.as_ref()? {
            Value::String(text) => without_context(text),
            Value::Array(blocks) => blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .map(without_context)
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n"),
            _ => return None,
        };
        if NOT_A_PROMPT.iter().any(|marker| text.starts_with(marker)) {
            return None;
        }
        let text = without_leading_blocks(&text);
        (!text.is_empty()).then_some(text)
    }

    /// The images pasted into a prompt line (`image` blocks).
    pub fn image_count(&self) -> usize {
        self.blocks()
            .iter()
            .filter(|b| b.kind.as_deref() == Some("image"))
            .count()
    }

    /// The texts of the line as written, context tags included: the text itself, or its text
    /// blocks.
    pub fn raw_texts(&self) -> Vec<&str> {
        match self.message.as_ref().map(|m| &m.content) {
            Some(Content::Text(text)) => vec![text.as_str()],
            Some(Content::Blocks(blocks)) => blocks
                .iter()
                .filter(|b| b.kind.as_deref() == Some("text"))
                .filter_map(|b| b.text.as_deref())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn blocks(&self) -> &[Block] {
        match self.message.as_ref().map(|m| &m.content) {
            Some(Content::Blocks(blocks)) => blocks,
            _ => &[],
        }
    }

    fn user_entry(&self) -> Option<Entry> {
        let blocks = self.blocks();
        if self.tool_use_result.is_some()
            || blocks
                .iter()
                .any(|b| b.kind.as_deref() == Some("tool_result"))
        {
            return Some(Entry::ToolResult);
        }
        if self.meta || self.compact_summary || self.transcript_only {
            return None;
        }
        if self.origin.as_deref().is_some_and(|kind| kind != "human")
            || self.prompt_source.as_deref() == Some("system")
        {
            return None;
        }
        // The blocks joined first: a tool's block (`<browser_instruction>`) often comes as a
        // text block of its own, before the prompt's.
        let (text, images) = match self.message.as_ref().map(|m| &m.content) {
            Some(Content::Text(text)) => (without_context(text), 0),
            Some(Content::Blocks(blocks)) => {
                let texts: Vec<String> = blocks
                    .iter()
                    .filter(|b| b.kind.as_deref() == Some("text"))
                    .filter_map(|b| b.text.as_deref())
                    .map(without_context)
                    .filter(|t| !t.is_empty())
                    .collect();
                let images = blocks
                    .iter()
                    .filter(|b| b.kind.as_deref() == Some("image"))
                    .count();
                (texts.join("\n\n"), images)
            }
            _ => (String::new(), 0),
        };
        if text.starts_with(INTERRUPTED) {
            return Some(Entry::Interrupted);
        }
        if NOT_A_PROMPT.iter().any(|marker| text.starts_with(marker)) {
            return None;
        }
        let text = without_leading_blocks(&text);
        if text.is_empty() {
            return (images > 0).then(|| Entry::Prompt {
                text: IMAGE_ONLY_PROMPT.to_string(),
            });
        }
        Some(Entry::Prompt { text })
    }

    fn assistant_entry(&self) -> Entry {
        let mut texts = Vec::new();
        let mut tools = Vec::new();
        match self.message.as_ref().map(|m| &m.content) {
            Some(Content::Text(text)) if !text.trim().is_empty() => texts.push(text.clone()),
            Some(Content::Blocks(blocks)) => {
                for block in blocks {
                    match block.kind.as_deref() {
                        Some("text") => {
                            if let Some(text) =
                                block.text.as_deref().filter(|t| !t.trim().is_empty())
                            {
                                texts.push(text.to_string());
                            }
                        }
                        Some("tool_use") | Some("server_tool_use") => tools.push(ToolCall {
                            name: block.name.clone().unwrap_or_default(),
                            input: block.input.clone().unwrap_or(Value::Null),
                            id: block.id.clone(),
                        }),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        let finished = match self.message.as_ref().and_then(|m| m.stop_reason.as_deref()) {
            Some("end_turn" | "stop_sequence") => Some(true),
            Some(_) => Some(false),
            None => None,
        };
        Entry::Assistant {
            texts,
            tools,
            finished,
            error: self.api_error,
        }
    }
}

/// A prompt without the context tags the editor adds around it (opened file, selection),
/// nor the blocks a tool puts in front of it (`<browser_instruction>…</browser_instruction>`).
/// Unchanged when nothing would be left.
pub fn clean_prompt(text: &str) -> String {
    without_leading_blocks(&without_context(text))
}

/// A prompt as a hook hands it (`UserPromptSubmit`), cleaned as a transcript's prompt: `None`
/// for a slash command, its output, a note from Claude Code (`<task-notification>`…), or a text
/// made only of blocks.
pub fn typed_prompt(text: &str) -> Option<String> {
    let text = without_context(text);
    if text.starts_with(INTERRUPTED) || NOT_A_PROMPT.iter().any(|m| text.starts_with(m)) {
        return None;
    }
    let text = without_leading_blocks(&text);
    (!text.is_empty() && leading_block(&text).is_none()).then_some(text)
}

/// Without a terminal's styles (`ESC[1m`…).
fn without_styles(text: &str) -> String {
    let mut parts = text.split('\u{1b}');
    let mut plain = parts.next().unwrap_or_default().to_string();
    for part in parts {
        plain.push_str(part.split_once('m').map_or("", |(_, after)| after));
    }
    plain
}

/// Without the editor's context tags, wherever they are.
fn without_context(text: &str) -> String {
    let mut text = without_paste_tags(text);
    for tag in CONTEXT_TAGS {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        while let Some(start) = text.find(&open) {
            let Some(end) = text[start..].find(&close) else {
                break;
            };
            text.replace_range(start..start + end + close.len(), "");
        }
    }
    text.trim().to_string()
}

/// Pasted text keeps its words, not its wrapper: `<pasted_content id="412f">…</pasted_content>`
/// (as Claude Code sends a long paste, its closing tag with the same `id` in its terminal) becomes
/// `…`.
fn without_paste_tags(text: &str) -> String {
    let mut text = text.to_string();
    for tag in ["<pasted_content", "</pasted_content"] {
        while let Some(start) = text.find(tag) {
            let Some(end) = text[start..].find('>') else {
                break;
            };
            text.replace_range(start..start + end + 1, "");
        }
    }
    text
}

/// Without the `<name>…</name>` blocks at the start; unchanged when nothing would be left.
fn without_leading_blocks(text: &str) -> String {
    let mut rest = text.trim();
    while let Some(after) = leading_block(rest) {
        rest = after.trim_start();
    }
    if rest.is_empty() {
        text.trim().to_string()
    } else {
        rest.trim_end().to_string()
    }
}

/// What follows a `<name>…</name>` block at the very start of `text`, if there is one.
fn leading_block(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('<')?;
    let name_len = inner.find('>')?;
    let name = &inner[..name_len];
    let is_tag = !name.is_empty()
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !is_tag {
        return None;
    }
    let close = format!("</{name}>");
    let end = text.find(&close)?;
    Some(&text[end + close.len()..])
}

/// `2026-12-04T10:54:45.467Z` (or with an offset) in milliseconds since the Unix epoch.
pub fn parse_timestamp(text: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text.trim())
        .ok()
        .map(|t| t.timestamp_millis())
}

fn trim_ascii(bytes: &[u8]) -> &[u8] {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|b| !b.is_ascii_whitespace())
        .map_or(start, |i| i + 1);
    &bytes[start..end]
}

// Reading the start and the end of a file.

/// Calls `each` on the complete lines from the start of the file, reading at most `budget`
/// bytes, until it returns false.
pub fn lines_forward(path: &Path, budget: u64, mut each: impl FnMut(&[u8]) -> bool) {
    let Ok(file) = File::open(path) else {
        return;
    };
    let mut reader = BufReader::new(file.take(budget));
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                if !each(&line) {
                    return;
                }
            }
        }
    }
}

/// Calls `each(offset, line)` on the lines before `end`, last one first, reading at most
/// `budget` bytes, until it returns false. Returns the offset of the earliest line handed to
/// `each` (`end` when none was): reading on from there goes further back.
pub fn lines_backward(
    file: &mut File,
    end: u64,
    budget: u64,
    mut each: impl FnMut(u64, &[u8]) -> bool,
) -> u64 {
    const CHUNK: u64 = 256 * 1024;
    let mut position = end;
    let mut earliest = end;
    let mut read = 0u64;
    // The start of the line cut by the previous chunk: it continues further back.
    let mut carry: Vec<u8> = Vec::new();
    while position > 0 && read < budget {
        let size = CHUNK.min(position).min(budget - read);
        let start = position - size;
        let mut chunk = vec![0u8; size as usize];
        if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut chunk).is_err() {
            return earliest;
        }
        read += size;
        chunk.extend_from_slice(&carry);
        let mut line_end = chunk.len();
        // Every line after the first newline of the chunk is complete.
        while let Some(newline) = chunk[..line_end].iter().rposition(|b| *b == b'\n') {
            let line = &chunk[newline + 1..line_end];
            if !line.is_empty() {
                let offset = start + newline as u64 + 1;
                earliest = offset;
                if !each(offset, line) {
                    return earliest;
                }
            }
            line_end = newline;
        }
        carry = chunk[..line_end].to_vec();
        position = start;
    }
    if position == 0 && !carry.is_empty() {
        earliest = 0;
        each(0, &carry);
    }
    earliest
}

// Lenient decoding: a field of an unexpected type reads as absent instead of failing the line.

fn lenient_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    deserializer.deserialize_any(AnyVisitor(|value: Seen| match value {
        Seen::Str(text) => Some(text),
        _ => None,
    }))
}

fn lenient_flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    deserializer.deserialize_any(AnyVisitor(|value: Seen| matches!(value, Seen::Bool(true))))
}

/// The text of a `tool_result` block's content: the text itself, or its text blocks joined.
fn block_text(content: &Content) -> String {
    match content {
        Content::Text(text) => text.trim_end().to_string(),
        Content::Blocks(blocks) => blocks
            .iter()
            .filter(|b| b.kind.as_deref() == Some("text"))
            .filter_map(|b| b.text.as_deref())
            .collect::<Vec<_>>()
            .join("\n")
            .trim_end()
            .to_string(),
        Content::None => String::new(),
    }
}

/// `toolUseResult`: an object read for the fields the chat needs; any other value present
/// counts as a result without them.
fn lenient_tool_use_result<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ToolUseResult>, D::Error> {
    struct ResultVisitor;
    impl<'de> Visitor<'de> for ResultVisitor {
        type Value = Option<ToolUseResult>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a tool result")
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            ToolUseResult::deserialize(de::value::MapAccessDeserializer::new(map)).map(Some)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(Some(ToolUseResult::default()))
        }
        fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
            Ok(Some(ToolUseResult::default()))
        }
        fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
            Ok(Some(ToolUseResult::default()))
        }
        fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
            Ok(Some(ToolUseResult::default()))
        }
        fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
            Ok(Some(ToolUseResult::default()))
        }
        fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
            Ok(Some(ToolUseResult::default()))
        }
        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
    }
    deserializer.deserialize_any(ResultVisitor)
}

/// `structuredPatch`: the hunks that read well; anything else is dropped.
fn lenient_hunks<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Hunk>, D::Error> {
    Ok(hunks_of(&Value::deserialize(deserializer)?))
}

/// `bashEditDiff`: the files whose lines were kept, then those only named (`changedFiles`).
fn lenient_command_changes<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<FileChange>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    let list = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let mut changes: Vec<FileChange> = list("files")
        .filter_map(|file| {
            let hunks = hunks_of(file.get("hunks")?);
            let only = (hunks.len() == 1).then(|| &hunks[0]);
            Some(FileChange {
                path: file.get("filePath")?.as_str()?.to_string(),
                created: only.is_some_and(|h| h.old_start == 0 && h.old_lines == 0),
                deleted: only.is_some_and(|h| h.new_start == 0 && h.new_lines == 0),
                lines: patch_lines(&hunks),
            })
        })
        .collect();
    for path in list("changedFiles").filter_map(Value::as_str) {
        if !changes.iter().any(|c| c.path == path) {
            changes.push(FileChange {
                path: path.to_string(),
                ..FileChange::default()
            });
        }
    }
    Ok(changes)
}

fn hunks_of(value: &Value) -> Vec<Hunk> {
    let number = |hunk: &Value, key: &str| hunk.get(key).and_then(Value::as_u64).unwrap_or(0);
    value
        .as_array()
        .map(|hunks| {
            hunks
                .iter()
                .filter_map(|hunk| {
                    let lines = hunk
                        .get("lines")?
                        .as_array()?
                        .iter()
                        .filter_map(|l| l.as_str().map(str::to_string))
                        .collect();
                    Some(Hunk {
                        old_start: number(hunk, "oldStart"),
                        old_lines: number(hunk, "oldLines"),
                        new_start: number(hunk, "newStart"),
                        new_lines: number(hunk, "newLines"),
                        lines,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// `origin` is an object with a `kind`; anything else present counts as a kind of its own.
fn lenient_origin<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Null => None,
        Value::Object(map) => Some(
            map.get("kind")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        ),
        Value::String(text) => Some(text),
        _ => Some(String::new()),
    })
}

/// `attachment`: an object read for its kind and path (the file's content is skipped unread);
/// anything else reads as absent.
fn lenient_attachment<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<AttachmentRef>, D::Error> {
    struct AttachmentVisitor;
    impl<'de> Visitor<'de> for AttachmentVisitor {
        type Value = Option<AttachmentRef>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an attachment")
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            AttachmentRef::deserialize(de::value::MapAccessDeserializer::new(map)).map(Some)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }
        fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
    }
    deserializer.deserialize_any(AttachmentVisitor)
}

fn lenient_message<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Message>, D::Error> {
    struct MessageVisitor;
    impl<'de> Visitor<'de> for MessageVisitor {
        type Value = Option<Message>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a message")
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            Message::deserialize(de::value::MapAccessDeserializer::new(map)).map(Some)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }
        fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
            Ok(None)
        }
        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(None)
        }
    }
    deserializer.deserialize_any(MessageVisitor)
}

impl<'de> Deserialize<'de> for Content {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ContentVisitor;
        impl<'de> Visitor<'de> for ContentVisitor {
            type Value = Content;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("text or content blocks")
            }
            fn visit_str<E>(self, text: &str) -> Result<Content, E> {
                Ok(Content::Text(text.to_string()))
            }
            fn visit_string<E>(self, text: String) -> Result<Content, E> {
                Ok(Content::Text(text))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Content, A::Error> {
                let mut blocks = Vec::new();
                while let Some(block) = seq.next_element::<LenientBlock>()? {
                    blocks.extend(block.0);
                }
                Ok(Content::Blocks(blocks))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Content, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(Content::None)
            }
            fn visit_bool<E>(self, _: bool) -> Result<Content, E> {
                Ok(Content::None)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Content, E> {
                Ok(Content::None)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Content, E> {
                Ok(Content::None)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Content, E> {
                Ok(Content::None)
            }
            fn visit_unit<E>(self) -> Result<Content, E> {
                Ok(Content::None)
            }
        }
        deserializer.deserialize_any(ContentVisitor)
    }
}

/// A block that is not an object is dropped.
struct LenientBlock(Option<Block>);

impl<'de> Deserialize<'de> for LenientBlock {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BlockVisitor;
        impl<'de> Visitor<'de> for BlockVisitor {
            type Value = LenientBlock;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a content block")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<LenientBlock, A::Error> {
                Block::deserialize(de::value::MapAccessDeserializer::new(map))
                    .map(|b| LenientBlock(Some(b)))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<LenientBlock, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(LenientBlock(None))
            }
            fn visit_str<E>(self, _: &str) -> Result<LenientBlock, E> {
                Ok(LenientBlock(None))
            }
            fn visit_bool<E>(self, _: bool) -> Result<LenientBlock, E> {
                Ok(LenientBlock(None))
            }
            fn visit_i64<E>(self, _: i64) -> Result<LenientBlock, E> {
                Ok(LenientBlock(None))
            }
            fn visit_u64<E>(self, _: u64) -> Result<LenientBlock, E> {
                Ok(LenientBlock(None))
            }
            fn visit_f64<E>(self, _: f64) -> Result<LenientBlock, E> {
                Ok(LenientBlock(None))
            }
            fn visit_unit<E>(self) -> Result<LenientBlock, E> {
                Ok(LenientBlock(None))
            }
        }
        deserializer.deserialize_any(BlockVisitor)
    }
}

/// What a lenient field saw: scalars kept, containers skipped unread.
enum Seen {
    Str(String),
    Bool(bool),
    Null,
    Other,
}

struct AnyVisitor<F>(F);

impl<'de, T, F: FnOnce(Seen) -> T> Visitor<'de> for AnyVisitor<F> {
    type Value = T;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("any value")
    }
    fn visit_str<E>(self, text: &str) -> Result<T, E> {
        Ok((self.0)(Seen::Str(text.to_string())))
    }
    fn visit_string<E>(self, text: String) -> Result<T, E> {
        Ok((self.0)(Seen::Str(text)))
    }
    fn visit_bool<E>(self, value: bool) -> Result<T, E> {
        Ok((self.0)(Seen::Bool(value)))
    }
    fn visit_i64<E>(self, _: i64) -> Result<T, E> {
        Ok((self.0)(Seen::Other))
    }
    fn visit_u64<E>(self, _: u64) -> Result<T, E> {
        Ok((self.0)(Seen::Other))
    }
    fn visit_f64<E>(self, _: f64) -> Result<T, E> {
        Ok((self.0)(Seen::Other))
    }
    fn visit_unit<E>(self) -> Result<T, E> {
        Ok((self.0)(Seen::Null))
    }
    fn visit_none<E>(self) -> Result<T, E> {
        Ok((self.0)(Seen::Null))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<T, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok((self.0)(Seen::Other))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<T, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok((self.0)(Seen::Other))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    /// Synthetic transcript lines, shaped like Claude Code's (no real content).
    pub(crate) fn user(text: &str, at: &str) -> String {
        json!({"parentUuid": null, "isSidechain": false, "type": "user", "promptId": "p",
               "message": {"role": "user", "content": text}, "uuid": format!("u-{at}"),
               "timestamp": at, "userType": "external", "entrypoint": "claude-vscode",
               "cwd": "/w/app", "sessionId": "s1", "version": "2.1.336", "origin": {"kind": "human"},
               "promptSource": "sdk"})
        .to_string()
    }

    pub(crate) fn assistant(blocks: Value, stop: &str, at: &str) -> String {
        json!({"parentUuid": "x", "isSidechain": false, "type": "assistant",
               "message": {"id": format!("m-{at}"), "type": "message", "role": "assistant",
                           "model": "claude", "content": blocks, "stop_reason": stop},
               "uuid": format!("a-{at}"), "timestamp": at, "entrypoint": "claude-vscode",
               "cwd": "/w/app", "sessionId": "s1"})
        .to_string()
    }

    pub(crate) fn tool_result(at: &str) -> String {
        json!({"type": "user", "isSidechain": false, "uuid": format!("r-{at}"), "timestamp": at,
               "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t",
                           "content": "lots of output"}]},
               "toolUseResult": {"stdout": "lots of output"}, "cwd": "/w/app", "sessionId": "s1"})
        .to_string()
    }

    #[test]
    fn classifies_lines() {
        let entry = |text: &str| Line::parse(text.as_bytes()).and_then(|l| l.entry());
        assert_eq!(
            entry(&user("Ajoute l'export CSV", "2026-12-01T10:00:00.000Z")),
            Some(Entry::Prompt {
                text: "Ajoute l'export CSV".into()
            })
        );
        assert_eq!(
            entry(&tool_result("2026-12-01T10:00:01.000Z")),
            Some(Entry::ToolResult)
        );
        let answer = entry(&assistant(
            json!([{"type": "thinking", "thinking": "…", "signature": "x"},
                   {"type": "text", "text": "Fait."}]),
            "end_turn",
            "2026-12-01T10:00:02.000Z",
        ));
        assert_eq!(
            answer,
            Some(Entry::Assistant {
                texts: vec!["Fait.".into()],
                tools: vec![],
                finished: Some(true),
                error: false
            })
        );
        let call = entry(&assistant(
            json!([{"type": "tool_use", "id": "t", "name": "Bash", "input": {"command": "ls"}}]),
            "tool_use",
            "2026-12-01T10:00:03.000Z",
        ));
        assert!(
            matches!(call, Some(Entry::Assistant { finished: Some(false), ref tools, .. }) if tools[0].name == "Bash")
        );

        // Notes, commands, subagents and Claude Code's own records are no entry.
        for line in [
            json!({"type": "user", "isMeta": true, "message": {"content": "Caveat"}}),
            json!({"type": "user", "message": {"content": "<command-name>/clear</command-name>"}}),
            json!({"type": "user", "origin": {"kind": "task-notification"}, "message": {"content": "done"}}),
            json!({"type": "user", "promptSource": "system", "message": {"content": "x"}}),
            json!({"type": "user", "isCompactSummary": true, "message": {"content": "This session…"}}),
            json!({"type": "user", "isSidechain": true, "message": {"content": "sub"}}),
            json!({"type": "ai-title", "aiTitle": "x", "sessionId": "s1"}),
            json!({"type": "api-request", "params": {"messages": []}}),
        ] {
            assert_eq!(entry(&line.to_string()), None, "{line}");
        }
        assert_eq!(
            entry(&json!({"type": "user", "message": {"content": [{"type": "text", "text": "[Request interrupted by user]"}]}}).to_string()),
            Some(Entry::Interrupted)
        );
    }

    #[test]
    fn tolerates_unexpected_shapes() {
        // Fields of another type read as absent; the line still counts.
        let line = Line::parse(
            br#"{"type":"user","timestamp":12,"cwd":["x"],"isMeta":"no","origin":"human","message":{"content":[1,"x",{"type":"text","text":"Bonjour"},{"type":"image"}]}}"#,
        )
        .unwrap();
        assert_eq!(line.at(), None);
        assert_eq!(line.cwd, None);
        assert!(!line.meta);
        assert_eq!(line.origin.as_deref(), Some("human"));
        assert_eq!(
            line.entry(),
            Some(Entry::Prompt {
                text: "Bonjour".into()
            })
        );
        let line = Line::parse(
            br#"{"type":"user","origin":{"body":"x"},"message":{"content":"Bonjour"}}"#,
        )
        .unwrap();
        assert_eq!(line.entry(), None, "an origin without kind is not the user");
        let line = Line::parse(
            br#"{"type":"user","message":{"content":[{"type":"text","text":"Bonjour"},{"type":"image"}]}}"#,
        )
        .unwrap();
        assert_eq!(
            line.entry(),
            Some(Entry::Prompt {
                text: "Bonjour".into()
            })
        );
        let images =
            Line::parse(br#"{"type":"user","message":{"content":[{"type":"image"}]}}"#).unwrap();
        assert_eq!(
            images.entry(),
            Some(Entry::Prompt {
                text: IMAGE_ONLY_PROMPT.into()
            })
        );
        assert!(Line::parse(b"not json").is_none());
        assert!(Line::parse(b"[1,2]").is_none());
        assert!(Line::parse(br#"{"type":"assistant","message":"oops"}"#).is_some());
        assert!(
            Line::parse(br#"{"type":"user","message":{"content":{"weird":true}}}"#)
                .unwrap()
                .entry()
                .is_none()
        );
    }

    #[test]
    fn a_tool_block_before_the_prompt_is_not_the_prompt() {
        let line = Line::parse(
            br#"{"type":"user","origin":{"kind":"human"},"message":{"content":[{"type":"text","text":"<browser_instruction># Claude in Chrome\nTabs</browser_instruction>"},{"type":"text","text":"Commence le projet"}]}}"#,
        )
        .unwrap();
        assert_eq!(
            line.entry(),
            Some(Entry::Prompt {
                text: "Commence le projet".into()
            })
        );
        // A slash command stays out, even with its blocks one after the other.
        let command = Line::parse(
            br#"{"type":"user","message":{"content":"<command-name>/clear</command-name>\n<command-args></command-args>"}}"#,
        )
        .unwrap();
        assert_eq!(command.entry(), None);
    }

    #[test]
    fn cleans_the_editor_context() {
        assert_eq!(
            clean_prompt(
                "<ide_opened_file>The user opened src/a.rs</ide_opened_file>\nCorrige le test\n<system-reminder>x</system-reminder>"
            ),
            "Corrige le test"
        );
        assert_eq!(
            clean_prompt("<ide_selection>unclosed"),
            "<ide_selection>unclosed"
        );
        assert_eq!(
            clean_prompt(
                "<browser_instruction># Claude in Chrome\nUse the tabs</browser_instruction>\n\nAjoute le tri"
            ),
            "Ajoute le tri"
        );
        // A prompt that is only a block, or HTML in the middle, stays as written.
        assert_eq!(clean_prompt("<note>garde</note>"), "<note>garde</note>");
        assert_eq!(
            clean_prompt("Corrige <div>ici</div>"),
            "Corrige <div>ici</div>"
        );
    }

    #[test]
    fn parses_timestamps() {
        assert_eq!(parse_timestamp("1970-01-01T00:00:01.500Z"), Some(1500));
        assert_eq!(parse_timestamp("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(parse_timestamp("hier"), None);
    }

    #[test]
    fn reads_lines_backward_across_chunks() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let long = "x".repeat(300 * 1024);
        let lines = ["first", long.as_str(), "third", "", "fifth"];
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        let size = file.as_file().metadata().unwrap().len();
        let mut seen = Vec::new();
        let earliest = lines_backward(file.as_file_mut(), size, u64::MAX, |offset, line| {
            seen.push((offset, String::from_utf8_lossy(line).len()));
            true
        });
        assert_eq!(earliest, 0);
        let lengths: Vec<usize> = seen.iter().map(|(_, len)| *len).collect();
        assert_eq!(lengths, vec![5, 5, long.len(), 5]);
        assert_eq!(seen.last().unwrap().0, 0);

        // Stopping early tells where to go on from.
        let mut count = 0;
        let earliest = lines_backward(file.as_file_mut(), size, u64::MAX, |_, _| {
            count += 1;
            count < 2
        });
        let third = (6 + long.len() + 1) as u64;
        assert_eq!(earliest, third);

        let mut forward = Vec::new();
        lines_forward(file.path(), 1024, |line| {
            forward.push(line.len());
            true
        });
        assert_eq!(forward, vec![6, 1024 - 6]);
    }

    #[test]
    fn a_paste_keeps_its_words_not_its_tags() {
        let line = Line::parse(
            br#"{"type":"user","message":{"content":"<pasted_content id=\"412f\">\nLes r\u00f4les du portail\n</pasted_content id=\"412f\">\n\nQuel r\u00f4le faut-il ?"}}"#,
        )
        .unwrap();
        assert_eq!(
            line.entry(),
            Some(Entry::Prompt {
                text: "Les rôles du portail\n\n\nQuel rôle faut-il ?".into()
            })
        );
    }

    #[test]
    fn reads_a_message_typed_while_claude_worked() {
        let queued = |attachment: Value| {
            Line::parse(
                json!({"type": "attachment", "attachment": attachment, "timestamp": "2026-12-09T17:09:04.420Z"})
                    .to_string()
                    .as_bytes(),
            )
            .unwrap()
            .queued_prompt()
        };
        assert_eq!(
            queued(
                json!({"type": "queued_command", "origin": {"kind": "human"},
                          "prompt": [{"type": "text", "text": "Et les filtres ?"}]})
            ),
            Some("Et les filtres ?".to_string())
        );
        assert_eq!(
            queued(json!({"type": "queued_command", "prompt": "Et les filtres ?"})),
            Some("Et les filtres ?".to_string()),
            "older Claude Code: a string, no origin"
        );
        assert_eq!(
            queued(
                json!({"type": "queued_command", "origin": {"kind": "task-notification"},
                          "prompt": "done"})
            ),
            None
        );
        assert_eq!(
            queued(
                json!({"type": "queued_command", "prompt": "<task-notification>x</task-notification>"})
            ),
            None
        );
        assert_eq!(queued(json!({"type": "file", "filename": "/w/a.rs"})), None);
    }
}
