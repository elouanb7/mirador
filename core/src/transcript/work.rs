//! The work of a conversation, from its transcript, for « À relire » ([`crate::review_sheet`]).
//! What is specific to Claude Code stays here: its tools' names, what it keeps beside their
//! results, the notes it writes when a command left running ends. Another tool's lines are
//! translated into these first ([`super::format`]).
//!
//! - The files changed: those of its edit tools, once their result came back without an error,
//!   and those a command changed, when Claude Code kept their lines (`bashEditDiff`).
//! - The commands, with their exit code when it is known: `Exit code N` on an error, 0 without
//!   one; none for a command interrupted, stopped, or left running (its end comes later, in a
//!   `<task-notification>`).
//!
//! A transcript is read whole the first time, then only what Claude Code appended; a transcript
//! whose date and size did not change is not read again.

use super::format::Format;
use super::{Entry, Line, ToolCall, without_styles};
use crate::checks::{self, Outcome};
use crate::conversation::{input_diff, patch_lines};
use crate::review_sheet::{FileChange, ReviewScope, ReviewSheet, Work, WorkEvent};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// A transcript larger than this is read from this far before its end only.
const READ_BUDGET: u64 = 512 * 1024 * 1024;
/// Transcripts kept, most recently read last: the sessions to review at once.
const CACHED_FILES: usize = 12;
/// Kept of a command's output to judge it: its start and its end.
const OUTPUT_BYTES: usize = 64 * 1024;

/// Reads the work of conversations, keeping what was decoded per transcript.
#[derive(Default)]
pub struct WorkReader {
    files: Vec<CachedFile>,
}

struct CachedFile {
    path: PathBuf,
    modified_at: i64,
    /// Where reading started (0 unless the file was too long), and just after the last
    /// complete line read.
    start: u64,
    end: u64,
    format: Format,
    decoder: Decoder,
    work: Work,
}

impl WorkReader {
    /// The review of the transcript's work. `cwd`: the session's folder.
    pub fn sheet(
        &mut self,
        path: &Path,
        cwd: Option<&Path>,
        scope: ReviewScope,
    ) -> io::Result<ReviewSheet> {
        let file = self.decoded(path)?;
        let mut sheet = file.work.sheet(scope, cwd);
        sheet.complete = file.start == 0;
        Ok(sheet)
    }

    fn decoded(&mut self, path: &Path) -> io::Result<&CachedFile> {
        let meta = std::fs::metadata(path)?;
        let size = meta.len();
        let modified_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        let cached = self
            .files
            .iter()
            .position(|f| f.path == path)
            .map(|i| self.files.remove(i))
            // Rewritten rather than appended to: start over.
            .filter(|f| size > f.end || size == f.end && modified_at == f.modified_at);
        let mut cached = match cached {
            Some(file) => file,
            None => CachedFile {
                path: path.to_path_buf(),
                modified_at,
                start: start_offset(path, size)?,
                end: start_offset(path, size)?,
                format: Format::of(path),
                decoder: Decoder::default(),
                work: Work::default(),
            },
        };
        if size > cached.end {
            cached.read_appended(size)?;
        }
        cached.modified_at = modified_at;
        let excess = (self.files.len() + 1).saturating_sub(CACHED_FILES);
        self.files.drain(..excess);
        self.files.push(cached);
        Ok(&self.files[self.files.len() - 1])
    }
}

/// Where reading starts: the file's start, or the first line of its last [`READ_BUDGET`] bytes.
fn start_offset(path: &Path, size: u64) -> io::Result<u64> {
    if size <= READ_BUDGET {
        return Ok(0);
    }
    let from = size - READ_BUDGET;
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut skipped = Vec::new();
    let read = BufReader::new(file).read_until(b'\n', &mut skipped)?;
    Ok(from + read as u64)
}

impl CachedFile {
    /// Decodes the complete lines appended since the last read.
    fn read_appended(&mut self, size: u64) -> io::Result<()> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(self.end))?;
        let mut reader = BufReader::with_capacity(1 << 20, file.take(size - self.end));
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = reader.read_until(b'\n', &mut line)?;
            // The end, or a line still being written: left for the next read.
            if read == 0 || line.last() != Some(&b'\n') {
                return Ok(());
            }
            for parsed in self.format.lines(&line, self.end) {
                let work = &mut self.work;
                self.decoder.take(&parsed, &mut |event| work.take(event));
            }
            self.end += read as u64;
        }
    }
}

/// Turns a transcript's lines into the steps of the work.
#[derive(Default)]
pub struct Decoder {
    /// The calls waiting for their result, by id.
    pending: HashMap<String, ToolCall>,
}

impl Decoder {
    pub fn take(&mut self, line: &Line, each: &mut impl FnMut(WorkEvent)) {
        if line.sidechain {
            return;
        }
        self.take_results(line, each);
        for (id, exit_code) in ended_commands(line) {
            each(WorkEvent::Ended { id, exit_code });
        }
        if let Some(text) = line.queued_prompt() {
            each(WorkEvent::Addition { text });
            return;
        }
        match line.entry() {
            Some(Entry::Prompt { text }) => each(WorkEvent::Request { text }),
            Some(Entry::Assistant {
                texts,
                tools,
                error,
                ..
            }) => {
                if !error {
                    texts
                        .into_iter()
                        .for_each(|text| each(WorkEvent::Said { text }));
                }
                for call in tools {
                    match (call.name.as_str(), &call.id) {
                        ("Agent" | "Task", _) => each(WorkEvent::Delegated),
                        (name, Some(id)) if is_followed(name) => {
                            self.pending.insert(id.clone(), call);
                        }
                        _ => {}
                    }
                }
            }
            Some(Entry::ToolResult | Entry::Interrupted) | None => {}
        }
    }

    fn take_results(&mut self, line: &Line, each: &mut impl FnMut(WorkEvent)) {
        for output in line.tool_outputs() {
            let Some(call) = self.pending.remove(&output.tool_use_id) else {
                continue;
            };
            let kept = line.tool_use_result.as_ref();
            if call.name == "Bash" {
                let command = call.input.get("command").and_then(Value::as_str);
                let Some(command) = command else { continue };
                if let Some(kept) = kept.filter(|r| !r.command_changes.is_empty())
                    && !brings_others_work(command)
                {
                    for change in kept.command_changes.clone() {
                        each(WorkEvent::Changed(change));
                    }
                }
                // Refused, or stopped before it started: nothing ran.
                let Some(exit_code) = exit_code(&output.text, output.is_error) else {
                    continue;
                };
                let unfinished = kept.is_some_and(|r| {
                    r.interrupted
                        || r.background_task.is_some()
                        || r.code_meaning.is_some()
                        || r.code_unknown
                });
                each(WorkEvent::Ran {
                    id: output.tool_use_id.clone(),
                    command: command.to_string(),
                    outcome: Outcome {
                        exit_code: exit_code.filter(|_| !unfinished),
                        output: without_styles(&ends_of(&output.text)),
                        hidden_failure: kept.is_some_and(|r| r.hidden_failure.is_some()),
                    },
                    at: line.at().unwrap_or(0),
                });
            } else if !output.is_error
                && let Some(change) = edited(&call, kept.and_then(|r| r.kind.as_deref()), || {
                    patch_lines(&output.patch)
                })
            {
                each(WorkEvent::Changed(change));
            }
        }
    }
}

/// The tools whose result matters here.
fn is_followed(name: &str) -> bool {
    ["Bash", "Edit", "MultiEdit", "Write", "NotebookEdit"].contains(&name)
}

/// The command moves the files to another commit (`git merge`, `git pull`, `git switch`…): what
/// it changes was written elsewhere, it is not this conversation's work.
fn brings_others_work(command: &str) -> bool {
    checks::commands(command).iter().any(|words| {
        if words.first().is_none_or(|w| w != "git") {
            return false;
        }
        let mut rest = words[1..].iter().map(String::as_str);
        let sub = loop {
            match rest.next() {
                Some("-C" | "-c") => {
                    rest.next();
                }
                Some(word) if word.starts_with('-') => {}
                other => break other,
            }
        };
        match sub {
            Some("checkout") => !rest.any(|w| w == "--"),
            Some(sub) => [
                "merge",
                "pull",
                "switch",
                "rebase",
                "reset",
                "stash",
                "cherry-pick",
                "revert",
                "worktree",
                "clone",
            ]
            .contains(&sub),
            None => false,
        }
    })
}

/// What an edit tool did to its file.
fn edited(
    call: &ToolCall,
    kind: Option<&str>,
    patch: impl FnOnce() -> Vec<String>,
) -> Option<FileChange> {
    let path = ["file_path", "notebook_path"]
        .iter()
        .find_map(|key| call.input.get(key)?.as_str())?;
    let created = kind == Some("create");
    let mut lines = patch();
    if lines.is_empty() {
        lines = input_diff(call);
        // A whole new file: its lines are numbered from the first one.
        if created && !lines.is_empty() {
            lines.insert(0, format!("@@ -0,0 +1,{} @@", lines.len()));
        }
    }
    Some(FileChange {
        path: path.to_string(),
        created,
        deleted: kind == Some("delete"),
        lines,
    })
}

/// `Some(Some(0))` without an error, `Some(Some(N))` for `Exit code N`, `Some(None)` when the
/// command started and its code is not told (it ran out of time), `None` when it did not run.
fn exit_code(text: &str, is_error: bool) -> Option<Option<i32>> {
    if !is_error {
        return Some(Some(0));
    }
    let text = text.trim_start();
    let code = text.strip_prefix("Exit code ").map(|rest| {
        rest.chars()
            .take_while(|c| c.is_ascii_digit() || *c == '-')
            .collect::<String>()
            .parse()
            .ok()
    });
    match code {
        Some(code) => Some(code),
        None => text.contains("timed out").then_some(None),
    }
}

/// A long output's start and end: where a tool says how it went.
fn ends_of(text: &str) -> String {
    if text.len() <= OUTPUT_BYTES {
        return text.to_string();
    }
    let half = OUTPUT_BYTES / 2;
    let mut start = half;
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = text.len() - half;
    while !text.is_char_boundary(end) {
        end += 1;
    }
    format!("{}\n{}", &text[..start], &text[end..])
}

/// The commands left running whose end this line tells, with their exit code:
/// `<task-notification>…<tool-use-id>…</tool-use-id>…<summary>Background command "…" completed
/// (exit code 0)</summary>`. Claude Code writes the same note on more than one line.
fn ended_commands(line: &Line) -> Vec<(String, Option<i32>)> {
    const OPEN: &str = "<task-notification>";
    let mut notes: Vec<&str> = line.raw_texts();
    notes.extend(line.content.as_deref());
    if let Some(prompt) = line.attachment.as_ref().and_then(|a| a.prompt.as_ref()) {
        notes.extend(prompt.as_str());
        notes.extend(
            prompt
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|b| b.get("text")?.as_str()),
        );
    }
    // Only what Claude Code writes itself: the agent may quote such a note.
    if line.kind.as_deref() == Some("assistant") {
        return Vec::new();
    }
    notes
        .into_iter()
        .filter(|text| text.trim_start().starts_with(OPEN))
        .flat_map(|text| text.split(OPEN).skip(1))
        .filter_map(|note| {
            let field = |name: &str| {
                let (_, rest) = note.split_once(&format!("<{name}>"))?;
                Some(rest.split_once(&format!("</{name}>"))?.0.trim())
            };
            let summary = field("summary")?;
            if !summary.starts_with("Background command") {
                return None;
            }
            // After the command's own name, which may hold anything.
            let end = summary.rsplit('"').next().unwrap_or(summary);
            let code = end
                .split_once("exit code ")
                .map(|(_, code)| code.trim_end_matches([')', '.', ' ']))
                .and_then(|code| code.parse().ok());
            Some((field("tool-use-id")?.to_string(), code))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::CheckResult;
    use crate::transcript::tests::{assistant, user};
    use serde_json::json;
    use std::io::Write;

    const AT: &str = "2026-12-01T10:00:00.000Z";

    fn call(id: &str, name: &str, input: Value) -> String {
        assistant(
            json!([{"type": "tool_use", "id": id, "name": name, "input": input}]),
            "tool_use",
            AT,
        )
    }

    fn result(id: &str, content: &str, is_error: bool, kept: Value) -> String {
        json!({"type": "user", "isSidechain": false, "uuid": format!("r-{id}"), "timestamp": AT,
               "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": id,
                           "content": content, "is_error": is_error}]},
               "toolUseResult": kept, "cwd": "/w/app", "sessionId": "s1"})
        .to_string()
    }

    fn said(text: &str) -> String {
        assistant(json!([{"type": "text", "text": text}]), "end_turn", AT)
    }

    fn file(lines: &[String]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
        file
    }

    fn sheet(lines: &[String]) -> ReviewSheet {
        WorkReader::default()
            .sheet(
                file(lines).path(),
                Some(Path::new("/w/app")),
                ReviewScope::LastRequest,
            )
            .unwrap()
    }

    #[test]
    fn reads_a_task_from_its_request_to_its_report() {
        let patch = json!([{"oldStart": 3, "oldLines": 1, "newStart": 3, "newLines": 1,
                            "lines": ["-a", "+b"]}]);
        let sheet = sheet(&[
            user("Corrige le total", AT),
            said("Je regarde."),
            call(
                "e1",
                "Edit",
                json!({"file_path": "/w/app/src/a.rs", "old_string": "a", "new_string": "b"}),
            ),
            result(
                "e1",
                "ok",
                false,
                json!({"filePath": "/w/app/src/a.rs", "structuredPatch": patch}),
            ),
            call(
                "w1",
                "Write",
                json!({"file_path": "/w/app/src/new.rs", "content": "one\ntwo"}),
            ),
            result(
                "w1",
                "ok",
                false,
                json!({"type": "create", "structuredPatch": []}),
            ),
            call(
                "e2",
                "Edit",
                json!({"file_path": "/w/app/src/no.rs", "old_string": "a", "new_string": "b"}),
            ),
            result("e2", "refused", true, json!("Error: refused")),
            call("b1", "Bash", json!({"command": "cargo test"})),
            result(
                "b1",
                "x",
                false,
                json!({"stdout": "\u{1b}[1mtest result: ok\u{1b}[0m. 3 passed; 0 failed", "stderr": ""}),
            ),
            said("Fait — Le total.\nÀ valider — L'arrondi."),
        ]);
        assert_eq!(sheet.request.as_deref(), Some("Corrige le total"));
        assert_eq!(sheet.closing.done.as_deref(), Some("Le total."));
        let files: Vec<_> = sheet
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.created, f.added, f.removed))
            .collect();
        assert_eq!(
            files,
            [("src/new.rs", true, 2, 0), ("src/a.rs", false, 1, 1)]
        );
        assert_eq!(sheet.files[0].lines[0], "@@ -0,0 +1,2 @@");
        assert_eq!(sheet.checks.len(), 1);
        assert_eq!(sheet.checks[0].result, CheckResult::Passed);
        assert_eq!(
            sheet.checks[0].proof.as_deref(),
            Some("test result: ok. 3 passed; 0 failed")
        );
        assert!(sheet.complete && !sheet.delegated);
    }

    #[test]
    fn reads_the_files_a_command_changed() {
        let diff = json!({"files": [
            {"filePath": "/w/app/a.rs", "hunks": [{"oldStart": 1, "oldLines": 1, "newStart": 1,
             "newLines": 1, "lines": ["-a", "+b"]}]},
            {"filePath": "/w/app/new.rs", "hunks": [{"oldStart": 0, "oldLines": 0, "newStart": 1,
             "newLines": 1, "lines": ["+b"]}]}],
            "moreFiles": 1, "changedFiles": ["/w/app/a.rs", "/w/app/new.rs", "/w/app/big.json"]});
        let sheet = sheet(&[
            user("x", AT),
            call("b1", "Bash", json!({"command": "python3 fix.py"})),
            result("b1", "", false, json!({"stdout": "", "bashEditDiff": diff})),
        ]);
        let files: Vec<_> = sheet
            .files
            .iter()
            .map(|f| (f.name.as_str(), f.created, f.partial, f.added))
            .collect();
        assert_eq!(
            files,
            [
                ("big.json", false, true, 0),
                ("new.rs", true, false, 1),
                ("a.rs", false, false, 1)
            ]
        );
        assert_eq!(sheet.checks, []);
    }

    #[test]
    fn what_git_brings_is_not_the_agents_work() {
        assert!(brings_others_work("cd app && git -C x merge main"));
        assert!(brings_others_work("git checkout main"));
        assert!(!brings_others_work("git checkout -- src/a.rs"));
        assert!(!brings_others_work("python3 fix.py && git add -A"));
        let diff = json!({"files": [], "moreFiles": 1, "changedFiles": ["/w/app/a.rs"]});
        let sheet = sheet(&[
            user("x", AT),
            call("b1", "Bash", json!({"command": "git merge main"})),
            result("b1", "", false, json!({"stdout": "", "bashEditDiff": diff})),
        ]);
        assert_eq!(sheet.files, []);
    }

    #[test]
    fn a_failure_is_a_failure() {
        let sheet = sheet(&[
            user("x", AT),
            call("b1", "Bash", json!({"command": "cargo test"})),
            result(
                "b1",
                "Exit code 101\nerror: test failed",
                true,
                json!("Error: Exit code 101"),
            ),
            call(
                "b2",
                "Bash",
                json!({"command": "cargo clippy | grep warning"}),
            ),
            result(
                "b2",
                "",
                false,
                json!({"stdout": "", "hiddenRunFailure": "other"}),
            ),
            call("b3", "Bash", json!({"command": "npm run build"})),
            result(
                "b3",
                "The user doesn't want to proceed",
                true,
                json!("User rejected tool use"),
            ),
            call("b4", "Bash", json!({"command": "npx tsc"})),
            result("b4", "", false, json!({"stdout": "", "interrupted": true})),
        ]);
        let checks: Vec<_> = sheet
            .checks
            .iter()
            .map(|c| (c.command.as_str(), c.result))
            .collect();
        assert_eq!(
            checks,
            [
                ("cargo clippy", CheckResult::Failed),
                ("cargo test", CheckResult::Failed),
                ("npx tsc", CheckResult::Unknown)
            ]
        );
    }

    #[test]
    fn a_command_left_running_ends_in_a_note() {
        let note = |id: &str, end: &str| {
            json!({"type": "queue-operation", "operation": "enqueue", "timestamp": AT,
                   "sessionId": "s1", "content": format!(
                "<task-notification>\n<task-id>b</task-id>\n<tool-use-id>{id}</tool-use-id>\n\
                 <status>x</status>\n<summary>Background command \"Run \"all\" tests\" {end}</summary>\n\
                 </task-notification>")})
            .to_string()
        };
        let started = |id: &str, command: &str| {
            [
                call(id, "Bash", json!({"command": command})),
                result(
                    id,
                    "Command running in background with ID: b",
                    false,
                    json!({"stdout": "", "backgroundTaskId": "b"}),
                ),
            ]
        };
        let mut lines = vec![user("x", AT)];
        lines.extend(started("b1", "cargo test"));
        lines.extend(started("b2", "cargo build"));
        lines.extend(started("b3", "cargo clippy"));
        let results = |lines: &[String]| -> Vec<(String, CheckResult)> {
            sheet(lines)
                .checks
                .into_iter()
                .map(|c| (c.command, c.result))
                .collect()
        };
        assert!(
            results(&lines)
                .iter()
                .all(|(_, r)| *r == CheckResult::Unknown)
        );
        lines.push(note("b1", "completed (exit code 0)"));
        lines.push(note("b2", "failed with exit code 101"));
        lines.push(note("b3", "was stopped"));
        assert_eq!(
            results(&lines),
            [
                ("cargo build".to_string(), CheckResult::Failed),
                ("cargo clippy".to_string(), CheckResult::Unknown),
                ("cargo test".to_string(), CheckResult::Passed)
            ]
        );
    }

    #[test]
    fn says_when_the_work_was_shared_with_other_agents() {
        let sheet = sheet(&[
            user("x", AT),
            call("a1", "Agent", json!({"prompt": "do it"})),
            result("a1", "done", false, json!({"status": "completed"})),
        ]);
        assert!(sheet.delegated);
    }

    #[test]
    fn reads_only_what_was_appended() {
        let mut file = file(&[user("Un", AT), said("Fini.")]);
        let mut reader = WorkReader::default();
        let mut read = |path: &Path| {
            reader
                .sheet(path, None, ReviewScope::LastRequest)
                .unwrap()
                .request
        };
        assert_eq!(read(file.path()).as_deref(), Some("Un"));
        let next = user("Deux", AT);
        let (start, end) = next.split_at(20);
        write!(file, "{start}").unwrap();
        assert_eq!(read(file.path()).as_deref(), Some("Un"));
        writeln!(file, "{end}").unwrap();
        assert_eq!(read(file.path()).as_deref(), Some("Deux"));
        // Written again from its start, shorter.
        std::fs::write(file.path(), format!("{}\n", user("Trois", AT))).unwrap();
        assert_eq!(read(file.path()).as_deref(), Some("Trois"));
    }

    #[test]
    fn a_codex_session_is_reviewed_too_and_an_untold_result_is_unknown() {
        use crate::codex::samples::{START, answer, append, finished, item, meta, path, prompt};
        let dir = tempfile::tempdir().unwrap();
        let path = path(dir.path(), 1);
        let ran = |id: &str, command: &str, status: &str, code: Value| {
            item(
                START + 10,
                json!({"type": "CommandExecution", "id": id, "cwd": "/w/app",
                       "command": ["/bin/zsh", "-lc", command], "source": "agent",
                       "status": status, "exit_code": code, "aggregated_output": ""}),
            )
        };
        append(
            &path,
            &[
                meta(1, "/w/app", json!({})),
                prompt(START + 1, "Ajoute l'export"),
                ran("c1", "cargo build", "completed", json!(0)),
                ran("c2", "cargo clippy", "failed", json!(101)),
                ran("c3", "cargo test", "completed", Value::Null),
                item(
                    START + 20,
                    json!({"type": "FileChange", "id": "c4", "status": "completed", "changes": {
                        "/w/app/new.rs": {"type": "add", "content": "un\n"},
                        "/w/app/old.rs": {"type": "delete", "content": "un\ndeux\n"}}}),
                ),
                answer(START + 30, "Export ajouté.", "final_answer"),
                finished(START + 40, "Export ajouté."),
            ],
        );
        let sheet = WorkReader::default()
            .sheet(&path, Some(Path::new("/w/app")), ReviewScope::LastRequest)
            .unwrap();
        assert_eq!(sheet.request.as_deref(), Some("Ajoute l'export"));
        let result = |command: &str| {
            let check = sheet.checks.iter().find(|c| c.command == command);
            check.unwrap().result
        };
        assert_eq!(result("cargo build"), CheckResult::Passed);
        assert_eq!(result("cargo clippy"), CheckResult::Failed);
        assert_eq!(result("cargo test"), CheckResult::Unknown);
        let files: Vec<_> = sheet
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.created, f.deleted))
            .collect();
        assert_eq!(
            files,
            [
                // The latest first.
                ("/w/app/old.rs", false, true),
                ("/w/app/new.rs", true, false)
            ]
        );
    }
}
