//! The transcripts written in the last 7 days, and what each says about its session.
//!
//! A scan lists the folders and stats the files; only a file whose size or date changed is read
//! again, and then only its start (folder, first prompt, entry point) and its end (last entry,
//! Claude's last answer). Subagents' files (`<session>/subagents/…`) are not listed.

use super::{Entry, Line, lines_backward, lines_forward};
use crate::model::SessionState;
use crate::summary;
use crate::util::{first_line, truncate};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Transcripts older than this are not listed (the window of the sessions shown).
pub const WINDOW_MS: i64 = 7 * 24 * 3600 * 1000;
/// Written this recently, a session that has not finished its turn is running.
pub const WRITING_MS: i64 = 30 * 1000;
/// A finished turn stays « À relire » this long, then « Au repos » (as for the hooks).
pub const REVIEW_MS: i64 = crate::review::REVIEW_MS;
/// An unfinished turn (a tool running, a dialog waiting in the editor, a long thought) counts
/// as running this long after its last entry, then as idle: Claude Code was probably closed.
pub const BUSY_MS: i64 = 10 * 60 * 1000;
/// Read at most this much from the start of a file for its folder and first prompt.
const HEAD_BUDGET: u64 = 2 * 1024 * 1024;
/// Read at most this much from the end of a file for its last entry.
const TAIL_BUDGET: u64 = 4 * 1024 * 1024;
/// How far back the user's last message is looked for when the tail did not hold it: a turn
/// that reads images (captures, renders) can push it tens of megabytes away.
const PROMPT_BUDGET: u64 = 96 * 1024 * 1024;
/// As the hooks' titles (`engine`).
const TITLE_CHARS: usize = 80;
const PREVIEW_CHARS: usize = 160;

/// What the last entry of the conversation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Last {
    /// No entry found (a session opened, nothing asked yet).
    #[default]
    Nothing,
    Prompt,
    ToolResult,
    /// Claude's message that goes on (a tool call, or a line that does not tell).
    Working,
    /// Claude's message that ended the turn.
    Answer,
    Interrupted,
    /// An API error ended the turn.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Transcript {
    /// The file's name: the id the hooks report.
    pub session_id: String,
    pub path: PathBuf,
    pub size: u64,
    /// The file's date, in milliseconds.
    pub modified_at: i64,
    pub cwd: Option<PathBuf>,
    pub entrypoint: Option<String>,
    /// The first prompt, one line.
    pub title: Option<String>,
    pub started_at: Option<i64>,
    pub last: Last,
    pub last_entry_at: Option<i64>,
    /// Claude's last message, when it ended the turn.
    pub answer: Option<String>,
    /// The last prompt or answer, one line.
    pub preview: Option<String>,
    /// When the user last sent a message (within the tail read).
    pub last_prompt_at: Option<i64>,
    /// The names Claude Code wrote for the session (`session_names`).
    pub names: crate::session_names::Names,
    /// The tool that wrote it.
    pub agent: crate::model::AgentKind,
}

impl Transcript {
    pub fn last_activity_at(&self) -> i64 {
        self.last_entry_at.unwrap_or(self.modified_at)
    }

    /// The state of a session no hook reports, guessed from its transcript.
    pub fn state(&self, now: i64) -> SessionState {
        let idle = now - self.last_activity_at();
        let writing = now - self.modified_at < WRITING_MS;
        match self.last {
            Last::Answer if idle < REVIEW_MS => SessionState::Review,
            Last::Failed if idle < REVIEW_MS => SessionState::Error,
            Last::Prompt | Last::ToolResult | Last::Working if writing || idle < BUSY_MS => {
                SessionState::Running
            }
            _ => SessionState::Idle,
        }
    }

    /// The summary shown under the session: from Claude's last answer, as for the hooks.
    pub fn summary(&self) -> Option<String> {
        self.answer.as_deref().and_then(summary::summarize)
    }

    fn head_complete(&self) -> bool {
        self.cwd.is_some() && self.title.is_some() && self.started_at.is_some()
    }
}

/// Reads what Mirador needs from a transcript. `previous`: the same file read before, whose
/// start is kept when the file only grew.
pub fn read(
    path: &Path,
    session_id: String,
    size: u64,
    modified_at: i64,
    previous: Option<&Transcript>,
) -> Transcript {
    let mut transcript = Transcript {
        session_id,
        path: path.to_path_buf(),
        size,
        modified_at,
        ..Transcript::default()
    };
    // The user's last message, known up to the previous size when the file only grew.
    let mut known_prompt = None;
    match previous.filter(|p| p.head_complete() && size >= p.size) {
        Some(previous) => {
            transcript.cwd = previous.cwd.clone();
            transcript.entrypoint = previous.entrypoint.clone();
            transcript.title = previous.title.clone();
            transcript.started_at = previous.started_at;
            known_prompt = previous.last_prompt_at.map(|at| (previous.size, at));
        }
        None => read_head(&mut transcript),
    }
    read_tail(&mut transcript, known_prompt);
    transcript.names = crate::session_names::read(
        path,
        &transcript.session_id,
        size,
        previous.map(|p| (p.size, &p.names)),
    );
    transcript
}

fn read_head(t: &mut Transcript) {
    lines_forward(&t.path.clone(), HEAD_BUDGET, |bytes| {
        let Some(line) = Line::parse(bytes) else {
            return true;
        };
        if line.sidechain {
            return true;
        }
        if t.cwd.is_none() {
            t.cwd = line
                .cwd
                .as_deref()
                .filter(|c| !c.is_empty())
                .map(PathBuf::from);
        }
        if t.entrypoint.is_none() {
            t.entrypoint = line.entrypoint.clone().filter(|e| !e.is_empty());
        }
        if t.started_at.is_none() {
            t.started_at = line.at();
        }
        if t.title.is_none() {
            if let Some(Entry::Prompt { text }) = line.entry() {
                t.title = Some(first_line(&text, TITLE_CHARS)).filter(|t| !t.is_empty());
            }
        }
        !(t.head_complete() && t.entrypoint.is_some())
    });
}

/// `known_prompt`: (size read before, the user's last message then): the lines before that size
/// are not read again for it.
fn read_tail(t: &mut Transcript, known_prompt: Option<(u64, i64)>) {
    let Ok(mut file) = File::open(&t.path) else {
        return;
    };
    let mut found = false;
    let mut collecting = false;
    let mut answer: Vec<String> = Vec::new();
    lines_backward(&mut file, t.size, TAIL_BUDGET, |offset, bytes| {
        if let Some((size, at)) = known_prompt {
            if t.last_prompt_at.is_none() && offset < size {
                t.last_prompt_at = Some(at);
            }
        }
        let Some(line) = Line::parse(bytes) else {
            return true;
        };
        if t.last_prompt_at.is_none() && is_queued_message(&line) {
            t.last_prompt_at = line.at();
        }
        let Some(entry) = line.entry() else {
            return true;
        };
        if !found {
            found = true;
            t.last_entry_at = line.at();
            t.last = match &entry {
                Entry::Prompt { .. } => Last::Prompt,
                Entry::ToolResult => Last::ToolResult,
                Entry::Interrupted => Last::Interrupted,
                Entry::Assistant { error: true, .. } => Last::Failed,
                Entry::Assistant {
                    finished: Some(true),
                    ..
                } => Last::Answer,
                // An older line that does not tell: text without a tool call ends the turn.
                Entry::Assistant {
                    finished: None,
                    texts,
                    tools,
                    ..
                } if tools.is_empty() && !texts.is_empty() => Last::Answer,
                Entry::Assistant { .. } => Last::Working,
            };
            collecting = t.last == Last::Answer;
        }
        if collecting {
            // Claude's last message may span several lines (one per block).
            match &entry {
                Entry::Assistant { texts, .. } => answer.extend(texts.iter().rev().cloned()),
                _ => collecting = false,
            }
        }
        if t.preview.is_none() {
            t.preview = match &entry {
                Entry::Prompt { text } => preview_line(text),
                Entry::Assistant { texts, .. } => texts.last().and_then(|t| preview_line(t)),
                _ => None,
            };
        }
        if t.last_prompt_at.is_none() && matches!(entry, Entry::Prompt { .. }) {
            t.last_prompt_at = line.at();
        }
        collecting || t.preview.is_none() || t.last_prompt_at.is_none()
    });
    if !answer.is_empty() {
        answer.reverse();
        t.answer = Some(answer.join("\n"));
    }
    if t.last_prompt_at.is_none() {
        find_last_prompt(t, &mut file, known_prompt);
    }
}

/// The user's last message, further back than the tail: only the lines that can be one are
/// decoded (the others are long answers and tool results).
fn find_last_prompt(t: &mut Transcript, file: &mut File, known_prompt: Option<(u64, i64)>) {
    lines_backward(file, t.size, PROMPT_BUDGET, |offset, bytes| {
        if let Some((size, at)) = known_prompt {
            if offset < size {
                t.last_prompt_at = Some(at);
                return false;
            }
        }
        let maybe = contains(bytes, b"\"user\"") || contains(bytes, b"queued_command");
        if !maybe {
            return true;
        }
        let Some(line) = Line::parse(bytes) else {
            return true;
        };
        if is_queued_message(&line) || matches!(line.entry(), Some(Entry::Prompt { .. })) {
            t.last_prompt_at = line.at();
            return false;
        }
        true
    });
}

/// A message the user typed while Claude worked: Claude Code keeps it as an attachment
/// (`queued_command`) and hands it over at the next step.
fn is_queued_message(line: &Line) -> bool {
    line.kind.as_deref() == Some("attachment")
        && !line.sidechain
        && line.attachment.as_ref().and_then(|a| a.kind.as_deref()) == Some("queued_command")
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// One line of a message for a list: the first line that says something, without Markdown's
/// heading and emphasis marks.
pub fn preview_line(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("```"))?;
    let bare = line
        .trim_start_matches(['#', '>', '-', '*', ' '])
        .replace("**", "")
        .replace('`', "");
    let bare = bare.trim();
    (!bare.is_empty()).then(|| truncate(bare, PREVIEW_CHARS))
}

/// The session id a transcript file holds: its name, when it looks like one.
pub fn session_id_of(path: &Path) -> Option<String> {
    if path.extension()? != "jsonl" {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    (!stem.is_empty()
        && stem.len() <= 128
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    .then(|| stem.to_string())
}

/// A session as the transcripts see it now, handed to [`super::feed`].
#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub transcript: Transcript,
    pub state: SessionState,
    pub summary: Option<String>,
}

/// What was last handed out for a session: a new update only when it changes.
#[derive(Debug, Clone, PartialEq)]
struct Handed {
    state: SessionState,
    last_activity_at: i64,
    title: Option<String>,
    summary: Option<String>,
    entrypoint: Option<String>,
    path: PathBuf,
    names: crate::session_names::Names,
}

/// The folders, and their real paths: `/tmp` is `/private/tmp` on macOS, and transcripts hold
/// the real one.
pub(crate) fn with_real_paths(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = Vec::new();
    for folder in folders {
        all.push(folder.clone());
        if let Ok(real) = crate::paths::canonical(folder) {
            if &real != folder {
                all.push(real);
            }
        }
    }
    all
}

pub struct Scanner {
    projects: PathBuf,
    /// Sessions in these folders are left out (temporary folders, as for detection).
    ignored: Vec<PathBuf>,
    transcripts: HashMap<PathBuf, Transcript>,
    handed: HashMap<String, Handed>,
}

impl Scanner {
    /// `projects`: Claude Code's `projects` folder.
    pub fn new(projects: PathBuf, ignored: &[PathBuf]) -> Self {
        Self {
            projects,
            ignored: with_real_paths(ignored),
            transcripts: HashMap::new(),
            handed: HashMap::new(),
        }
    }

    /// Lists the transcripts written in the last 7 days and reads the new or changed ones.
    /// Returns how many files were read.
    pub fn scan(&mut self, now: i64) -> usize {
        let mut seen: HashSet<PathBuf> = HashSet::new();
        let mut read_count = 0;
        let folders = std::fs::read_dir(&self.projects).into_iter().flatten();
        for folder in folders.flatten() {
            if !folder.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Ok(files) = std::fs::read_dir(folder.path()) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                let Some(session_id) = session_id_of(&path) else {
                    continue;
                };
                let Ok(meta) = file.metadata() else {
                    continue;
                };
                let Some(modified_at) = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                else {
                    continue;
                };
                if !meta.is_file() || modified_at < now - WINDOW_MS {
                    continue;
                }
                let size = meta.len();
                seen.insert(path.clone());
                let previous = self.transcripts.get(&path);
                if previous.is_some_and(|p| p.size == size && p.modified_at == modified_at) {
                    continue;
                }
                let transcript = read(&path, session_id, size, modified_at, previous);
                self.transcripts.insert(path, transcript);
                read_count += 1;
            }
        }
        self.transcripts.retain(|path, _| seen.contains(path));
        read_count
    }

    fn shown(&self, t: &Transcript) -> bool {
        let Some(cwd) = &t.cwd else {
            return false;
        };
        // `claude -p` and the Agent SDK: scripts, not sessions to follow.
        let scripted = t
            .entrypoint
            .as_deref()
            .is_some_and(|e| e.starts_with("sdk"));
        !scripted && !self.ignored.iter().any(|folder| cwd.starts_with(folder))
    }

    /// The transcripts of the sessions shown; for a session found in two folders, the newest.
    pub fn transcripts(&self) -> Vec<&Transcript> {
        let mut newest: HashMap<&str, &Transcript> = HashMap::new();
        for t in self.transcripts.values().filter(|t| self.shown(t)) {
            let entry = newest.entry(t.session_id.as_str()).or_insert(t);
            if t.modified_at > entry.modified_at {
                *entry = t;
            }
        }
        newest.into_values().collect()
    }

    pub fn by_session(&self, session_id: &str) -> Option<&Transcript> {
        self.transcripts()
            .into_iter()
            .find(|t| t.session_id == session_id)
    }

    /// The last prompt or answer of each session, one line.
    /// Each transcript listed, with its session.
    pub fn files(&self) -> Vec<(String, PathBuf)> {
        self.transcripts
            .iter()
            .map(|(path, t)| (t.session_id.clone(), path.clone()))
            .collect()
    }

    pub fn previews(&self) -> HashMap<String, String> {
        self.transcripts()
            .into_iter()
            .filter_map(|t| Some((t.session_id.clone(), t.preview.clone()?)))
            .collect()
    }

    /// The sessions whose state, activity, title, names or summary changed since they were last
    /// handed out (time alone turns « À relire » into « Au repos »).
    pub fn take_updates(&mut self, now: i64) -> Vec<Update> {
        let mut updates = Vec::new();
        let mut current: HashSet<String> = HashSet::new();
        for t in self.transcripts() {
            current.insert(t.session_id.clone());
            let update = Update {
                state: t.state(now),
                summary: t.summary(),
                transcript: t.clone(),
            };
            let handed = Handed {
                state: update.state,
                last_activity_at: t.last_activity_at(),
                title: t.title.clone(),
                summary: update.summary.clone(),
                entrypoint: t.entrypoint.clone(),
                path: t.path.clone(),
                names: t.names.clone(),
            };
            if self.handed.get(&t.session_id) != Some(&handed) {
                updates.push((handed, update));
            }
        }
        self.handed.retain(|id, _| current.contains(id));
        updates
            .into_iter()
            .map(|(handed, update)| {
                self.handed
                    .insert(update.transcript.session_id.clone(), handed);
                update
            })
            .collect()
    }

    /// An update could not be saved: hand it out again next time.
    pub fn forget(&mut self, session_id: &str) {
        self.handed.remove(session_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::tests::{assistant, tool_result, user};
    use serde_json::json;
    use std::io::Write;

    const T0: &str = "2026-12-01T10:00:00.000Z";
    const T1: &str = "2026-12-01T10:00:05.000Z";
    const T2: &str = "2026-12-01T10:00:09.000Z";
    const T3: &str = "2026-12-01T10:00:12.000Z";

    fn ms(at: &str) -> i64 {
        crate::transcript::parse_timestamp(at).unwrap()
    }

    fn write(dir: &Path, folder: &str, id: &str, lines: &[String]) -> PathBuf {
        let folder = dir.join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{id}.jsonl"));
        let mut file = std::fs::File::create(&path).unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        path
    }

    fn finished_session() -> Vec<String> {
        vec![
            json!({"type": "queue-operation", "operation": "enqueue", "sessionId": "s1"})
                .to_string(),
            json!({"type": "attachment", "cwd": "/w/app", "sessionId": "s1", "timestamp": T0,
                   "entrypoint": "claude-vscode", "isSidechain": false})
            .to_string(),
            user(
                "<ide_opened_file>src/a.rs</ide_opened_file>Ajoute l'export CSV\net le reste",
                T0,
            ),
            assistant(
                json!([{"type": "text", "text": "Je regarde."}]),
                "tool_use",
                T1,
            ),
            assistant(
                json!([{"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "ls"}}]),
                "tool_use",
                T1,
            ),
            tool_result(T2),
            assistant(
                json!([{"type": "thinking", "thinking": "…"}]),
                "end_turn",
                T3,
            ),
            assistant(
                json!([{"type": "text", "text": "## Export\nFait — Export CSV ajouté.\nÀ valider — Colonnes.\nSuite — Filtres."}]),
                "end_turn",
                T3,
            ),
            json!({"type": "system", "subtype": "stop_hook_summary", "timestamp": T3}).to_string(),
            json!({"type": "last-prompt", "lastPrompt": "x", "sessionId": "s1"}).to_string(),
        ]
    }

    #[test]
    fn reads_a_finished_session() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "-w-app", "s1", &finished_session());
        let size = std::fs::metadata(&path).unwrap().len();
        let t = read(&path, "s1".into(), size, ms(T3) + 1000, None);
        assert_eq!(t.cwd, Some(PathBuf::from("/w/app")));
        assert_eq!(t.entrypoint.as_deref(), Some("claude-vscode"));
        assert_eq!(t.title.as_deref(), Some("Ajoute l'export CSV"));
        assert_eq!(t.started_at, Some(ms(T0)));
        assert_eq!(t.last, Last::Answer);
        assert_eq!(t.last_entry_at, Some(ms(T3)));
        assert!(t.answer.as_deref().unwrap().starts_with("## Export"));
        assert_eq!(t.preview.as_deref(), Some("Export"));
        assert!(
            t.summary()
                .unwrap()
                .starts_with("Fait — Export CSV ajouté.")
        );

        assert_eq!(t.state(ms(T3) + 60_000), SessionState::Review);
        assert_eq!(t.state(ms(T3) + REVIEW_MS + 1), SessionState::Idle);
    }

    #[test]
    fn finds_the_users_last_message_far_back_or_queued() {
        const T4: &str = "2026-12-01T10:05:00.000Z";
        let dir = tempfile::tempdir().unwrap();
        // A prompt, then more than the tail's budget of tool output (read images, say).
        let mut lines = finished_session();
        lines.truncate(4);
        let big = "x".repeat(512 * 1024);
        for _ in 0..10 {
            lines.push(
                json!({"type": "user", "timestamp": T2, "isSidechain": false,
                       "message": {"role": "user", "content": [
                           {"type": "tool_result", "tool_use_id": "t1", "content": big}]}})
                .to_string(),
            );
        }
        let path = write(dir.path(), "-w-app", "s1", &lines);
        let size = std::fs::metadata(&path).unwrap().len();
        let t = read(&path, "s1".into(), size, ms(T2), None);
        assert_eq!(t.last_prompt_at, Some(ms(T0)));

        // A message typed while Claude worked: Claude Code keeps it as an attachment.
        lines.push(
            json!({"type": "attachment", "timestamp": T4, "isSidechain": false,
                   "attachment": {"type": "queued_command", "prompt": "Et les filtres ?"}})
            .to_string(),
        );
        let path = write(dir.path(), "-w-app", "s1", &lines);
        let size = std::fs::metadata(&path).unwrap().len();
        let t = read(&path, "s1".into(), size, ms(T4), None);
        assert_eq!(t.last_prompt_at, Some(ms(T4)));
    }

    #[test]
    fn guesses_the_state_of_an_unfinished_turn() {
        let base = Transcript {
            modified_at: 1_000_000,
            last_entry_at: Some(1_000_000),
            ..Transcript::default()
        };
        for last in [Last::Prompt, Last::ToolResult, Last::Working] {
            let t = Transcript {
                last,
                ..base.clone()
            };
            assert_eq!(t.state(1_000_000 + 5_000), SessionState::Running);
            assert_eq!(t.state(1_000_000 + BUSY_MS - 1), SessionState::Running);
            assert_eq!(t.state(1_000_000 + BUSY_MS + 1), SessionState::Idle);
            // Still being written: running, whatever the age of the last entry.
            let written = Transcript {
                modified_at: 1_000_000 + BUSY_MS * 3,
                ..t
            };
            assert_eq!(
                written.state(1_000_000 + BUSY_MS * 3 + 1_000),
                SessionState::Running
            );
        }
        let failed = Transcript {
            last: Last::Failed,
            ..base.clone()
        };
        assert_eq!(failed.state(1_000_000 + 1_000), SessionState::Error);
        let interrupted = Transcript {
            last: Last::Interrupted,
            ..base.clone()
        };
        assert_eq!(interrupted.state(1_000_000 + 1_000), SessionState::Idle);
        assert_eq!(
            base.state(1_000_000),
            SessionState::Idle,
            "nothing asked yet"
        );
    }

    #[test]
    fn scans_only_what_changed_and_hands_out_changes_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "-w-app", "s1", &finished_session());
        // A subagent's file, a file that is not a transcript, and a session in a temporary
        // folder or run by a script: left out.
        write(
            &dir.path().join("-w-app/s1"),
            "subagents",
            "agent-1",
            &[user("sub", T0)],
        );
        std::fs::write(dir.path().join("-w-app/notes.txt"), "x").unwrap();
        let tmp = json!({"type": "user", "cwd": "/tmp/x", "sessionId": "s2", "timestamp": T0,
                         "message": {"content": "hello"}})
        .to_string();
        write(dir.path(), "-tmp-x", "s2", &[tmp]);
        let scripted =
            json!({"type": "user", "cwd": "/w/app", "entrypoint": "sdk-cli", "sessionId": "s3",
                              "timestamp": T0, "message": {"content": "hello"}})
            .to_string();
        write(dir.path(), "-w-app", "s3", &[scripted]);

        let now = crate::util::now_ms();
        let mut scanner = Scanner::new(dir.path().to_path_buf(), &[PathBuf::from("/tmp")]);
        assert_eq!(scanner.scan(now), 3);
        assert_eq!(scanner.scan(now), 0, "nothing changed, nothing read");
        let shown: Vec<&str> = scanner
            .transcripts()
            .iter()
            .map(|t| t.session_id.as_str())
            .collect();
        assert_eq!(shown, vec!["s1"]);
        assert_eq!(scanner.take_updates(now).len(), 1);
        assert!(scanner.take_updates(now).is_empty());
        assert_eq!(
            scanner.previews().get("s1").map(String::as_str),
            Some("Export")
        );

        // A new prompt: the file grew, its start is kept, its end read again.
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        writeln!(file, "{}", user("Et les filtres ?", T3)).unwrap();
        drop(file);
        assert_eq!(scanner.scan(now), 1);
        let updates = scanner.take_updates(now);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].transcript.last, Last::Prompt);
        assert_eq!(
            updates[0].transcript.title.as_deref(),
            Some("Ajoute l'export CSV")
        );
        assert_eq!(
            updates[0].transcript.preview.as_deref(),
            Some("Et les filtres ?")
        );

        // An old file is not listed.
        std::fs::remove_file(&path).unwrap();
        scanner.scan(now);
        assert!(scanner.transcripts().is_empty());
        assert!(scanner.take_updates(now).is_empty());
    }

    #[test]
    fn previews_skip_markdown_marks() {
        assert_eq!(
            preview_line("\n```rust\n## **Résumé** du `fix`").as_deref(),
            Some("Résumé du fix")
        );
        assert_eq!(preview_line("  \n"), None);
        assert_eq!(
            session_id_of(Path::new("/p/abc-123.jsonl")).as_deref(),
            Some("abc-123")
        );
        assert_eq!(session_id_of(Path::new("/p/a b.jsonl")), None);
        assert_eq!(session_id_of(Path::new("/p/abc.json")), None);
    }
}
