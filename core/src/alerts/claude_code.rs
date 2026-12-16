//! Claude Code's side of the alerts: its transcripts read as [`AgentStep`]s.
//!
//! - A command is a `Bash` (or `PowerShell`) call with its result. Claude Code starts the result
//!   of one that ran and failed with « Exit code N »; any other error is a refusal (the user,
//!   a rule) and no step. A command sent to the background has not ended.
//! - An edit is an `Edit` call that went through. `Write` gives the new file only, not what it
//!   replaces: it is no step.
//! - A summary is a `compact_boundary` line: `trigger` (`auto`, `manual`) and `preTokens`.
//! - The subagents' lines are left out: they have their own context and their own files.
//!
//! Live and cheap, as the tokens (`transcript::tokens`): each file is read once, then only what
//! was appended. The first time, only its end is decoded ([`TAIL_BYTES`]); before it, only the
//! summaries are looked for.

use super::{AgentStep, Alert, SessionWatch, Step};
use crate::transcript::{Entry, Line, ToolOutput};
use memchr::memmem;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The last stretch of work fits in it: the steps before the user's last message count for
/// nothing.
const TAIL_BYTES: u64 = 8 * 1024 * 1024;
/// How Claude Code starts the result of a command that ran and failed.
const FAILED: &str = "Exit code ";
/// In the result of a command the user stopped.
const STOPPED: &str = "[Request interrupted by user";

/// What [`Line`] does not read: the size of an answer, and a summary.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Sizes {
    subtype: Option<String>,
    #[serde(rename = "compactMetadata")]
    summary: Option<Summary>,
    message: Option<Measured>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Summary {
    trigger: Option<String>,
    #[serde(rename = "preTokens")]
    tokens_before: Option<u64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Measured {
    usage: Option<Usage>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Usage {
    input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_read_input_tokens: Option<u64>,
}

/// A call whose result is still to come.
enum Call {
    Command(String),
    Edit {
        path: String,
        before: String,
        after: String,
    },
}

/// One transcript, read up to `offset`.
#[derive(Default)]
struct Transcript {
    offset: u64,
    calls: HashMap<String, Call>,
    watch: SessionWatch,
}

/// The transcripts read so far, by path.
#[derive(Default)]
pub struct AlertReader {
    files: HashMap<PathBuf, Transcript>,
}

impl AlertReader {
    /// Reads what was appended to a session's transcript; what stands out in it now.
    pub fn update(&mut self, session_id: &str, path: &Path) -> Vec<Alert> {
        let transcript = self.files.entry(path.to_path_buf()).or_default();
        transcript.read(path);
        transcript.watch.alerts(session_id)
    }

    /// Forgets the transcripts not in `kept`.
    pub fn retain(&mut self, kept: &[&Path]) {
        self.files.retain(|path, _| kept.contains(&path.as_path()));
    }
}

impl Transcript {
    /// Reads the complete lines appended since the last read.
    fn read(&mut self, path: &Path) {
        let Ok(size) = std::fs::metadata(path).map(|m| m.len()) else {
            return;
        };
        if size < self.offset {
            // Rewritten from the start: read again.
            *self = Self::default();
        }
        if size == self.offset {
            return;
        }
        let tail = if self.offset == 0 {
            size.saturating_sub(TAIL_BYTES)
        } else {
            0
        };
        let Ok(mut file) = File::open(path) else {
            return;
        };
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        let summary = memmem::Finder::new(b"compact_boundary");
        let mut reader = BufReader::with_capacity(256 * 1024, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                // A line still being written: read at the next round.
                Ok(_) if line.last() != Some(&b'\n') => break,
                Ok(read) => {
                    if self.offset >= tail || summary.find(&line).is_some() {
                        self.take(&line);
                    }
                    self.offset += read as u64;
                }
            }
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        let Some(line) = Line::parse(bytes) else {
            return;
        };
        let Some(at) = line.at().filter(|_| !line.sidechain) else {
            return;
        };
        match line.kind.as_deref() {
            Some("system") => {
                if let Some(what) = summary_of(bytes) {
                    self.watch.take(AgentStep { at, what });
                }
            }
            Some("assistant") => {
                if let Some(tokens) = context_of(bytes) {
                    self.step(at, Step::ContextRead { tokens });
                }
                if let Some(Entry::Assistant { tools, .. }) = line.entry() {
                    for tool in tools {
                        if let (Some(id), Some(call)) = (tool.id, call_of(&tool.name, &tool.input))
                        {
                            self.calls.insert(id, call);
                        }
                    }
                }
            }
            Some("user") => match line.entry() {
                Some(Entry::Prompt { .. }) => self.user_message(at),
                Some(Entry::ToolResult) => {
                    for output in line.tool_outputs() {
                        if let Some(what) = self
                            .calls
                            .remove(&output.tool_use_id)
                            .and_then(|call| ended(call, &output))
                        {
                            self.step(at, what);
                        }
                    }
                }
                _ => {}
            },
            // Typed while Claude worked.
            _ if line.queued_prompt().is_some() => self.user_message(at),
            _ => {}
        }
    }

    fn step(&mut self, at: i64, what: Step) {
        self.watch.take(AgentStep { at, what });
    }

    fn user_message(&mut self, at: i64) {
        self.step(at, Step::UserMessage);
    }
}

fn call_of(tool: &str, input: &serde_json::Value) -> Option<Call> {
    let text = |key: &str| input.get(key)?.as_str().map(str::to_string);
    match tool {
        "Bash" | "PowerShell" => {
            let background = input.get("run_in_background") == Some(&true.into());
            (!background)
                .then(|| text("command"))
                .flatten()
                .map(Call::Command)
        }
        "Edit" => Some(Call::Edit {
            path: text("file_path")?,
            before: text("old_string")?,
            after: text("new_string")?,
        }),
        _ => None,
    }
}

/// What a call and its result tell; `None` when it did not run.
fn ended(call: Call, output: &ToolOutput) -> Option<Step> {
    match call {
        Call::Command(command) => {
            let failed = output.is_error;
            let ran =
                !failed || (output.text.starts_with(FAILED) && !output.text.contains(STOPPED));
            ran.then_some(Step::CommandEnded { command, failed })
        }
        Call::Edit {
            path,
            before,
            after,
        } => (!output.is_error).then_some(Step::FileEdited {
            path,
            before,
            after,
        }),
    }
}

fn summary_of(bytes: &[u8]) -> Option<Step> {
    let sizes: Sizes = serde_json::from_slice(bytes).ok()?;
    if sizes.subtype.as_deref() != Some("compact_boundary") {
        return None;
    }
    let summary = sizes.summary?;
    Some(Step::ContextSummarized {
        tokens_before: summary.tokens_before?,
        automatic: summary.trigger.as_deref() == Some("auto"),
    })
}

/// What the answer read: input, cache read and cache write. `None` for a line Claude Code wrote
/// itself (no token).
fn context_of(bytes: &[u8]) -> Option<u64> {
    let sizes: Sizes = serde_json::from_slice(bytes).ok()?;
    let usage = sizes.message?.usage?;
    let tokens = usage.input_tokens.unwrap_or(0)
        + usage.cache_read_input_tokens.unwrap_or(0)
        + usage.cache_creation_input_tokens.unwrap_or(0);
    (tokens > 0).then_some(tokens)
}

#[cfg(test)]
mod tests {
    use super::super::AlertKind;
    use super::*;
    use serde_json::{Value, json};
    use std::io::Write;

    /// A transcript written line by line, as Claude Code does.
    struct Sample {
        _dir: tempfile::TempDir,
        path: PathBuf,
        reader: AlertReader,
        second: u32,
    }

    impl Sample {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("session.jsonl");
            File::create(&path).unwrap();
            Self {
                _dir: dir,
                path,
                reader: AlertReader::default(),
                second: 0,
            }
        }

        fn line(&mut self, mut line: Value) {
            self.second += 1;
            line["timestamp"] = json!(format!(
                "2026-12-16T10:{:02}:{:02}.000Z",
                self.second / 60,
                self.second % 60
            ));
            let mut file = File::options().append(true).open(&self.path).unwrap();
            writeln!(file, "{line}").unwrap();
        }

        fn prompt(&mut self, text: &str) {
            self.line(json!({"type": "user", "message": {"role": "user", "content": text}}));
        }

        fn tool(&mut self, name: &str, input: Value, result: &str, is_error: bool) {
            let id = format!("toolu_{}", self.second);
            self.line(json!({"type": "assistant", "message": {"role": "assistant",
                "content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}}));
            self.line(json!({"type": "user", "message": {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": id, "content": result, "is_error": is_error}
            ]}}));
        }

        fn command(&mut self, command: &str, result: &str, is_error: bool) {
            self.tool("Bash", json!({"command": command}), result, is_error);
        }

        fn edit(&mut self, before: &str, after: &str) {
            let input = json!({"file_path": "/w/portail/src/panier.ts",
                "old_string": before, "new_string": after});
            self.tool("Edit", input, "The file has been updated.", false);
        }

        fn answer(&mut self, tokens: u64) {
            self.line(json!({"type": "assistant", "message": {"role": "assistant",
                "content": [{"type": "text", "text": "Fait."}],
                "usage": {"input_tokens": 4, "cache_read_input_tokens": tokens - 4}}}));
        }

        fn summarized(&mut self, trigger: &str, tokens: u64) {
            self.line(json!({"type": "system", "subtype": "compact_boundary",
                "compactMetadata": {"trigger": trigger, "preTokens": tokens}}));
        }

        fn alerts(&mut self) -> Vec<Alert> {
            self.reader.update("s", &self.path)
        }
    }

    #[test]
    fn a_command_failing_three_times_is_told_as_it_happens() {
        let mut sample = Sample::new();
        sample.prompt("Corrige les tests du panier");
        sample.command("npm test", "Exit code 1\n2 failed", true);
        sample.edit("total = 0", "total = prix");
        sample.command("npm test", "Exit code 1\n2 failed", true);
        assert!(sample.alerts().is_empty());
        sample.command(
            "python3 fix.py\nnpm test 2>&1",
            "Exit code 1\n1 failed",
            true,
        );
        let alerts = sample.alerts();
        assert_eq!(alerts.len(), 1);
        assert!(matches!(
            alerts[0].kind,
            AlertKind::RepeatedFailure { times: 3, .. }
        ));
        // Nothing appended: the same alert, the same moment.
        assert_eq!(sample.alerts(), alerts);
        sample.command("npm test", "24 passed", false);
        assert!(sample.alerts().is_empty());
    }

    #[test]
    fn a_refused_a_stopped_or_a_background_command_did_not_fail() {
        let mut sample = Sample::new();
        sample.prompt("Publie la page");
        for _ in 0..4 {
            sample.command(
                "npm run deploy",
                "The user doesn't want to proceed with this tool use.",
                true,
            );
            sample.command(
                "npm run deploy",
                "Exit code 137\n[Request interrupted by user for tool use]",
                true,
            );
            sample.tool(
                "Bash",
                json!({"command": "npm run deploy", "run_in_background": true}),
                "Exit code 1",
                true,
            );
        }
        assert!(sample.alerts().is_empty());
    }

    #[test]
    fn a_message_typed_while_claude_works_settles_what_came_before() {
        let mut sample = Sample::new();
        sample.prompt("Corrige les tests");
        for _ in 0..2 {
            sample.command("npm test", "Exit code 1", true);
        }
        sample.line(
            json!({"type": "attachment", "attachment": {"type": "queued_command",
            "prompt": "Essaie avec l'autre version", "origin": {"kind": "human"}}}),
        );
        sample.command("npm test", "Exit code 1", true);
        assert!(sample.alerts().is_empty());
    }

    #[test]
    fn an_edit_undone_and_made_again_is_told() {
        let mut sample = Sample::new();
        sample.prompt("Arrondis le total");
        sample.edit("Math.floor(total)", "Math.round(total)");
        sample.edit("Math.round(total)", "Math.floor(total)");
        assert!(sample.alerts().is_empty());
        sample.edit("Math.floor(total)", "Math.round(total)");
        let alerts = sample.alerts();
        assert!(matches!(
            &alerts[..],
            [Alert { kind: AlertKind::BackAndForth { path, times: 2 }, .. }]
                if path == "/w/portail/src/panier.ts"
        ));
    }

    #[test]
    fn a_conversation_near_the_size_of_its_last_two_summaries_is_told() {
        let mut sample = Sample::new();
        sample.prompt("Reprends le module des factures");
        sample.answer(366_000);
        sample.summarized("auto", 367_000);
        sample.answer(350_000);
        // One summary does not tell the limit.
        assert!(sample.alerts().is_empty());
        sample.summarized("auto", 371_000);
        sample.answer(60_000);
        assert!(sample.alerts().is_empty());
        sample.answer(340_000);
        assert!(matches!(
            sample.alerts()[..],
            [Alert {
                kind: AlertKind::ContextNearlyFull {
                    tokens: 340_000,
                    limit: 371_000
                },
                ..
            }]
        ));
        // Summarized on the user's demand: there is room again, the limit stays known.
        sample.summarized("manual", 345_000);
        assert!(sample.alerts().is_empty());
        sample.answer(350_000);
        assert_eq!(sample.alerts().len(), 1);
    }

    #[test]
    fn a_subagents_lines_and_unreadable_ones_count_for_nothing() {
        let mut sample = Sample::new();
        sample.prompt("Corrige les tests");
        for index in 0..4 {
            let id = format!("sub_{index}");
            sample.line(
                json!({"type": "assistant", "isSidechain": true, "message": {
                "content": [{"type": "tool_use", "id": id, "name": "Bash",
                    "input": {"command": "npm test"}}]}}),
            );
            sample.line(
                json!({"type": "user", "isSidechain": true, "message": {"content": [
                {"type": "tool_result", "tool_use_id": id, "content": "Exit code 1",
                    "is_error": true}]}}),
            );
            sample.line(json!({"type": "system", "subtype": "compact_boundary",
                "compactMetadata": "none"}));
        }
        assert!(sample.alerts().is_empty());
    }

    #[test]
    fn a_line_being_written_waits_and_a_rewritten_file_is_read_again() {
        let mut sample = Sample::new();
        sample.prompt("Corrige les tests");
        for _ in 0..3 {
            sample.command("npm test", "Exit code 1", true);
        }
        let whole = std::fs::read(&sample.path).unwrap();
        std::fs::write(&sample.path, &whole[..whole.len() - 5]).unwrap();
        assert!(sample.alerts().is_empty());
        std::fs::write(&sample.path, &whole).unwrap();
        assert_eq!(sample.alerts().len(), 1);
        std::fs::write(&sample.path, "").unwrap();
        assert!(sample.alerts().is_empty());
    }

    #[test]
    fn before_the_end_of_a_long_file_only_the_summaries_are_read() {
        let mut sample = Sample::new();
        sample.summarized("auto", 300_000);
        for _ in 0..3 {
            sample.command("npm test", "Exit code 1", true);
        }
        sample.summarized("auto", 301_000);
        // Longer than the end decoded the first time.
        sample.command("cat notes.txt", &"x".repeat(TAIL_BYTES as usize), false);
        sample.answer(290_000);
        let alerts = sample.alerts();
        assert_eq!(alerts.len(), 1);
        assert!(matches!(
            alerts[0].kind,
            AlertKind::ContextNearlyFull { .. }
        ));
    }
}
