//! The chat (⌘K): the conversations of the week, and the last messages of one, read from its
//! transcript. The words are the core's, in French, so every interface shows the same.
//!
//! Messages are read from the end of the file, as far back as needed for the number asked,
//! and kept per file: the next read only decodes what was appended since.

use crate::chat_tools::images::{self, ChatFile, ChatImage};
use crate::model::{AgentKind, SessionState, Snapshot};
use crate::present;
use crate::transcript::format::Format;
use crate::transcript::scan::preview_line;
use crate::transcript::{
    Entry, Hunk, IMAGE_ONLY_PROMPT, Line, SessionSetting, ToolCall, ToolOutput, lines_backward,
};
use crate::util::{first_line, truncate};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// A conversation without a first prompt yet.
pub fn untitled() -> &'static str {
    tr!("Session sans titre")
}
const TITLE_CHARS: usize = 80;
/// Longest prompt kept as is; longer ones end with « … ».
const PROMPT_CHARS: usize = 8_000;
const ANSWER_CHARS: usize = 20_000;
const TOOL_LINE_CHARS: usize = 100;
const TOOL_DETAIL_CHARS: usize = 2_000;
/// At most this much of a file is read per call, going back for older messages.
const READ_BUDGET: u64 = 32 * 1024 * 1024;
/// A tool's output in the chat: its first lines, then how many more.
const OUTPUT_LINES: usize = 200;
const OUTPUT_CHARS: usize = 16_000;
/// An edit's lines in the chat.
const DIFF_LINES: usize = 400;
/// Results kept per file (their messages may be read later, going back).
const CACHED_OUTPUTS: usize = 4_000;
const CACHED_FILES: usize = 8;
const CACHED_MESSAGES: usize = 2_000;

/// A conversation in the chat's list.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversation {
    pub session_id: String,
    /// `None` when no workspace shown covers the session.
    pub workspace_id: Option<i64>,
    /// The workspace's name, « Ponctuelle » or « Non classé ».
    pub workspace_name: String,
    /// No workspace covers it and the user set it apart (`one_off`).
    pub one_off: bool,
    /// The name Claude Code shows (`session_names`), else the first prompt, one line, or
    /// « Session sans titre ».
    pub title: String,
    pub state: SessionState,
    pub state_label: String,
    /// The last prompt or answer, one line.
    pub last_message: Option<String>,
    pub last_activity_at: i64,
    /// The user's last message (the session's start before the first one known): what the
    /// list is ordered by, and the time it shows.
    pub last_prompt_at: i64,
    pub in_editor: bool,
    /// `~/…` under the home folder.
    pub folder: String,
    /// The workspace's callsign (« COO·TOURNÉES »), or the folder's for « Non classé ».
    pub callsign: String,
    /// Pinned in Mirador (`pins`): listed first, under « Épinglées ».
    pub pinned: bool,
    /// An answer of it is bookmarked, in Mirador or in Claude Code (`bookmarks`).
    pub bookmarked: bool,
    /// How freely it works, as Claude Code last told.
    pub mode: Option<crate::model::PermissionMode>,
    /// The tool it is held with.
    pub agent: AgentKind,
}

/// « Opus 5.5 » for `claude-opus-5-5`, « Haiku 4.5 » for `claude-haiku-4-5-20251001`,
/// « Sonnet 5.5 (1M) » for `claude-sonnet-5-5[1m]`; « Kimi K3 »
/// for a model of the API mode; the id itself when it reads otherwise.
pub fn model_label(id: &str) -> String {
    let id = id.trim();
    let (base, suffix) = match id.strip_suffix("[1m]") {
        Some(base) => (base, " (1M)"),
        None => (id, ""),
    };
    // Another maker's (`gpt-5.5-codex`) is named as it is everywhere else.
    let Some(name) = base.strip_prefix("claude-") else {
        return crate::session_accounts::model_name(id)
            .unwrap_or(id)
            .to_string();
    };
    let mut parts = name.split('-');
    let family = parts.next().unwrap_or_default();
    let version: Vec<&str> = parts
        .take_while(|p| !p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if family.is_empty() || !family.chars().all(|c| c.is_ascii_alphabetic()) || version.is_empty() {
        return id.to_string();
    }
    let mut chars = family.chars();
    let family: String = chars
        .next()
        .map(|c| c.to_ascii_uppercase())
        .into_iter()
        .chain(chars)
        .collect();
    format!("{family} {}{suffix}", version.join("."))
}

/// « effort très élevé » for `xhigh`.
pub fn effort_label(effort: &str) -> String {
    match effort {
        "low" => tr!("effort faible").to_string(),
        "medium" => tr!("effort moyen").to_string(),
        "high" => tr!("effort élevé").to_string(),
        "xhigh" => tr!("effort très élevé").to_string(),
        "max" => tr!("effort max").to_string(),
        other => tr!("effort {0}", other),
    }
}

/// « Opus 5.5 · effort très élevé », either half alone, or `None`.
pub fn model_line(model: Option<&str>, effort: Option<&str>) -> Option<String> {
    let parts: Vec<String> = model
        .map(model_label)
        .into_iter()
        .chain(effort.map(effort_label))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The sessions of the snapshot (the last 7 days): what waits first, then by the user's last
/// message (`present::session_order`). `preview`: the last prompt or answer of a session, when
/// its transcript was read.
pub fn list(snapshot: &Snapshot, preview: impl Fn(&str) -> Option<String>) -> Vec<Conversation> {
    let sessions: Vec<_> = crate::present::session_order(&snapshot.sessions)
        .into_iter()
        .map(|i| &snapshot.sessions[i])
        .collect();
    sessions
        .into_iter()
        .map(|session| {
            let workspace = snapshot.workspace(session.workspace_id);
            Conversation {
                session_id: session.session_id.clone(),
                workspace_id: workspace.map(|w| w.id),
                workspace_name: present::project_name(snapshot, session).to_string(),
                one_off: snapshot.is_one_off(session),
                title: session
                    .title
                    .as_deref()
                    .map(|t| first_line(t, TITLE_CHARS))
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| untitled().to_string()),
                state: session.state,
                state_label: session.state.label().to_string(),
                last_message: preview(&session.session_id)
                    .or_else(|| session.summary.as_deref().and_then(preview_line)),
                last_activity_at: session.last_activity_at,
                last_prompt_at: session.order_at(),
                in_editor: session.entrypoint.as_deref() == Some("claude-vscode"),
                folder: present::tilde(&session.cwd.to_string_lossy()),
                callsign: match workspace {
                    Some(w) => present::callsign(&w.name, w.client.as_deref()),
                    None => present::callsign(
                        &session
                            .cwd
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        None,
                    ),
                },
                pinned: snapshot.is_pinned(&session.session_id),
                bookmarked: snapshot.is_bookmarked(&session.session_id),
                mode: session.mode,
                agent: session.agent,
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
    /// A tool Claude called, in one short line.
    Tool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatMessage {
    /// Stable across reads: the line's id in the transcript, and the block's rank.
    pub id: String,
    pub role: ChatRole,
    /// Markdown for the user and Claude; for a tool, « Bash · npm test ».
    pub text: String,
    /// For a tool: the whole command, the full path.
    pub detail: Option<String>,
    /// Milliseconds; 0 when the line does not tell.
    pub at: i64,
    /// For a tool: its call's id, which its result names.
    pub tool_use_id: Option<String>,
    /// For a tool: what it printed or sent back (its first lines); `None` until its result is
    /// in the transcript.
    pub output: Option<String>,
    pub output_error: bool,
    /// For an edit: its lines, each starting with `+`, `-` or ` `; a hunk starts with `@@`.
    pub diff: Vec<String>,
    pub added: u32,
    pub removed: u32,
    /// For a tool: its name as Claude Code shows it (`Read`, `Bash`, `navigate (chrome)`).
    pub tool_name: Option<String>,
    /// For a tool: what it worked on, short (`src/main.rs`, `npm test`).
    pub tool_target: Option<String>,
    /// For a command: what it does, in Claude's words (« Run the unit tests »), as Claude Code
    /// shows it; the command itself is in `tool_target` and `detail`.
    pub tool_description: Option<String>,
    /// For a tool with its result: « 182 lignes » for a read, « code 0 » for a command.
    pub tool_meta: Option<String>,
    /// For the user: the images joined to the message (pasted, or mentioned with `@`).
    pub images: Vec<ChatImage>,
    /// For the user: the other files joined to the message.
    pub files: Vec<ChatFile>,
}

impl ChatMessage {
    fn new(id: String, role: ChatRole, text: String, detail: Option<String>, at: i64) -> Self {
        Self {
            id,
            role,
            text,
            detail,
            at,
            tool_use_id: None,
            output: None,
            output_error: false,
            diff: Vec::new(),
            added: 0,
            removed: 0,
            tool_name: None,
            tool_target: None,
            tool_description: None,
            tool_meta: None,
            images: Vec::new(),
            files: Vec::new(),
        }
    }

    /// With its result: the output, and the edit's patch when Claude Code kept it.
    fn with_output(mut self, output: &ToolOutput) -> Self {
        self.output = Some(cut_output(&output.text));
        self.output_error = output.is_error;
        self.tool_meta = tool_meta(self.tool_name.as_deref(), output);
        if !output.patch.is_empty() {
            self.set_diff(patch_lines(&output.patch));
        }
        self
    }

    fn set_diff(&mut self, mut lines: Vec<String>) {
        self.added = lines.iter().filter(|l| l.starts_with('+')).count() as u32;
        self.removed = lines.iter().filter(|l| l.starts_with('-')).count() as u32;
        if lines.len() > DIFF_LINES {
            let more = lines.len() - DIFF_LINES;
            lines.truncate(DIFF_LINES);
            lines.push(format!(
                "@@ … {}",
                trn!(more, "{0} ligne de plus", "{0} lignes de plus")
            ));
        }
        self.diff = lines;
    }
}

/// The first lines of a tool's output, then « … N lignes de plus ».
fn cut_output(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut kept = lines[..lines.len().min(OUTPUT_LINES)].join("\n");
    let mut cut = lines.len().saturating_sub(OUTPUT_LINES);
    if kept.chars().count() > OUTPUT_CHARS {
        kept = kept.chars().take(OUTPUT_CHARS).collect();
        cut = cut.max(1);
    }
    if cut > 0 {
        kept.push_str(&format!(
            "\n… {}",
            trn!(cut, "{0} ligne de plus", "{0} lignes de plus")
        ));
    }
    kept
}

/// What a tool's result says in a word: « 182 lignes » for a read, « code 0 » for a command
/// (« code 1 » when it failed with that code).
fn tool_meta(name: Option<&str>, output: &ToolOutput) -> Option<String> {
    match name? {
        "Read" if !output.is_error => {
            let lines = output.text.lines().count();
            (lines > 0).then(|| trn!(lines, "{0} ligne", "{0} lignes"))
        }
        "Bash" if !output.is_error => Some(tr!("code {0}", 0)),
        "Bash" => {
            let code = output
                .text
                .trim_start()
                .strip_prefix("Exit code ")
                .map(|rest| {
                    rest.chars()
                        .take_while(char::is_ascii_digit)
                        .collect::<String>()
                })
                .filter(|code| !code.is_empty());
            Some(match code {
                Some(code) => tr!("code {0}", code),
                None => tr!("erreur").to_string(),
            })
        }
        _ => None,
    }
}

/// The line numbers of an edit's lines, from its hunks' headers: the new file's for the lines
/// kept and added, the old file's for the lines removed; `None` where the edit does not tell
/// (an edit read from the call, a header).
pub fn diff_numbers(lines: &[String]) -> Vec<Option<u64>> {
    let mut old: Option<u64> = None;
    let mut new: Option<u64> = None;
    lines
        .iter()
        .map(|line| {
            if line.starts_with("@@") {
                let (o, n) = hunk_starts(line).unzip();
                old = o;
                new = n;
                return None;
            }
            let (counter, other) = match line.chars().next() {
                Some('-') => (&mut old, None),
                Some('+') => (&mut new, None),
                _ => (&mut new, Some(&mut old)),
            };
            let number = *counter;
            if let Some(n) = counter.as_mut() {
                *n += 1;
            }
            if let Some(Some(o)) = other {
                *o += 1;
            }
            number
        })
        .collect()
}

/// Where each line of an edit is in the new file: a removed line is where the next one kept
/// went. For opening the editor there.
pub fn diff_positions(lines: &[String]) -> Vec<Option<u64>> {
    let mut new: Option<u64> = None;
    lines
        .iter()
        .map(|line| {
            if line.starts_with("@@") {
                new = hunk_starts(line).map(|(_, n)| n);
                return new;
            }
            let position = new;
            if !line.starts_with('-') {
                new = new.map(|n| n + 1);
            }
            position
        })
        .collect()
}

/// `@@ -12,4 +12,5 @@` → (12, 12).
pub(crate) fn hunk_starts(header: &str) -> Option<(u64, u64)> {
    let mut parts = header.trim_start_matches('@').split_whitespace();
    let old = parts.next()?.strip_prefix('-')?;
    let new = parts.next()?.strip_prefix('+')?;
    let start = |range: &str| range.split(',').next()?.parse().ok();
    Some((start(old)?, start(new)?))
}

/// A patch's lines, each hunk under its `@@ -a,b +c,d @@` header.
pub(crate) fn patch_lines(hunks: &[Hunk]) -> Vec<String> {
    let mut lines = Vec::new();
    for hunk in hunks {
        lines.push(format!(
            "@@ -{},{} +{},{} @@",
            hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
        ));
        lines.extend(hunk.lines.iter().cloned());
    }
    lines
}

/// An edit's lines from the call itself, before its result (or without a kept patch): the
/// lines both texts share at the start and the end as context, the others removed then added.
pub(crate) fn input_diff(call: &ToolCall) -> Vec<String> {
    let text = |key: &str| call.input.get(key).and_then(Value::as_str);
    match call.name.as_str() {
        "Edit" => replace_lines(
            text("old_string").unwrap_or(""),
            text("new_string").unwrap_or(""),
        ),
        "MultiEdit" => call
            .input
            .get("edits")
            .and_then(Value::as_array)
            .map(|edits| {
                edits
                    .iter()
                    .flat_map(|edit| {
                        let field = |key: &str| edit.get(key).and_then(Value::as_str).unwrap_or("");
                        let mut lines = vec!["@@".to_string()];
                        lines.extend(replace_lines(field("old_string"), field("new_string")));
                        lines
                    })
                    .collect()
            })
            .unwrap_or_default(),
        "Write" => text("content")
            .map(|content| content.lines().map(|l| format!("+{l}")).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn replace_lines(old: &str, new: &str) -> Vec<String> {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mut lines: Vec<String> = old[..prefix].iter().map(|l| format!(" {l}")).collect();
    lines.extend(
        old[prefix..old.len() - suffix]
            .iter()
            .map(|l| format!("-{l}")),
    );
    lines.extend(
        new[prefix..new.len() - suffix]
            .iter()
            .map(|l| format!("+{l}")),
    );
    lines.extend(old[old.len() - suffix..].iter().map(|l| format!(" {l}")));
    lines
}

/// The messages of one transcript line: a prompt, or Claude's words then its tool calls.
pub fn messages_of(line: &Line, offset: u64, cwd: Option<&Path>) -> Vec<ChatMessage> {
    let at = line.at().unwrap_or(0);
    let base = message_base(line, offset);
    let id = |index: usize| format!("{base}:{index}");
    // Typed while Claude worked: shown where Claude got it, in the middle of its turn.
    if let Some(text) = line.queued_prompt() {
        return vec![ChatMessage::new(
            id(0),
            ChatRole::User,
            truncate(&text, PROMPT_CHARS),
            None,
            at,
        )];
    }
    let Some(entry) = line.entry() else {
        return Vec::new();
    };
    match entry {
        Entry::Prompt { text } => vec![ChatMessage::new(
            id(0),
            ChatRole::User,
            truncate(&text, PROMPT_CHARS),
            None,
            at,
        )],
        Entry::Assistant { texts, tools, .. } => {
            let mut messages: Vec<ChatMessage> = texts
                .iter()
                .map(|text| {
                    (
                        ChatRole::Assistant,
                        truncate(text.trim(), ANSWER_CHARS),
                        None,
                        None,
                    )
                })
                .chain(tools.iter().map(|call| {
                    let (text, detail) = tool_words(call, cwd);
                    (ChatRole::Tool, text, detail, Some(call))
                }))
                .enumerate()
                .map(|(index, (role, text, detail, call))| {
                    let mut message = ChatMessage::new(id(index), role, text, detail, at);
                    if let Some(call) = call {
                        let (name, target) = tool_parts(call, cwd);
                        message.tool_name = Some(name);
                        message.tool_target = target;
                        message.tool_description = command_description(call);
                        message.tool_use_id = call.id.clone();
                        message.set_diff(input_diff(call));
                    }
                    message
                })
                .collect();
            messages.retain(|m| !m.text.is_empty());
            messages
        }
        Entry::ToolResult | Entry::Interrupted => Vec::new(),
    }
}

/// A prompt's message with its images: those pasted (written to `images_dir`, named after
/// the message), then those mentioned with `@`, and its files (their mentions leave the text).
fn with_images(
    mut messages: Vec<ChatMessage>,
    line: &Line,
    cwd: Option<&Path>,
    images_dir: Option<&Path>,
) -> Vec<ChatMessage> {
    let Some(message) = messages.first_mut().filter(|m| m.role == ChatRole::User) else {
        return messages;
    };
    if let Some(dir) = images_dir {
        for (index, (media_type, data)) in line.prompt_images().into_iter().enumerate() {
            let stem = format!("{}-{index}", message.id);
            message
                .images
                .extend(images::store_pasted(dir, &stem, media_type, data));
        }
    }
    let joined = images::joined(&message.text, cwd);
    message.images.extend(joined.images);
    message.files = joined.files;
    message.text = joined.text;
    // Only images: the placeholder text goes, the images say it.
    if !message.images.is_empty() && message.text == IMAGE_ONLY_PROMPT {
        message.text.clear();
    }
    messages
}

/// The start of the ids of a line's messages: the line's `uuid`, else its place in the file.
/// A message's id is this, `:`, then its rank in the line.
pub(crate) fn message_base(line: &Line, offset: u64) -> String {
    line.uuid
        .clone()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| format!("@{offset}"))
}

/// A tool as Claude Code's panel shows it: its name (`Read`, `Bash`; `get_issue (linear)` for
/// a server's tool) and what it worked on, short (`src/main.rs`, `npm test`).
pub fn tool_parts(call: &ToolCall, cwd: Option<&Path>) -> (String, Option<String>) {
    let name = match call
        .name
        .strip_prefix("mcp__")
        .and_then(|r| r.split_once("__"))
    {
        Some((server, tool)) => format!("{tool} ({server})"),
        None if call.name.is_empty() => tr!("Outil").to_string(),
        None => call.name.clone(),
    };
    let (line, _) = tool_words(call, cwd);
    let target = line
        .split_once(" · ")
        .map(|(_, short)| short.to_string())
        .filter(|s| !s.is_empty());
    (name, target)
}

/// What a command does, in the words Claude gave with it; `None` for the other tools (a
/// sub-agent's description is its target).
fn command_description(call: &ToolCall) -> Option<String> {
    if !matches!(call.name.as_str(), "Bash" | "PowerShell" | "Monitor") {
        return None;
    }
    let text = call.input.get("description").and_then(Value::as_str)?;
    Some(first_line(text, TOOL_LINE_CHARS)).filter(|t| !t.is_empty())
}

/// A tool call in one line, « Bash · npm test », and its detail (the whole command, the full
/// path).
pub fn tool_words(call: &ToolCall, cwd: Option<&Path>) -> (String, Option<String>) {
    let input = &call.input;
    let field = |key: &str| {
        input
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    };
    let path = |key: &str| field(key).map(|p| (short_path(p, cwd), Some(p.to_string())));
    let text =
        |key: &str| field(key).map(|v| (first_line(v, TOOL_LINE_CHARS), Some(v.to_string())));
    let (word, what): (String, Option<(String, Option<String>)>) = match call.name.as_str() {
        "Bash" => ("Bash".into(), text("command")),
        "Read" => (tr!("Lecture").into(), path("file_path")),
        "Edit" | "MultiEdit" => (tr!("Modification").into(), path("file_path")),
        "Write" => (tr!("Écriture").into(), path("file_path")),
        "NotebookEdit" => (tr!("Modification").into(), path("notebook_path")),
        "Grep" => (tr!("Recherche").into(), text("pattern")),
        "Glob" => (tr!("Recherche de fichiers").into(), text("pattern")),
        "WebFetch" => (tr!("Page web").into(), text("url")),
        "WebSearch" => (tr!("Recherche web").into(), text("query")),
        "Task" | "Agent" => (
            tr!("Sous-agent").into(),
            field("description").map(|d| (first_line(d, TOOL_LINE_CHARS), None)),
        ),
        "TodoWrite" => (tr!("Liste de tâches").into(), None),
        "AskUserQuestion" => (
            tr!("Question").into(),
            crate::answer::questions(input)
                .first()
                .map(|q| (first_line(&q.question, TOOL_LINE_CHARS), None)),
        ),
        "ExitPlanMode" => (tr!("Plan prêt").into(), text("plan")),
        "Skill" => ("Skill".into(), text("skill").or_else(|| text("command"))),
        "ToolSearch" => (tr!("Recherche d'outils").into(), text("query")),
        other => {
            let word = match other.strip_prefix("mcp__").and_then(|r| r.split_once("__")) {
                Some((server, tool)) => format!("{tool} ({server})"),
                None if other.is_empty() => tr!("Outil").to_string(),
                None => other.to_string(),
            };
            let detail = match input {
                Value::Null => None,
                Value::Object(map) if map.is_empty() => None,
                other => Some(other.to_string()),
            };
            (word, detail.map(|d| (String::new(), Some(d))))
        }
    };
    let (short, detail) = what.unwrap_or_default();
    let line = if short.is_empty() {
        word
    } else {
        format!("{word} · {short}")
    };
    (line, detail.map(|d| truncate(&d, TOOL_DETAIL_CHARS)))
}

/// A path relative to the session's folder when inside it, else `~/…`.
pub(crate) fn short_path(path: &str, cwd: Option<&Path>) -> String {
    if let Some(rest) = cwd.and_then(|cwd| Path::new(path).strip_prefix(cwd).ok()) {
        let rest = rest.to_string_lossy();
        if !rest.is_empty() {
            return rest.into_owned();
        }
    }
    present::tilde(path)
}

/// Reads conversations from their transcripts, keeping what was decoded per file.
#[derive(Default)]
pub struct MessageReader {
    /// Most recently read last.
    files: Vec<CachedFile>,
    /// Where the images pasted in prompts are written for the app to draw; `None`: not
    /// written (the prompts mentioning images with `@` still show them).
    images_dir: Option<PathBuf>,
    /// The interface's language when `files` were decoded: the tools' lines are written in it.
    language: Option<crate::i18n::Language>,
}

struct CachedFile {
    path: PathBuf,
    format: Format,
    modified_at: i64,
    /// Decoded from `start` (a line start) to `end` (just after a complete line).
    start: u64,
    end: u64,
    /// With the offset of their line, oldest first.
    messages: Vec<(u64, ChatMessage)>,
    /// The model and the effort of the latest line that tells.
    model: Option<String>,
    effort: Option<String>,
    /// Ultracode, as `/effort ultracode` last answered.
    ultracode: Option<bool>,
    /// The tools' results read so far, by call id: a result comes in a later line than its call.
    outputs: HashMap<String, ToolOutput>,
}

impl MessageReader {
    /// A reader that writes the images pasted in prompts to `images_dir`.
    pub fn with_images_dir(images_dir: PathBuf) -> Self {
        Self {
            files: Vec::new(),
            images_dir: Some(images_dir),
            language: None,
        }
    }

    /// The last `limit` messages of the transcript, oldest first. `cwd`: the session's folder,
    /// to show paths relative to it.
    pub fn read(
        &mut self,
        path: &Path,
        cwd: Option<&Path>,
        limit: usize,
    ) -> io::Result<Vec<ChatMessage>> {
        // « Langue » changed since: what was decoded is read again in the new one.
        let language = crate::i18n::current();
        if self.language.replace(language) != Some(language) {
            self.files.clear();
        }
        let meta = std::fs::metadata(path)?;
        let size = meta.len();
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        let mut file = File::open(path)?;
        let index = self.files.iter().position(|f| f.path == path);
        let mut cached = index
            .map(|i| self.files.remove(i))
            .filter(|f| {
                // Rewritten rather than appended to: start over.
                size > f.end || (size == f.end && modified_at == f.modified_at)
            })
            .filter(|f| size - f.end <= READ_BUDGET)
            .unwrap_or_else(|| {
                let end = complete_end(&mut file, size);
                CachedFile {
                    path: path.to_path_buf(),
                    format: Format::of(path),
                    modified_at,
                    start: end,
                    end,
                    messages: Vec::new(),
                    model: None,
                    effort: None,
                    ultracode: None,
                    outputs: HashMap::new(),
                }
            });
        let images_dir = self.images_dir.as_deref();
        cached.read_appended(&mut file, size, cwd, images_dir)?;
        cached.modified_at = modified_at;
        cached.read_back(&mut file, cwd, images_dir, limit);
        let excess = cached
            .messages
            .len()
            .saturating_sub(CACHED_MESSAGES.max(limit));
        if excess > 0 {
            cached.messages.drain(..excess);
            cached.start = cached.messages.first().map_or(cached.end, |(o, _)| *o);
        }
        cached.prune_outputs();
        let skip = cached.messages.len().saturating_sub(limit);
        let messages = cached.messages[skip..]
            .iter()
            .map(
                |(_, m)| match m.tool_use_id.as_ref().and_then(|id| cached.outputs.get(id)) {
                    Some(output) => m.clone().with_output(output),
                    None => m.clone(),
                },
            )
            .collect();
        self.files.push(cached);
        let excess = self.files.len().saturating_sub(CACHED_FILES);
        self.files.drain(..excess);
        Ok(messages)
    }

    /// Ultracode was turned on in the conversation, as far as `read` went and the transcript
    /// tells (the extension's own switch leaves no trace there).
    pub fn ultracode_of(&self, path: &Path) -> bool {
        self.files
            .iter()
            .find(|f| f.path == path)
            .and_then(|f| f.ultracode)
            .unwrap_or(false)
    }

    /// The model and the effort of the transcript's latest lines, as far as `read` went: the
    /// latest answer's, or what `/model` and `/effort` set since.
    pub fn model_of(&self, path: &Path) -> (Option<String>, Option<String>) {
        self.files
            .iter()
            .find(|f| f.path == path)
            .map_or((None, None), |f| (f.model.clone(), f.effort.clone()))
    }
}

impl CachedFile {
    /// Decodes the lines appended since the last read.
    fn read_appended(
        &mut self,
        file: &mut File,
        size: u64,
        cwd: Option<&Path>,
        images_dir: Option<&Path>,
    ) -> io::Result<()> {
        if size <= self.end {
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.end))?;
        let mut bytes = Vec::new();
        file.take(size - self.end).read_to_end(&mut bytes)?;
        let mut offset = self.end;
        let mut rest: &[u8] = &bytes;
        // Only complete lines: the last one may still be being written.
        while let Some(newline) = rest.iter().position(|b| *b == b'\n') {
            let line = &rest[..newline];
            for parsed in self.format.lines(line, offset) {
                // Newer than anything read before.
                if let Some(model) = parsed.model() {
                    self.model = Some(model.to_string());
                }
                if let Some(effort) = parsed.main_effort() {
                    self.effort = Some(effort.to_string());
                }
                match parsed.session_setting() {
                    Some(SessionSetting::Model(name)) => self.model = Some(name),
                    Some(SessionSetting::Effort(level)) => self.effort = Some(level),
                    Some(SessionSetting::Ultracode(on)) => self.ultracode = Some(on),
                    None => {}
                }
                for output in parsed.tool_outputs() {
                    self.outputs.insert(output.tool_use_id.clone(), output);
                }
                self.messages.extend(
                    with_images(messages_of(&parsed, offset, cwd), &parsed, cwd, images_dir)
                        .into_iter()
                        .map(|m| (offset, m)),
                );
            }
            offset += newline as u64 + 1;
            rest = &rest[newline + 1..];
        }
        self.end = offset;
        Ok(())
    }

    /// Goes back in the file until `limit` messages are known, or the budget is spent.
    fn read_back(
        &mut self,
        file: &mut File,
        cwd: Option<&Path>,
        images_dir: Option<&Path>,
        limit: usize,
    ) {
        if self.messages.len() >= limit || self.start == 0 {
            return;
        }
        let mut older: Vec<(u64, ChatMessage)> = Vec::new();
        let mut needed = limit - self.messages.len();
        // Older than what is known: only where nothing newer told.
        let (mut model, mut effort, mut ultracode) = (None, None, None);
        let mut outputs: Vec<ToolOutput> = Vec::new();
        let format = self.format;
        self.start = lines_backward(file, self.start, READ_BUDGET, |offset, bytes| {
            // Several lines of one record: the last first, as the records.
            for line in format.lines(bytes, offset).into_iter().rev() {
                outputs.extend(line.tool_outputs());
                if model.is_none() {
                    model = line.model().map(str::to_string);
                }
                if effort.is_none() {
                    effort = line.main_effort().map(str::to_string);
                }
                match line.session_setting() {
                    Some(SessionSetting::Model(name)) => model = model.take().or(Some(name)),
                    Some(SessionSetting::Effort(level)) => effort = effort.take().or(Some(level)),
                    Some(SessionSetting::Ultracode(on)) => ultracode = ultracode.or(Some(on)),
                    None => {}
                }
                let messages = with_images(messages_of(&line, offset, cwd), &line, cwd, images_dir);
                needed = needed.saturating_sub(messages.len());
                older.extend(messages.into_iter().rev().map(|m| (offset, m)));
            }
            needed > 0
        });
        older.reverse();
        older.append(&mut self.messages);
        self.messages = older;
        for output in outputs {
            // Newer results, read before, win.
            self.outputs
                .entry(output.tool_use_id.clone())
                .or_insert(output);
        }
        self.model = self.model.take().or(model);
        self.effort = self.effort.take().or(effort);
        self.ultracode = self.ultracode.or(ultracode);
    }
}

impl CachedFile {
    /// Keeps the results of the messages held, once there are too many.
    fn prune_outputs(&mut self) {
        if self.outputs.len() <= CACHED_OUTPUTS {
            return;
        }
        let held: std::collections::HashSet<&String> = self
            .messages
            .iter()
            .filter_map(|(_, m)| m.tool_use_id.as_ref())
            .collect();
        self.outputs.retain(|id, _| held.contains(id));
    }
}

/// Just after the last complete line of the file: a line still being written is left for the
/// next read.
fn complete_end(file: &mut File, size: u64) -> u64 {
    let mut last = [0u8; 1];
    if size == 0
        || file.seek(SeekFrom::Start(size - 1)).is_err()
        || file.read_exact(&mut last).is_err()
        || last[0] == b'\n'
    {
        return size;
    }
    // The last line is unfinished: stop before it.
    let mut start = None;
    lines_backward(file, size, READ_BUDGET, |offset, _| {
        start = Some(offset);
        false
    });
    start.unwrap_or(size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Session, Workspace, WorkspaceStatus};
    use crate::transcript::tests::{assistant, tool_result, user};
    use serde_json::json;
    use std::io::Write;

    fn call(name: &str, input: Value) -> ToolCall {
        ToolCall {
            name: name.into(),
            input,
            id: None,
        }
    }

    /// A command and its output, an edit and its patch: each call gets its result, read later
    /// in the file, and an edit counts its lines.
    #[test]
    fn tools_get_their_output_and_their_diff() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.jsonl");
        let lines = [
            json!({"type": "assistant", "uuid": "a1", "timestamp": "2026-12-01T10:00:00Z",
                   "message": {"role": "assistant", "content": [
                       {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "cargo test"}},
                       {"type": "tool_use", "id": "t2", "name": "Edit", "input": {
                           "file_path": "/w/app/src/lib.rs", "old_string": "fn a() {}\nfn b() {}", "new_string": "fn a() {}\nfn c() {}\nfn d() {}"}}]}}),
            json!({"type": "user", "uuid": "u1", "timestamp": "2026-12-01T10:00:05Z",
                   "toolUseResult": {"stdout": "running 3 tests\ntest result: ok", "stderr": "", "interrupted": false},
                   "message": {"role": "user", "content": [
                       {"type": "tool_result", "tool_use_id": "t1", "content": "running 3 tests\ntest result: ok"}]}}),
            json!({"type": "user", "uuid": "u2", "timestamp": "2026-12-01T10:00:06Z",
                   "toolUseResult": {"filePath": "/w/app/src/lib.rs", "originalFile": "huge", "structuredPatch": [
                       {"oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 3,
                        "lines": [" fn a() {}", "-fn b() {}", "+fn c() {}", "+fn d() {}"]}]},
                   "message": {"role": "user", "content": [
                       {"type": "tool_result", "tool_use_id": "t2", "content": [{"type": "text", "text": "Updated."}]}]}}),
        ];
        let mut file = std::fs::File::create(&path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        let messages = MessageReader::default()
            .read(&path, Some(Path::new("/w/app")), 10)
            .unwrap();
        let bash = messages
            .iter()
            .find(|m| m.tool_use_id.as_deref() == Some("t1"))
            .unwrap();
        assert_eq!(
            bash.output.as_deref(),
            Some("running 3 tests\ntest result: ok")
        );
        assert!(bash.diff.is_empty());
        let edit = messages
            .iter()
            .find(|m| m.tool_use_id.as_deref() == Some("t2"))
            .unwrap();
        assert_eq!(edit.output.as_deref(), Some("Updated."));
        assert_eq!(
            edit.diff[0], "@@ -1,2 +1,3 @@",
            "the kept patch wins over the input"
        );
        assert_eq!((edit.added, edit.removed), (2, 1));

        // Going back: only the last 1 message asked, then 3 — results read before still apply.
        let mut reader = MessageReader::default();
        assert_eq!(reader.read(&path, None, 1).unwrap().len(), 1);
        let all = reader.read(&path, None, 3).unwrap();
        assert!(
            all.iter()
                .any(|m| m.output.as_deref() == Some("running 3 tests\ntest result: ok"))
        );
    }

    #[test]
    fn numbers_the_lines_of_a_patch() {
        let lines: Vec<String> = [
            "@@ -12,4 +12,5 @@",
            " a",
            "-b",
            "+c",
            "+d",
            " e",
            "@@",
            "+f",
        ]
        .iter()
        .map(|l| l.to_string())
        .collect();
        assert_eq!(
            diff_numbers(&lines),
            vec![
                None,
                Some(12),
                Some(13),
                Some(13),
                Some(14),
                Some(15),
                None,
                None
            ]
        );
    }

    #[test]
    fn places_each_line_of_a_patch_in_the_new_file() {
        let lines: Vec<String> = [
            "@@ -12,4 +20,5 @@",
            " a",
            "-b",
            "-c",
            "+d",
            " e",
            "@@",
            "+f",
        ]
        .iter()
        .map(|l| l.to_string())
        .collect();
        assert_eq!(
            diff_positions(&lines),
            [
                Some(20),
                Some(20),
                Some(21),
                Some(21),
                Some(21),
                Some(22),
                None,
                None
            ]
        );
    }

    #[test]
    fn tools_as_the_panel_shows_them() {
        let cwd = Some(Path::new("/w/app"));
        assert_eq!(
            tool_parts(
                &call("Read", json!({"file_path": "/w/app/src/main.rs"})),
                cwd
            ),
            ("Read".into(), Some("src/main.rs".into()))
        );
        assert_eq!(
            tool_parts(&call("mcp__linear__get_issue", json!({"id": "ELO-1"})), cwd),
            ("get_issue (linear)".into(), None)
        );
        let output = |text: &str, is_error: bool| ToolOutput {
            tool_use_id: "t".into(),
            text: text.into(),
            is_error,
            patch: Vec::new(),
        };
        assert_eq!(
            tool_meta(Some("Read"), &output("a\nb\nc", false)).as_deref(),
            Some("3 lignes")
        );
        assert_eq!(
            tool_meta(Some("Bash"), &output("ok", false)).as_deref(),
            Some("code 0")
        );
        assert_eq!(
            tool_meta(Some("Bash"), &output("Exit code 2\nboom", true)).as_deref(),
            Some("code 2")
        );
        assert_eq!(tool_meta(Some("Grep"), &output("x", false)), None);
    }

    #[test]
    fn an_edit_without_its_result_shows_the_call() {
        let edit = ToolCall {
            name: "Edit".into(),
            input: json!({"old_string": "a\nb\nc", "new_string": "a\nB\nc"}),
            id: Some("t".into()),
        };
        assert_eq!(input_diff(&edit), [" a", "-b", "+B", " c"]);
        let write = ToolCall {
            name: "Write".into(),
            input: json!({"content": "x\ny"}),
            id: None,
        };
        assert_eq!(input_diff(&write), ["+x", "+y"]);
        assert_eq!(
            cut_output(&"l\n".repeat(OUTPUT_LINES + 5)).lines().last(),
            Some("… 5 lignes de plus")
        );
    }

    #[test]
    fn words_for_tools() {
        let cwd = Some(Path::new("/w/app"));
        assert_eq!(
            tool_words(
                &call(
                    "Bash",
                    json!({"command": "npm test\n  --watch", "description": "x"})
                ),
                cwd
            ),
            ("Bash · npm test".into(), Some("npm test\n  --watch".into()))
        );
        assert_eq!(
            tool_words(
                &call("Read", json!({"file_path": "/w/app/src/main.rs"})),
                cwd
            ),
            (
                "Lecture · src/main.rs".into(),
                Some("/w/app/src/main.rs".into())
            )
        );
        assert_eq!(
            tool_words(
                &call(
                    "Edit",
                    json!({"file_path": "/elsewhere/lib.rs", "old_string": "a"})
                ),
                cwd
            )
            .0,
            "Modification · /elsewhere/lib.rs"
        );
        assert_eq!(
            tool_words(&call("TodoWrite", json!({"todos": []})), cwd),
            ("Liste de tâches".into(), None)
        );
        assert_eq!(
            tool_words(&call("mcp__linear__get_issue", json!({"id": "ELO-1"})), cwd),
            (
                "get_issue (linear)".into(),
                Some(r#"{"id":"ELO-1"}"#.into())
            )
        );
        assert_eq!(
            tool_words(
                &call(
                    "Agent",
                    json!({"description": "Explorer le cœur", "prompt": "long"})
                ),
                cwd
            ),
            ("Sous-agent · Explorer le cœur".into(), None)
        );
        let long = "x".repeat(5_000);
        assert_eq!(
            tool_words(&call("Bash", json!({"command": long})), cwd)
                .1
                .unwrap()
                .chars()
                .count(),
            TOOL_DETAIL_CHARS
        );
    }

    fn transcript(lines: &[String]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        file
    }

    fn conversation() -> Vec<String> {
        vec![
            json!({"type": "queue-operation", "operation": "enqueue"}).to_string(),
            user("Ajoute l'export CSV", "2026-12-01T10:00:00.000Z"),
            json!({"type": "user", "isMeta": true, "message": {"content": "note"}}).to_string(),
            assistant(
                json!([{"type": "thinking", "thinking": "…"}]),
                "tool_use",
                "2026-12-01T10:00:01.000Z",
            ),
            assistant(
                json!([{"type": "text", "text": "Je regarde le **code**."},
                             {"type": "tool_use", "id": "t", "name": "Read", "input": {"file_path": "/w/app/src/a.rs"}}]),
                "tool_use",
                "2026-12-01T10:00:02.000Z",
            ),
            tool_result("2026-12-01T10:00:03.000Z"),
            assistant(
                json!([{"type": "text", "text": "C'est fait."}]),
                "end_turn",
                "2026-12-01T10:00:04.000Z",
            ),
        ]
    }

    #[test]
    fn reads_the_last_messages_then_what_was_appended() {
        let mut file = transcript(&conversation());
        let mut reader = MessageReader::default();
        let cwd = Some(Path::new("/w/app"));
        let all = reader.read(file.path(), cwd, 50).unwrap();
        let shape: Vec<(ChatRole, &str)> = all.iter().map(|m| (m.role, m.text.as_str())).collect();
        assert_eq!(
            shape,
            vec![
                (ChatRole::User, "Ajoute l'export CSV"),
                (ChatRole::Assistant, "Je regarde le **code**."),
                (ChatRole::Tool, "Lecture · src/a.rs"),
                (ChatRole::Assistant, "C'est fait."),
            ]
        );
        assert_eq!(all[1].id, "a-2026-12-01T10:00:02.000Z:0");
        assert_eq!(all[2].id, "a-2026-12-01T10:00:02.000Z:1");
        assert_eq!(
            all[0].at,
            crate::transcript::parse_timestamp("2026-12-01T10:00:00.000Z").unwrap()
        );

        let last_two = reader.read(file.path(), cwd, 2).unwrap();
        assert_eq!(last_two, all[2..].to_vec());

        // Claude Code appends a prompt, and starts a line it has not finished.
        writeln!(
            file,
            "{}",
            user("Et les filtres ?", "2026-12-01T10:01:00.000Z")
        )
        .unwrap();
        write!(file, "{{\"type\":\"assistant\",\"mess").unwrap();
        file.flush().unwrap();
        let after = reader.read(file.path(), cwd, 3).unwrap();
        assert_eq!(after.last().unwrap().text, "Et les filtres ?");
        assert_eq!(after.len(), 3);
        // The unfinished line is read once complete.
        writeln!(file, "age\":{{\"content\":[{{\"type\":\"text\",\"text\":\"Oui.\"}}],\"stop_reason\":\"end_turn\"}}}}").unwrap();
        file.flush().unwrap();
        let done = reader.read(file.path(), cwd, 10).unwrap();
        assert_eq!(done.last().unwrap().text, "Oui.");
        assert_eq!(done.len(), 6);
    }

    #[test]
    fn shows_the_images_of_the_users_messages() {
        use std::io::Write;
        // A 735×112 PNG's header, in base64.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(735u32.to_be_bytes());
        png.extend(112u32.to_be_bytes());
        let data: String = {
            const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            png.chunks(3)
                .flat_map(|c| {
                    let n = c
                        .iter()
                        .enumerate()
                        .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
                    (0..4).map(move |i| {
                        if i <= c.len() {
                            A[(n >> (18 - 6 * i) & 63) as usize] as char
                        } else {
                            '='
                        }
                    })
                })
                .collect()
        };
        let folder = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let pasted = json!({"type": "user", "uuid": "u1", "timestamp": "2026-12-07T19:08:00.000Z",
            "message": {"role": "user", "content": [
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": data}},
                {"type": "text", "text": "Le collage ne marche pas"}]}});
        let only = json!({"type": "user", "uuid": "u2", "timestamp": "2026-12-07T19:09:00.000Z",
            "message": {"role": "user", "content": [
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": data}}]}});
        writeln!(file, "{pasted}\n{only}").unwrap();
        file.flush().unwrap();
        let mut reader = MessageReader::with_images_dir(cache.path().to_path_buf());
        let messages = reader.read(file.path(), Some(folder.path()), 10).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].text, "Le collage ne marche pas");
        let image = &messages[0].images[0];
        assert_eq!(
            (image.name.as_str(), image.width, image.height),
            ("image.png", 735, 112)
        );
        assert!(Path::new(&image.path).starts_with(cache.path()));
        assert_eq!(messages[1].text, "", "an image alone has no text");
        assert_eq!(messages[1].images.len(), 1);
        // Without a cache, pasted images are not shown.
        let plain = MessageReader::default()
            .read(file.path(), None, 10)
            .unwrap();
        assert!(plain[0].images.is_empty());
        assert_eq!(plain[1].text, IMAGE_ONLY_PROMPT);
    }

    #[test]
    fn names_the_model_and_the_effort() {
        assert_eq!(model_label("claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_label("claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(model_label("claude-sonnet-5-5[1m]"), "Sonnet 5.5 (1M)");
        assert_eq!(model_label("claude-fable-5-2"), "Fable 5.2");
        assert_eq!(model_label("gpt-oss"), "gpt-oss");
        assert_eq!(model_label("kimi-k3"), "Kimi K3");
        assert_eq!(model_label("glm-5.3-flash[1m]"), "GLM-5.3 Flash");
        assert_eq!(model_label("gpt-5-codex"), "gpt-5-codex");
        assert_eq!(
            model_line(Some("claude-opus-5-5"), Some("xhigh")).as_deref(),
            Some("Opus 5.5 · effort très élevé")
        );
        assert_eq!(
            model_line(None, Some("low")).as_deref(),
            Some("effort faible")
        );
        assert_eq!(model_line(None, None), None);
    }

    #[test]
    fn keeps_the_latest_model_and_effort() {
        let line = |model: &str, effort: &str, sidechain: bool| {
            json!({
                "type": "assistant", "isSidechain": sidechain, "effort": effort,
                "timestamp": "2026-12-01T10:00:00.000Z", "uuid": format!("{model}{effort}"),
                "message": {"model": model, "content": [{"type": "text", "text": "ok"}]}
            })
            .to_string()
        };
        let mut file = transcript(&[
            line("claude-sonnet-5-5", "high", false),
            line("claude-opus-5-5", "xhigh", false),
            // A subagent's line and a line Claude Code wrote itself say nothing of the session.
            line("claude-haiku-5-5", "low", true),
            line("<synthetic>", "", false),
        ]);
        let mut reader = MessageReader::default();
        reader.read(file.path(), None, 50).unwrap();
        assert_eq!(
            reader.model_of(file.path()),
            (Some("claude-opus-5-5".into()), Some("xhigh".into()))
        );
        writeln!(file, "{}", line("claude-fable-5-2", "max", false)).unwrap();
        file.flush().unwrap();
        reader.read(file.path(), None, 50).unwrap();
        assert_eq!(
            reader.model_of(file.path()),
            (Some("claude-fable-5-2".into()), Some("max".into()))
        );
    }

    #[test]
    fn a_command_changes_the_model_and_the_effort() {
        let said = |text: &str| {
            json!({
                "type": "system", "subtype": "local_command", "isMeta": false,
                "content": format!("<local-command-stdout>{text}</local-command-stdout>"),
                "timestamp": "2026-12-01T10:00:01.000Z", "uuid": text,
            })
            .to_string()
        };
        let mut file = transcript(&[
            json!({
                "type": "assistant", "effort": "xhigh", "uuid": "a1",
                "timestamp": "2026-12-01T10:00:00.000Z",
                "message": {"model": "claude-opus-5-5", "content": [{"type": "text", "text": "ok"}]}
            })
            .to_string(),
            said("Set model to `Fable 5.2` for this session only"),
            said("Set effort level to high (this session only): Comprehensive implementation"),
            said("Ultracode on (this session only): dynamic workflows on every task."),
        ]);
        let mut reader = MessageReader::default();
        reader.read(file.path(), None, 50).unwrap();
        assert_eq!(
            reader.model_of(file.path()),
            (Some("Fable 5.2".into()), Some("high".into()))
        );
        assert!(reader.ultracode_of(file.path()));
        for line in [
            said("Set model to `Opus 5.5 (default)` for this session only"),
            said(
                "Set model to \u{1b}[1mSonnet 5.5\u{1b}[22m and saved as your default for new sessions",
            ),
            said("Ultracode off. Effort stays high."),
        ] {
            writeln!(file, "{line}").unwrap();
        }
        file.flush().unwrap();
        reader.read(file.path(), None, 50).unwrap();
        assert_eq!(
            reader.model_of(file.path()).0.as_deref(),
            Some("Sonnet 5.5")
        );
        assert!(!reader.ultracode_of(file.path()));
    }

    #[test]
    fn a_file_ending_with_an_unfinished_line_is_read_up_to_it() {
        let mut file = transcript(&conversation());
        write!(file, "{{\"type\":\"user\"").unwrap();
        file.flush().unwrap();
        let mut reader = MessageReader::default();
        let messages = reader.read(file.path(), None, 50).unwrap();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[2].text, "Lecture · /w/app/src/a.rs");
    }

    #[test]
    fn lists_conversations() {
        let session = |id: &str, at: i64, title: Option<&str>, workspace: Option<i64>| Session {
            session_id: id.into(),
            workspace_id: workspace,
            title: title.map(str::to_string),
            state: SessionState::Review,
            cwd: PathBuf::from("/w/app"),
            transcript_path: None,
            entrypoint: Some("claude-vscode".into()),
            started_at: 0,
            last_activity_at: at,
            summary: Some("## Fait — export".into()),
            ended_at: None,
            // The user's last message: the order of the list.
            last_prompt_at: Some(at),
            agent: Default::default(),
            mode: None,
        };
        let snapshot = Snapshot {
            workspaces: vec![Workspace {
                id: 1,
                key: "/w/app".into(),
                name: "app".into(),
                client: None,
                folders: vec![PathBuf::from("/w/app")],
                code_workspace: None,
                keywords: vec![],
                description: None,
                linear_team: None,
                linear_label: None,
                last_opened_at: None,
                status: WorkspaceStatus::Validated,
                sources: vec![],
                pinned: false,
                tags: Vec::new(),
            }],
            sessions: vec![
                session("old", 1, Some("Corrige le login"), Some(1)),
                session("new", 2, None, Some(7)),
                session("aside", 0, Some("Renomme les photos"), None),
            ],
            pending: vec![],
            terminal_dialogs: Vec::new(),
            one_off: ["aside".to_string()].into(),
            pinned: ["old".to_string()].into(),
            bookmarked: ["aside".to_string()].into(),
            task_owners: Vec::new(),
        };
        let list = list(&snapshot, |id| {
            (id == "old").then(|| "C'est fait.".to_string())
        });
        assert_eq!(list[0].session_id, "new");
        assert_eq!(list[0].title, untitled());
        assert_eq!(list[0].workspace_name, "Non classé");
        assert_eq!(list[0].workspace_id, None);
        assert!(!list[0].one_off);
        assert_eq!(list[2].workspace_name, "Ponctuelle");
        assert!(list[2].one_off);
        assert_eq!(list[0].last_message.as_deref(), Some("Fait — export"));
        assert_eq!(list[1].title, "Corrige le login");
        assert_eq!(list[1].workspace_name, "app");
        assert_eq!(list[1].last_message.as_deref(), Some("C'est fait."));
        assert_eq!(list[1].state_label, "À relire");
        assert!(list[1].in_editor);
        // Pins and Claude Code's bookmarks (`pins`, `bookmarks`).
        assert!(list[1].pinned && !list[1].bookmarked);
        assert!(list[2].bookmarked && !list[2].pinned);
        assert!(!list[0].pinned && !list[0].bookmarked);
    }
}

#[cfg(test)]
mod live {
    /// A long transcript of this machine, read as the chat does:
    /// `MIRADOR_LIVE_TRANSCRIPT=<path> cargo test --release -p mirador-core -- --ignored --nocapture live_chat_pages`.
    #[test]
    #[ignore]
    fn live_chat_pages() {
        let path = std::path::PathBuf::from(std::env::var("MIRADOR_LIVE_TRANSCRIPT").unwrap());
        for limit in [60, 120, 200] {
            let mut reader = super::MessageReader::default();
            let start = std::time::Instant::now();
            let messages = reader.read(&path, None, limit).unwrap();
            let with_output = messages.iter().filter(|m| m.output.is_some()).count();
            let with_diff = messages.iter().filter(|m| !m.diff.is_empty()).count();
            println!(
                "limit {limit}: {} messages in {:?} ({with_output} with output, {with_diff} with a diff)",
                messages.len(),
                start.elapsed()
            );
        }
    }
}

#[cfg(test)]
mod bench {
    use super::MessageReader;
    use crate::chat_tools::links::{LinkFilter, LinkReader};
    use serde_json::json;
    use std::io::Write;
    use std::path::Path;
    use std::time::{Duration, Instant};

    /// A synthetic transcript of `turns` rounds, as Claude Code writes them: a prompt, a file
    /// read with its whole content (twice, as the tool's result and in `toolUseResult`), an
    /// edit, a command and its output, a Markdown answer. About 60 kB a round.
    fn synthetic_transcript(turns: usize) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let code: String = (0..600)
            .map(|i| {
                format!(
                    "    let value_{i} = compute(&input, {i}).unwrap_or_default(); // step {i}\n"
                )
            })
            .collect();
        let answer = "## Résumé\n\nLe module `orders` lit maintenant le scope **studio** avant d'écrire. \
                      Les tests passent.\n\n- `config/oidc.ts` : scope ajouté\n- `middleware/scope.ts` : contrôle\n\n\
                      ```ts\nexport const scopes = ['orders:read', 'studio:read']\n```\n"
            .repeat(4);
        let mut n = 0u64;
        let mut at = || {
            n += 1;
            format!(
                "2026-12-01T{:02}:{:02}:{:02}.000Z",
                (n / 3600) % 24,
                (n / 60) % 60,
                n % 60
            )
        };
        for turn in 0..turns {
            let lines = [
                json!({"type": "user", "uuid": format!("u{turn}"), "timestamp": at(),
                       "message": {"role": "user", "content": format!("Demande {turn} : ajoute le scope studio au portail, puis lance les tests. {}", "Détail. ".repeat(40))},
                       "cwd": "/w/app", "sessionId": "s1", "origin": {"kind": "human"}}),
                json!({"type": "assistant", "uuid": format!("a{turn}r"), "timestamp": at(),
                       "message": {"id": format!("m{turn}r"), "role": "assistant", "model": "claude-opus-5-5",
                                   "content": [{"type": "text", "text": "Je lis d'abord la configuration."},
                                               {"type": "tool_use", "id": format!("r{turn}"), "name": "Read",
                                                "input": {"file_path": format!("/w/app/src/file_{turn}.rs")}}],
                                   "stop_reason": "tool_use"},
                       "cwd": "/w/app", "sessionId": "s1"}),
                json!({"type": "user", "uuid": format!("ur{turn}"), "timestamp": at(),
                       "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": format!("r{turn}"), "content": code}]},
                       "toolUseResult": {"type": "text", "file": {"filePath": format!("/w/app/src/file_{turn}.rs"), "content": code, "numLines": 600}},
                       "cwd": "/w/app", "sessionId": "s1"}),
                json!({"type": "assistant", "uuid": format!("a{turn}e"), "timestamp": at(),
                       "message": {"id": format!("m{turn}e"), "role": "assistant", "model": "claude-opus-5-5",
                                   "content": [{"type": "tool_use", "id": format!("e{turn}"), "name": "Edit",
                                                "input": {"file_path": format!("/w/app/src/file_{turn}.rs"),
                                                          "old_string": code[..2_000].to_string(), "new_string": code[..2_400].to_string()}}],
                                   "stop_reason": "tool_use"},
                       "cwd": "/w/app", "sessionId": "s1"}),
                json!({"type": "user", "uuid": format!("ue{turn}"), "timestamp": at(),
                       "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": format!("e{turn}"), "content": "The file has been updated."}]},
                       "cwd": "/w/app", "sessionId": "s1"}),
                json!({"type": "assistant", "uuid": format!("a{turn}b"), "timestamp": at(),
                       "message": {"id": format!("m{turn}b"), "role": "assistant", "model": "claude-opus-5-5",
                                   "content": [{"type": "tool_use", "id": format!("b{turn}"), "name": "Bash",
                                                "input": {"command": "npm test -- oidc --reporter=dot"}}],
                                   "stop_reason": "tool_use"},
                       "cwd": "/w/app", "sessionId": "s1"}),
                json!({"type": "user", "uuid": format!("ub{turn}"), "timestamp": at(),
                       "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": format!("b{turn}"), "content": code[..8_000].to_string()}]},
                       "toolUseResult": {"stdout": code[..8_000].to_string(), "stderr": "", "interrupted": false},
                       "cwd": "/w/app", "sessionId": "s1"}),
                json!({"type": "assistant", "uuid": format!("a{turn}t"), "timestamp": at(),
                       "message": {"id": format!("m{turn}t"), "role": "assistant", "model": "claude-opus-5-5",
                                   "content": [{"type": "text", "text": answer}], "stop_reason": "end_turn"},
                       "cwd": "/w/app", "sessionId": "s1"}),
            ];
            for line in lines {
                writeln!(file, "{line}").unwrap();
            }
        }
        file.flush().unwrap();
        file
    }

    fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
        let start = Instant::now();
        let value = f();
        (value, start.elapsed())
    }

    /// What the chat asks of the core when the user goes from one conversation to another:
    /// `cargo test --release -p mirador-core -- --ignored --nocapture bench_chat_switch_reads`.
    #[test]
    #[ignore = "benchmark: run by hand, in release"]
    fn bench_chat_switch_reads() {
        let cwd = Some(Path::new("/w/app"));
        for turns in [50, 150] {
            let file = synthetic_transcript(turns);
            let size = std::fs::metadata(file.path()).unwrap().len();
            println!("transcript: {turns} rounds, {:.1} MB", size as f64 / 1e6);

            let mut reader = MessageReader::default();
            let (page, cold) = timed(|| reader.read(file.path(), cwd, 60).unwrap());
            let (_, warm) = timed(|| reader.read(file.path(), cwd, 60).unwrap());
            let (_, model) = timed(|| {
                reader.read(file.path(), cwd, 50).unwrap();
                reader.model_of(file.path())
            });
            let (older, deeper) = timed(|| reader.read(file.path(), cwd, 180).unwrap());
            println!(
                "  messages: first read (60) {cold:.2?} for {} · again {warm:.2?} · model {model:.2?} · 180 {deeper:.2?} for {}",
                page.len(),
                older.len()
            );

            let mut links = LinkReader::default();
            let (found, cold) = timed(|| links.read(file.path(), cwd, LinkFilter::All).unwrap());
            let (_, warm) = timed(|| links.read(file.path(), cwd, LinkFilter::All).unwrap());
            println!(
                "  links: first read {cold:.2?} ({} items) · again {warm:.2?}",
                found.total
            );
        }
        // Read ahead: ten conversations never read, one after the other (one lock in the core).
        let files: Vec<_> = (0..10).map(|_| synthetic_transcript(50)).collect();
        let mut reader = MessageReader::default();
        let (_, ahead) = timed(|| {
            for file in &files {
                reader.read(file.path(), cwd, 60).unwrap();
            }
        });
        println!("read ahead of 10 conversations: {ahead:.2?}");
    }
}
