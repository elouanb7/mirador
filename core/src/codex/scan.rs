//! The Codex sessions written in the last 7 days, and what each says: what
//! `transcript::scan` does for Claude Code, and handed to the store the same way
//! (`transcript::feed`).
//!
//! A session's file stays in the folder of the day it began, whenever it goes on. A round
//! (every 10 s) looks at the latest days' folders and at the files it knows; every few minutes,
//! at all of them, for an old session taken up again. Only a file whose size or date changed is
//! read, its start once, then its end.

use super::rollout::{self, HEAD_BUDGET, Kind, Record, Turn, thread_id_of};
use crate::model::AgentKind;
use crate::session_names::Names;
use crate::transcript::scan::{Last, Transcript, Update, WINDOW_MS, preview_line, with_real_paths};
use crate::transcript::{lines_backward, lines_forward, parse_timestamp};
use crate::util::{first_line, mtime_ms};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};

/// Day folders looked at on every round: the window, and a day more.
const RECENT_DAYS: usize = 9;
/// Every day folder is looked at this often.
const FULL_ROUND_MS: i64 = 5 * 60 * 1000;
/// Read at most this much from the end of a file for its state.
const TAIL_BUDGET: u64 = 4 * 1024 * 1024;
/// How far back the user's last message is looked for when the end did not hold it.
const PROMPT_BUDGET: u64 = 32 * 1024 * 1024;
/// The names the user gave are short lines: a larger file is not read.
const INDEX_MAX: u64 = 16 * 1024 * 1024;
const TITLE_CHARS: usize = 80;

/// One file, as last read.
#[derive(Debug, Clone, Default)]
struct Read {
    transcript: Transcript,
    /// Not a session the user talks to: a subagent, a review, `codex exec`.
    aside: bool,
}

pub struct Scanner {
    sessions: PathBuf,
    /// `session_index.jsonl`: the names the user gave.
    index: PathBuf,
    index_signature: Option<(u64, i64)>,
    names: HashMap<String, String>,
    ignored: Vec<PathBuf>,
    files: HashMap<PathBuf, Read>,
    handed: HashMap<String, Update>,
    full_round_at: Option<i64>,
}

impl Scanner {
    /// `home`: Codex's folder (empty: none). `ignored`: sessions in these folders are left out
    /// (temporary folders).
    pub fn new(home: &Path, ignored: &[PathBuf]) -> Self {
        Self {
            sessions: home.join("sessions"),
            index: home.join("session_index.jsonl"),
            index_signature: None,
            names: HashMap::new(),
            ignored: with_real_paths(ignored),
            files: HashMap::new(),
            handed: HashMap::new(),
            full_round_at: None,
        }
    }

    /// Reads the files that changed. Returns how many were read; nothing when Codex has no
    /// folder here.
    pub fn scan(&mut self, now: i64) -> usize {
        if !self.sessions.is_absolute() || !self.sessions.is_dir() {
            self.files.clear();
            self.full_round_at = None;
            return 0;
        }
        let full = self
            .full_round_at
            .is_none_or(|at| now - at >= FULL_ROUND_MS || now < at);
        if full {
            self.full_round_at = Some(now);
        }
        let mut paths: HashSet<PathBuf> = self.files.keys().cloned().collect();
        for day in day_folders(&self.sessions, if full { usize::MAX } else { RECENT_DAYS }) {
            let files = std::fs::read_dir(day).into_iter().flatten().flatten();
            paths.extend(files.map(|f| f.path()).filter(|p| rollout::is_rollout(p)));
        }
        let mut seen: HashSet<PathBuf> = HashSet::new();
        let mut read_count = 0;
        for path in paths {
            let Ok(size) = std::fs::metadata(&path).map(|m| m.len()) else {
                continue;
            };
            let Some(modified_at) = mtime_ms(&path).filter(|at| *at >= now - WINDOW_MS) else {
                continue;
            };
            let previous = self.files.get(&path);
            let unchanged = previous.is_some_and(|p| {
                p.transcript.size == size && p.transcript.modified_at == modified_at
            });
            if !unchanged {
                if let Some(file) = read(&path, size, modified_at, previous) {
                    self.files.insert(path.clone(), file);
                    read_count += 1;
                }
            }
            seen.insert(path);
        }
        self.files.retain(|path, _| seen.contains(path));
        self.read_names();
        read_count
    }

    /// The names the user gave, one line each time: the last one of a session counts, an empty
    /// one takes the name off.
    fn read_names(&mut self) {
        let signature = std::fs::metadata(&self.index)
            .ok()
            .map(|m| m.len())
            .zip(mtime_ms(&self.index));
        if signature == self.index_signature {
            return;
        }
        self.index_signature = signature;
        self.names.clear();
        #[derive(Deserialize)]
        struct Named {
            id: String,
            thread_name: String,
        }
        let names = &mut self.names;
        lines_forward(&self.index, INDEX_MAX, |bytes| {
            if let Ok(named) = serde_json::from_slice::<Named>(bytes) {
                names.insert(named.id, named.thread_name.trim().to_string());
            }
            true
        });
        names.retain(|_, name| !name.is_empty());
    }

    /// The files of the sessions shown; of a session taken back to an earlier message, which
    /// has several, the latest.
    fn shown(&self) -> Vec<&Transcript> {
        let mut newest: HashMap<&str, &Transcript> = HashMap::new();
        for file in self.files.values() {
            let t = &file.transcript;
            let Some(cwd) = &t.cwd else {
                continue;
            };
            if file.aside || self.ignored.iter().any(|folder| cwd.starts_with(folder)) {
                continue;
            }
            let entry = newest.entry(t.session_id.as_str()).or_insert(t);
            if t.modified_at > entry.modified_at {
                *entry = t;
            }
        }
        newest.into_values().collect()
    }

    /// Each session shown and its file.
    pub fn files(&self) -> Vec<(String, PathBuf)> {
        self.shown()
            .into_iter()
            .map(|t| (t.session_id.clone(), t.path.clone()))
            .collect()
    }

    /// The last message of each session, one line.
    pub fn previews(&self) -> HashMap<String, String> {
        self.shown()
            .into_iter()
            .filter_map(|t| Some((t.session_id.clone(), t.preview.clone()?)))
            .collect()
    }

    /// The sessions that changed since they were last handed out (time alone turns « À relire »
    /// into « Au repos »).
    pub fn take_updates(&mut self, now: i64) -> Vec<Update> {
        let updates: Vec<Update> = self
            .shown()
            .into_iter()
            .map(|t| Update {
                state: t.state(now),
                summary: t.summary(),
                transcript: Transcript {
                    names: Names {
                        custom_title: self.names.get(&t.session_id).cloned(),
                        ai_title: None,
                    },
                    ..t.clone()
                },
            })
            .collect();
        let current: HashSet<&str> = updates
            .iter()
            .map(|u| u.transcript.session_id.as_str())
            .collect();
        self.handed.retain(|id, _| current.contains(id.as_str()));
        let changed: Vec<Update> = updates
            .into_iter()
            .filter(|u| self.handed.get(&u.transcript.session_id) != Some(u))
            .collect();
        for update in &changed {
            self.handed
                .insert(update.transcript.session_id.clone(), update.clone());
        }
        changed
    }

    /// An update could not be saved: hand it out again next time.
    pub fn forget(&mut self, session_id: &str) {
        self.handed.remove(session_id);
    }
}

/// The folders `<year>/<month>/<day>`, the latest first, at most `limit`.
fn day_folders(sessions: &Path, limit: usize) -> Vec<PathBuf> {
    let mut days = Vec::new();
    for year in numbered(sessions) {
        for month in numbered(&year) {
            for day in numbered(&month) {
                if days.len() == limit {
                    return days;
                }
                days.push(day);
            }
        }
    }
    days
}

/// The folders named by a number, the greatest first.
fn numbered(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| Some((entry.file_name().to_str()?.parse().ok()?, entry.path())))
        .collect();
    found.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
    found.into_iter().map(|(_, path)| path).collect()
}

fn read(path: &Path, size: u64, modified_at: i64, previous: Option<&Read>) -> Option<Read> {
    let mut file = Read {
        transcript: Transcript {
            session_id: thread_id_of(path)?.to_string(),
            path: path.to_path_buf(),
            size,
            modified_at,
            agent: AgentKind::Codex,
            ..Transcript::default()
        },
        aside: false,
    };
    // The start never changes: kept when the file only grew.
    match previous.filter(|p| p.transcript.title.is_some() && size >= p.transcript.size) {
        Some(previous) => {
            let (t, before) = (&mut file.transcript, &previous.transcript);
            t.cwd = before.cwd.clone();
            t.entrypoint = before.entrypoint.clone();
            t.title = before.title.clone();
            t.started_at = before.started_at;
            file.aside = previous.aside;
        }
        None => read_head(&mut file),
    }
    if !file.aside {
        let known = previous.map(|p| &p.transcript).filter(|p| size >= p.size);
        read_tail(&mut file.transcript, known);
    }
    Some(file)
}

/// The first line (folder, start, where it was started), then the user's first message.
fn read_head(file: &mut Read) {
    let path = file.transcript.path.clone();
    let mut first = true;
    lines_forward(&path, HEAD_BUDGET, |bytes| {
        let Some(record) = Record::parse(bytes) else {
            return true;
        };
        let t = &mut file.transcript;
        // A session started from another one copies its first line further on.
        if first && record.kind == Kind::SessionMeta {
            first = false;
            let meta = &record.payload;
            t.cwd = rollout::text(meta, "cwd").map(PathBuf::from);
            t.started_at = rollout::text(meta, "timestamp")
                .and_then(parse_timestamp)
                .or_else(|| record.at());
            t.entrypoint = entrypoint(&meta["source"]);
            file.aside = is_aside(meta);
            return !file.aside;
        }
        match record.prompt() {
            Some((typed, _)) => {
                t.title = Some(first_line(&typed, TITLE_CHARS)).filter(|t| !t.is_empty());
                t.title.is_none()
            }
            None => true,
        }
    });
}

/// `codex-cli` for a terminal, `codex-vscode` for the editor extension (and what else runs
/// Codex's server).
fn entrypoint(source: &Value) -> Option<String> {
    source.as_str().map(|source| format!("codex-{source}"))
}

/// A subagent, a review, Codex's own upkeep, or a script (`codex exec`, Codex as an MCP
/// server), as `claude -p` and the subagents are for Claude Code.
fn is_aside(meta: &Value) -> bool {
    let source = &meta["source"];
    let scripted = source
        .as_str()
        .is_some_and(|s| matches!(s, "exec" | "mcp" | "subagent" | "internal"));
    let internal = source
        .as_object()
        .is_some_and(|s| s.contains_key("subagent") || s.contains_key("internal"));
    let thread = rollout::text(meta, "thread_source");
    scripted || internal || thread.is_some_and(|t| t != "user")
}

/// From the end: the last mark of a turn tells the state; the last messages, the summary and
/// the preview.
fn read_tail(t: &mut Transcript, known: Option<&Transcript>) {
    let Ok(mut file) = File::open(&t.path) else {
        return;
    };
    let mut turn = None;
    let (path_size, known_size) = (t.size, known.map_or(0, |k| k.size));
    let known_prompt = known.and_then(|k| k.last_prompt_at);
    lines_backward(&mut file, path_size, TAIL_BUDGET, |offset, bytes| {
        let Some(record) = Record::parse(bytes) else {
            return true;
        };
        let mark = record.turn();
        if turn.is_none() {
            // What was written after the turn ended (the tokens, a setting) is no activity.
            let ended = mark.is_some_and(|mark| mark != Turn::Started);
            if ended || t.last_entry_at.is_none() {
                t.last_entry_at = record.at().or(t.last_entry_at);
            }
            if let Some(mark) = mark {
                turn = Some(mark);
                if mark == Turn::Finished {
                    let said = rollout::text(&record.payload, "last_agent_message");
                    t.answer = said.map(str::to_string);
                }
            }
        }
        if t.last_prompt_at.is_none() && offset < known_size {
            t.last_prompt_at = known_prompt;
        }
        if let Some((typed, _)) = record.prompt() {
            t.preview = t.preview.take().or_else(|| preview_line(&typed));
            t.last_prompt_at = t.last_prompt_at.or_else(|| record.at());
        } else if let Some((answer, _)) = record.answer() {
            t.preview = t.preview.take().or_else(|| preview_line(&answer));
            if turn == Some(Turn::Finished) && t.answer.is_none() {
                t.answer = Some(answer);
            }
        }
        turn.is_none() || t.preview.is_none() || t.last_prompt_at.is_none()
    });
    t.last = match turn {
        Some(Turn::Finished) => Last::Answer,
        Some(Turn::Failed) => Last::Failed,
        Some(Turn::Interrupted) => Last::Interrupted,
        Some(Turn::Started) => Last::Working,
        // A turn longer than what was read; nothing at all before the first message.
        None if t.preview.is_some() => Last::Working,
        None => Last::Nothing,
    };
    if t.last != Last::Answer {
        t.answer = None;
    }
    if t.last_prompt_at.is_none() && t.preview.is_some() {
        lines_backward(&mut file, path_size, PROMPT_BUDGET, |_, bytes| {
            if !rollout::may_hold_words(bytes) {
                return true;
            }
            let said = Record::parse(bytes).filter(|r| r.prompt().is_some());
            t.last_prompt_at = said.and_then(|r| r.at());
            t.last_prompt_at.is_none()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::samples::{
        START, answer, append, event, finished, item, meta, path, prompt, record, started, thread,
        tokens, touch,
    };
    use super::*;
    use crate::model::SessionState;
    use serde_json::json;

    const MINUTE: i64 = 60_000;

    /// Thread `n`, last written at `at`.
    fn write(home: &Path, n: u32, at: i64, lines: &[String]) -> PathBuf {
        let path = path(home, n);
        append(&path, lines);
        touch(&path, at);
        path
    }

    fn only(scanner: &mut Scanner, now: i64) -> Update {
        scanner.scan(now);
        let mut updates = scanner.take_updates(now);
        assert_eq!(updates.len(), 1);
        updates.remove(0)
    }

    #[test]
    fn a_session_tells_its_folder_its_title_and_its_state() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let path = write(
            home,
            1,
            START + 2_000,
            &[
                meta(1, "/w/app", json!({"source": "vscode"})),
                started(START + 1_000),
                prompt(START + 1_000, "Ajoute l'export CSV\navec les filtres"),
                answer(START + 2_000, "Je regarde.", "commentary"),
            ],
        );
        let mut scanner = Scanner::new(home, &[]);
        let update = only(&mut scanner, START + 3_000);
        let t = &update.transcript;
        assert_eq!(t.agent, AgentKind::Codex);
        assert_eq!(t.session_id, thread(1));
        assert_eq!(t.cwd.as_deref(), Some(Path::new("/w/app")));
        assert_eq!(t.title.as_deref(), Some("Ajoute l'export CSV"));
        assert_eq!(t.entrypoint.as_deref(), Some("codex-vscode"));
        assert_eq!(t.started_at, Some(START));
        assert_eq!(t.last_prompt_at, Some(START + 1_000));
        assert_eq!(t.last_activity_at(), START + 2_000);
        assert_eq!(update.state, SessionState::Running);
        assert_eq!(scanner.previews()[&thread(1)], "Je regarde.");
        assert_eq!(scanner.files(), vec![(thread(1), path.clone())]);

        // Nothing new: nothing read, nothing handed out.
        assert_eq!(scanner.scan(START + 4_000), 0);
        assert!(scanner.take_updates(START + 4_000).is_empty());

        // The turn ends; what Codex writes after it is no activity.
        append(
            &path,
            &[
                finished(
                    START + 9_000,
                    "Export ajouté.\nFait — export.\nSuite — tests.",
                ),
                tokens(START + 9_500, 10, 0, 1),
            ],
        );
        touch(&path, START + 9_500);
        let update = only(&mut scanner, START + 10_000);
        assert_eq!(update.state, SessionState::Review);
        assert_eq!(update.transcript.last_activity_at(), START + 9_000);
        assert_eq!(update.transcript.last_prompt_at, Some(START + 1_000));
        assert!(update.summary.unwrap().starts_with("Fait — export."));
    }

    #[test]
    fn the_last_mark_of_a_turn_tells_the_state() {
        let state = |end: Option<String>, later: i64| {
            let dir = tempfile::tempdir().unwrap();
            let mut lines = vec![
                meta(1, "/w/app", json!({})),
                started(START),
                prompt(START, "Corrige"),
            ];
            lines.extend(end);
            write(dir.path(), 1, START + 1_000, &lines);
            only(&mut Scanner::new(dir.path(), &[]), START + later).state
        };
        let at = START + 1_000;
        let failed = event(
            at,
            json!({"type": "task_complete", "turn_id": "u", "last_agent_message": null,
                   "error": {"message": "stream disconnected"}}),
        );
        let stopped = event(
            at,
            json!({"type": "turn_aborted", "turn_id": "u", "reason": "interrupted"}),
        );
        assert_eq!(state(None, 2_000), SessionState::Running);
        // Waiting for an approval, or closed in the middle: the file does not tell.
        assert_eq!(state(None, 11 * MINUTE), SessionState::Idle);
        assert_eq!(
            state(Some(finished(at, "Fait.")), 2_000),
            SessionState::Review
        );
        assert_eq!(state(Some(failed), 2_000), SessionState::Error);
        assert_eq!(state(Some(stopped), 2_000), SessionState::Idle);
    }

    #[test]
    fn scripts_subagents_and_temporary_folders_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let session = |n: u32, cwd: &str, more: Value| {
            write(
                home,
                n,
                START,
                &[meta(n, cwd, more), prompt(START, "Bonjour")],
            );
        };
        session(1, "/w/app", json!({}));
        session(2, "/w/app", json!({"source": "exec"}));
        session(3, "/w/app", json!({"source": {"subagent": "review"}}));
        session(4, "/w/app", json!({"thread_source": "subagent"}));
        session(5, "/scratch/x", json!({}));
        session(6, "/w/app", json!({"source": "mcp"}));
        session(7, "/w/app", json!({"thread_source": "user"}));
        let mut scanner = Scanner::new(home, &[PathBuf::from("/scratch")]);
        scanner.scan(START);
        let mut ids: Vec<String> = scanner.files().into_iter().map(|(id, _)| id).collect();
        ids.sort();
        assert_eq!(ids, vec![thread(1), thread(7)]);
    }

    #[test]
    fn a_session_goes_by_the_name_the_user_gave_it() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        write(
            home,
            1,
            START,
            &[meta(1, "/w/app", json!({})), prompt(START, "Corrige")],
        );
        let index = home.join("session_index.jsonl");
        let named = |name: &str| {
            json!({"id": thread(1), "thread_name": name, "updated_at": "2026-12-16T10:00:00Z"})
                .to_string()
        };
        append(&index, &[named("Premier nom"), named("Export CSV")]);
        let mut scanner = Scanner::new(home, &[]);
        let name = |update: Update| update.transcript.names.custom_title;
        assert_eq!(
            name(only(&mut scanner, START)).as_deref(),
            Some("Export CSV")
        );
        append(&index, &[named("")]);
        assert_eq!(name(only(&mut scanner, START)), None);
    }

    #[test]
    fn a_session_taken_back_goes_on_in_its_latest_file() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let first = write(
            home,
            1,
            START,
            &[meta(1, "/w/app", json!({})), prompt(START, "Avant")],
        );
        let later = first.with_file_name(format!(
            "rollout-2026-12-16T11-00-00-{}_{}.jsonl",
            thread(1),
            thread(9)
        ));
        append(
            &later,
            &[meta(1, "/w/app", json!({})), prompt(START + 5_000, "Après")],
        );
        touch(&later, START + 5_000);
        let mut scanner = Scanner::new(home, &[]);
        let update = only(&mut scanner, START + 6_000);
        assert_eq!(update.transcript.path, later);
        assert_eq!(update.transcript.title.as_deref(), Some("Après"));
    }

    #[test]
    fn an_old_session_taken_up_again_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        // Ten later days: its folder is past those looked at on every round.
        for day in 17..=27 {
            std::fs::create_dir_all(home.join(format!("sessions/2026/12/{day}"))).unwrap();
        }
        let now = START + 11 * 24 * 60 * MINUTE;
        let old = write(
            home,
            1,
            START,
            &[meta(1, "/w/app", json!({})), prompt(START, "Ancienne")],
        );
        let mut scanner = Scanner::new(home, &[]);
        scanner.scan(now);
        assert!(scanner.files().is_empty(), "older than the list");
        append(&old, &[prompt(now, "Reprise")]);
        touch(&old, now);
        scanner.scan(now + 10_000);
        assert!(scanner.files().is_empty(), "not at each round");
        scanner.scan(now + FULL_ROUND_MS);
        assert_eq!(scanner.files().len(), 1);
    }

    #[test]
    fn without_codex_nothing_is_read() {
        let dir = tempfile::tempdir().unwrap();
        for home in [dir.path().join(".codex"), PathBuf::new()] {
            let mut scanner = Scanner::new(&home, &[]);
            assert_eq!(scanner.scan(START), 0);
            assert!(scanner.take_updates(START).is_empty());
            assert!(scanner.files().is_empty() && scanner.previews().is_empty());
        }
    }

    #[test]
    fn a_started_session_without_a_message_waits() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            1,
            START,
            &[
                meta(1, "/w/app", json!({})),
                record("turn_context", START, json!({"model": "gpt-5.5"})),
                item(START, json!({"type": "Reasoning", "id": "r"})),
            ],
        );
        let update = only(&mut Scanner::new(dir.path(), &[]), START);
        assert_eq!(update.transcript.title, None);
        assert_eq!(update.state, SessionState::Idle);
    }
}
