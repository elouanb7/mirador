//! The subagents and the background tasks of a Claude Code session, from its files. Read in
//! Claude Code 2.1.312 to 2.1.355; everything here is internal to it and may change.
//!
//! **An agent** has two files beside the transcript, `<session>/subagents/agent-<id>.jsonl` (its
//! conversation, line by line) and `agent-<id>.meta.json`: its type, its description, its model,
//! the call that started it, the agent that made that call (`parentAgentId`), and
//! `finished: true` once it ended by itself, taken out when it is put back to work. One that was
//! stopped has no `finished`: its file ends with « [Request interrupted by user] ».
//!
//! **A command** left running (`run_in_background`, or moved there after its timeout) and **a
//! monitor** start with the result of their call: `backgroundTaskId`, `taskId`; in an agent's
//! file, only the sentence sent to Claude. Their output goes to a temporary file ([`output`]).
//!
//! **The end** of all of them is a `<task-notification>` ([`super::notes`]), in the file of
//! whoever started it or in the transcript; a task stopped by Claude has only the result of
//! `TaskStop`. When Claude Code quits, nothing is written: a task without an end is at work only
//! as long as the process that started it runs.
//!
//! The files are read from their start once, then only what was appended to them; the lines that
//! cannot matter (tools' results, images, Claude Code's own records: nearly all of the bytes) are
//! told by a search and not decoded.

mod output;

use super::format::Format;
use super::notes::TaskNote;
use super::work::start_offset;
use super::{Entry, Line, ToolCall, ToolOutput, tokens};
use crate::conversation::{model_label, tool_parts, tool_words};
use crate::session_tasks::{SessionTask, TaskKind, TaskState};
use crate::util::{first_line, mtime_ms, truncate};
use memchr::memmem;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Sessions kept, most recently read last: more than are ever live at once, for the count of the
/// live ones reads them in turn.
const CACHED_SESSIONS: usize = 64;
/// Calls kept while their result is awaited, the latest: Claude makes a few at a time.
const PENDING_CALLS: usize = 256;
const TITLE_CHARS: usize = 100;
const COMMAND_CHARS: usize = 4_000;
/// A monitor's time when its call does not tell.
const MONITOR_MS: i64 = 300_000;
/// An agent that writes later than this after its end was put back to work.
const END_SLACK_MS: i64 = 1_000;

/// Reads the agents and the tasks of sessions, keeping what was decoded per session.
#[derive(Default)]
pub struct TaskReader {
    sessions: Vec<SessionFiles>,
}

/// What tells a session's tasks apart from those of a process that is gone.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    pub now: i64,
    /// When the process that holds the session started; `None` when none does.
    pub process_started_at: Option<i64>,
}

impl TaskReader {
    /// The tasks of the session, in no order. `cwd`: its folder, to show paths relative to it.
    pub fn read(
        &mut self,
        transcript: &Path,
        cwd: Option<&Path>,
        moment: Moment,
    ) -> io::Result<Vec<SessionTask>> {
        Ok(self.updated(transcript)?.tasks(cwd, moment))
    }

    /// The file an agent's conversation is in; `None` when it is no agent of the session.
    pub fn agent_file(&mut self, transcript: &Path, id: &str) -> io::Result<Option<PathBuf>> {
        let session = self.updated(transcript)?;
        Ok(session.agents.get(id).map(|agent| agent.file.path.clone()))
    }

    /// The file a command's output goes to; `None` when it is not there, or not where Claude
    /// Code puts them.
    pub fn output_file(&mut self, transcript: &Path, id: &str) -> io::Result<Option<File>> {
        let session = self.updated(transcript)?;
        let recorded = session
            .files()
            .find_map(|file| file.started.get(id)?.output.as_deref());
        Ok(output::open(transcript, id, recorded))
    }

    fn updated(&mut self, transcript: &Path) -> io::Result<&SessionFiles> {
        let index = self.sessions.iter().position(|s| s.main.path == transcript);
        let mut session = match index {
            Some(index) => self.sessions.remove(index),
            None => SessionFiles {
                main: TaskFile::new(transcript, false),
                agents: BTreeMap::new(),
            },
        };
        session.update()?;
        let excess = (self.sessions.len() + 1).saturating_sub(CACHED_SESSIONS);
        self.sessions.drain(..excess);
        self.sessions.push(session);
        Ok(&self.sessions[self.sessions.len() - 1])
    }
}

/// A session's transcript and its agents' files.
struct SessionFiles {
    main: TaskFile,
    /// By id.
    agents: BTreeMap<String, AgentFile>,
}

struct AgentFile {
    about: AgentAbout,
    about_modified_at: i64,
    file: TaskFile,
}

/// `agent-<id>.meta.json`, as far as Mirador cares.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AgentAbout {
    agent_type: Option<String>,
    description: Option<String>,
    /// `inherit`, or a model's id; the agent's answers tell the one it had.
    model: Option<String>,
    finished: Option<bool>,
    parent_agent_id: Option<String>,
}

/// One file, read up to `end`.
struct TaskFile {
    path: PathBuf,
    format: Format,
    of_agent: bool,
    modified_at: i64,
    size: u64,
    end: u64,
    /// The calls whose result may start or stop a task.
    calls: VecDeque<(String, Call)>,
    started: HashMap<String, Started>,
    /// By task, in the order written.
    ends: HashMap<String, Vec<End>>,
    /// Each note is written several times: the first one counts.
    notes_read: HashSet<u64>,
    /// Stopped by Claude, by task.
    stopped: HashMap<String, i64>,
    /// Agents whose report came as their call's result.
    reported: HashMap<String, i64>,
    /// What each monitor saw last.
    events: HashMap<String, String>,
    /// For an agent's file: what it says of the agent.
    says: AgentSays,
}

#[derive(Default)]
struct AgentSays {
    first_at: i64,
    /// Its latest answer, or what it was last told.
    last_at: i64,
    /// When the agent that started it told it something: once ended, it goes back to work.
    told_at: Vec<i64>,
    model: Option<String>,
    tokens: Option<u64>,
    last_call: Option<ToolCall>,
    interrupted: bool,
    /// Its latest answer is an error Claude Code wrote.
    failed: bool,
}

struct Call {
    tool: String,
    /// What it is for, in Claude's words.
    description: Option<String>,
    command: Option<String>,
    timeout_ms: Option<i64>,
    persistent: bool,
}

struct Started {
    kind: TaskKind,
    at: i64,
    description: Option<String>,
    command: Option<String>,
    /// A monitor ends by itself then.
    expires_at: Option<i64>,
    /// As Claude Code recorded it: not to be trusted ([`output::open`]).
    output: Option<PathBuf>,
}

struct End {
    at: i64,
    outcome: Outcome,
    exit_code: Option<i32>,
    /// What the note says of the task, for one whose start was not read.
    kind: TaskKind,
    name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Done,
    Failed,
    Stopped,
    Lost,
    /// An agent whose turn ended while what it left running goes on: its end wakes it.
    Waiting,
}

impl Outcome {
    fn state(self) -> TaskState {
        match self {
            Self::Done | Self::Waiting => TaskState::Done,
            Self::Failed => TaskState::Failed,
            Self::Stopped => TaskState::Stopped,
            Self::Lost => TaskState::Lost,
        }
    }
}

impl SessionFiles {
    fn update(&mut self) -> io::Result<()> {
        self.main.update()?;
        let Some(folder) = agents_folder(&self.main.path) else {
            self.agents.clear();
            return Ok(());
        };
        let mut found = HashSet::new();
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            // A link would lead out of the session's folder.
            let is_file = entry.file_type().is_ok_and(|t| t.is_file());
            let name = entry.file_name();
            let id = name
                .to_str()
                .and_then(|n| n.strip_prefix("agent-")?.strip_suffix(".jsonl"))
                .filter(|id| is_file && output::is_id(id));
            let Some(id) = id else { continue };
            found.insert(id.to_string());
            let agent = self
                .agents
                .entry(id.to_string())
                .or_insert_with(|| AgentFile {
                    about: AgentAbout::default(),
                    about_modified_at: -1,
                    file: TaskFile::new(&entry.path(), true),
                });
            // One that cannot be read now keeps what it said.
            let _ = agent.file.update();
            agent.read_about();
        }
        self.agents.retain(|id, _| found.contains(id));
        Ok(())
    }

    /// The transcript, then the agents' files.
    fn files(&self) -> impl Iterator<Item = &TaskFile> {
        std::iter::once(&self.main).chain(self.agents.values().map(|agent| &agent.file))
    }

    fn tasks(&self, cwd: Option<&Path>, moment: Moment) -> Vec<SessionTask> {
        let mut tasks = self.background_tasks(moment);
        let mut waiting = Vec::new();
        for (id, agent) in &self.agents {
            let (task, waits) = self.agent_task(id, agent, cwd, moment);
            if waits {
                waiting.push(tasks.len());
            }
            tasks.push(task);
        }
        // An agent whose turn ended is still at work while what it started is; that one may be
        // an agent that waits too.
        for _ in 0..waiting.len() {
            waiting.retain(|&index| {
                let id = tasks[index].id.clone();
                let busy = tasks
                    .iter()
                    .any(|t| t.is_at_work() && t.parent_id.as_ref() == Some(&id));
                if busy {
                    let task = &mut tasks[index];
                    task.state = TaskState::AtWork;
                    task.ended_at = None;
                    task.activity =
                        Some(tr!("Attend la fin de ses tâches en arrière-plan").to_string());
                }
                !busy
            });
        }
        let titles: HashMap<String, String> = tasks
            .iter()
            .filter(|t| t.kind == TaskKind::Agent)
            .map(|t| (t.id.clone(), t.title.clone()))
            .collect();
        for task in &mut tasks {
            task.parent_title = task.parent_id.as_ref().and_then(|p| titles.get(p).cloned());
        }
        tasks
    }

    /// The ends of a task told by any file, the first one first.
    fn ends_of(&self, id: &str) -> Vec<&End> {
        let mut ends: Vec<&End> = self
            .files()
            .filter_map(|file| file.ends.get(id))
            .flatten()
            .collect();
        ends.sort_by_key(|end| end.at);
        ends
    }

    fn stopped_at(&self, id: &str) -> Option<i64> {
        self.files().find_map(|file| file.stopped.get(id).copied())
    }

    /// When the report of an agent came back as its call's result: Claude waited for it.
    fn reported_at(&self, agent: &str) -> Option<i64> {
        self.files().find_map(|f| f.reported.get(agent).copied())
    }

    /// The commands and the monitors.
    fn background_tasks(&self, moment: Moment) -> Vec<SessionTask> {
        let mut tasks = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        let starters =
            std::iter::once((None, &self.main)).chain(self.agents.iter().map(|(id, agent)| {
                // A task of the agent, or of the one it was forked from: the first file wins.
                (Some(id), &agent.file)
            }));
        for (starter, file) in starters {
            for (id, started) in &file.started {
                if self.agents.contains_key(id) || !seen.insert(id) {
                    continue;
                }
                tasks.push(self.started_task(id, started, starter, moment));
            }
        }
        // Started where the reading did not go: only their end is known.
        for (id, ends) in self.files().flat_map(|file| &file.ends) {
            let Some(end) = ends.first() else { continue };
            let Some(name) = &end.name else { continue };
            if self.agents.contains_key(id) || !seen.insert(id) {
                continue;
            }
            tasks.push(SessionTask {
                kind: end.kind,
                state: end.outcome.state(),
                exit_code: end.exit_code,
                ended_at: Some(end.at),
                ..blank_task(id, first_line(name, TITLE_CHARS))
            });
        }
        tasks
    }

    fn started_task(
        &self,
        id: &str,
        started: &Started,
        starter: Option<&String>,
        moment: Moment,
    ) -> SessionTask {
        let last_sign = self
            .files()
            .map(|file| file.modified_at)
            .max()
            .unwrap_or_default();
        let runs = moment
            .process_started_at
            .is_some_and(|since| started.at >= since);
        let expired = started
            .expires_at
            .filter(|at| *at <= if runs { moment.now } else { last_sign });
        let (state, ended_at, exit_code) = if let Some(end) = self.ends_of(id).first() {
            (end.outcome.state(), Some(end.at), end.exit_code)
        } else if let Some(at) = self.stopped_at(id) {
            (TaskState::Stopped, Some(at), None)
        } else if let Some(at) = starter.and_then(|agent| self.reported_at(agent)) {
            // The agent Claude waited for: Claude Code stops what it left running with it.
            (TaskState::Stopped, Some(at), None)
        } else if let Some(at) = expired {
            (TaskState::Done, Some(at), None)
        } else if runs {
            (TaskState::AtWork, None, None)
        } else {
            (TaskState::Lost, None, None)
        };
        let command_line = started
            .command
            .as_deref()
            .map(|command| first_line(command, TITLE_CHARS))
            .filter(|line| !line.is_empty());
        let title = started
            .description
            .clone()
            .or_else(|| command_line.clone())
            .unwrap_or_else(|| {
                match started.kind {
                    TaskKind::Command => tr!("Commande"),
                    TaskKind::Monitor => tr!("Surveillance"),
                    _ => tr!("Tâche"),
                }
                .to_string()
            });
        SessionTask {
            kind: started.kind,
            detail: command_line,
            command: started.command.clone(),
            state,
            exit_code,
            started_at: started.at,
            ended_at,
            activity: (state == TaskState::AtWork)
                .then(|| self.files().find_map(|file| file.events.get(id)).cloned())
                .flatten(),
            parent_id: starter.cloned(),
            ..blank_task(id, title)
        }
    }

    /// An agent, and whether its turn ended while it waits for what it started.
    fn agent_task(
        &self,
        id: &str,
        agent: &AgentFile,
        cwd: Option<&Path>,
        moment: Moment,
    ) -> (SessionTask, bool) {
        let says = &agent.file.says;
        let ends = self.ends_of(id);
        // It wrote since: it was put back to work, that end is not its latest.
        let still = |at: i64| says.last_at <= at + END_SLACK_MS;
        let end = ends.last().copied().filter(|end| still(end.at));
        // Its description is written when it is put to work.
        let latest_sign = says.last_at.max(says.first_at).max(agent.about_modified_at);
        let runs = moment
            .process_started_at
            .is_some_and(|since| latest_sign >= since);
        let reported = self.reported_at(id).filter(|at| still(*at));
        let stopped = self.stopped_at(id).filter(|at| still(*at));
        let last_at = (says.last_at > 0).then_some(says.last_at);
        let finished = agent.about.finished == Some(true);
        let (state, ended_at) = match end {
            // The session ended while it waited.
            Some(end) if end.outcome == Outcome::Waiting && !runs && !finished => {
                (TaskState::Lost, Some(end.at))
            }
            Some(end) => (end.outcome.state(), Some(end.at)),
            None if finished && says.failed => (TaskState::Failed, last_at),
            None if finished => (TaskState::Done, last_at),
            None if reported.is_some() => (TaskState::Done, reported),
            None if says.interrupted => (TaskState::Stopped, last_at),
            None if stopped.is_some() => (TaskState::Stopped, stopped),
            None if runs => (TaskState::AtWork, None),
            None => (TaskState::Lost, last_at),
        };
        // Its latest start: the first word it was told after its previous end.
        let previous_end = ends
            .iter()
            .rev()
            .map(|end| end.at)
            .find(|at| end.is_none_or(|end| *at < end.at));
        let started_at = previous_end
            .and_then(|end| says.told_at.iter().copied().find(|at| *at >= end))
            .unwrap_or(says.first_at);
        let about = &agent.about;
        let kind = about
            .agent_type
            .clone()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| tr!("Agent").to_string());
        let model = says
            .model
            .as_deref()
            .or(about.model.as_deref().filter(|m| *m != "inherit"))
            .map(model_label);
        let title = about
            .description
            .as_deref()
            .map(|d| first_line(d, TITLE_CHARS))
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| kind.clone());
        let task = SessionTask {
            kind: TaskKind::Agent,
            detail: Some(match model {
                Some(model) => format!("{kind} · {model}"),
                None => kind,
            }),
            state,
            started_at: if started_at > 0 {
                started_at
            } else {
                agent.about_modified_at.max(0)
            },
            ended_at,
            tokens: says.tokens,
            activity: (state == TaskState::AtWork)
                .then(|| says.last_call.as_ref().map(|call| activity(call, cwd)))
                .flatten(),
            parent_id: about
                .parent_agent_id
                .clone()
                .filter(|parent| self.agents.contains_key(parent)),
            ..blank_task(id, title)
        };
        let waits = runs && end.is_some_and(|end| end.outcome == Outcome::Waiting);
        (task, waits)
    }
}

fn blank_task(id: &str, title: String) -> SessionTask {
    SessionTask {
        id: id.to_string(),
        kind: TaskKind::Other,
        title,
        detail: None,
        command: None,
        state: TaskState::Lost,
        exit_code: None,
        started_at: 0,
        ended_at: None,
        tokens: None,
        activity: None,
        parent_id: None,
        parent_title: None,
    }
}

/// « Lecture · src/main.rs »; for a command, what it does in the agent's words when it says so:
/// « Bash · Run the tests ».
fn activity(call: &ToolCall, cwd: Option<&Path>) -> String {
    let does = call.input.get("description").and_then(Value::as_str);
    match does.map(|text| first_line(text, TITLE_CHARS)) {
        Some(does) if is_command(&call.name) && !does.is_empty() => {
            format!("{} · {does}", tool_parts(call, cwd).0)
        }
        _ => tool_words(call, cwd).0,
    }
}

/// `<session>/subagents`, when it is the session's own folder and not a link to another.
fn agents_folder(transcript: &Path) -> Option<PathBuf> {
    let folder = Path::new(transcript.file_stem()?).join("subagents");
    let beside = crate::paths::canonical(transcript.parent()?).ok()?;
    let real = crate::paths::canonical(beside.join(&folder)).ok()?;
    (real == beside.join(&folder) && real.is_dir()).then(|| transcript.with_file_name(folder))
}

impl AgentFile {
    fn read_about(&mut self) {
        let path = self.file.path.with_extension("meta.json");
        let modified_at = mtime_ms(&path).unwrap_or_default();
        if modified_at == self.about_modified_at {
            return;
        }
        let is_file = std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
        let Some(about) = is_file
            .then(|| std::fs::read(&path).ok())
            .flatten()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        else {
            // Not there, or being written: at the next read.
            return;
        };
        self.about = about;
        self.about_modified_at = modified_at;
    }
}

/// The tools whose command goes on in the background.
fn is_command(tool: &str) -> bool {
    ["Bash", "PowerShell"].contains(&tool)
}

fn is_stop(tool: &str) -> bool {
    ["TaskStop", "KillShell"].contains(&tool)
}

impl TaskFile {
    fn new(path: &Path, of_agent: bool) -> Self {
        Self {
            path: path.to_path_buf(),
            format: Format::of(path),
            of_agent,
            modified_at: -1,
            size: 0,
            end: 0,
            calls: VecDeque::new(),
            started: HashMap::new(),
            ends: HashMap::new(),
            notes_read: HashSet::new(),
            stopped: HashMap::new(),
            reported: HashMap::new(),
            events: HashMap::new(),
            says: AgentSays::default(),
        }
    }

    /// Reads the complete lines appended since the last time.
    fn update(&mut self) -> io::Result<()> {
        let meta = std::fs::metadata(&self.path)?;
        let size = meta.len();
        let modified_at = mtime_ms(&self.path).unwrap_or_default();
        if modified_at == self.modified_at && size == self.size {
            return Ok(());
        }
        // Rewritten rather than appended to: start over.
        if size < self.size || self.modified_at >= 0 && size == self.size {
            *self = Self::new(&self.path, self.of_agent);
        }
        if self.end == 0 {
            self.end = start_offset(&self.path, size)?;
        }
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(self.end))?;
        let mut reader = BufReader::with_capacity(1 << 20, file.take(size - self.end));
        let mut line = Vec::new();
        let mut answer = Vec::new();
        loop {
            line.clear();
            let read = reader.read_until(b'\n', &mut line)?;
            // The end, or a line still being written: left for the next read.
            if read == 0 || line.last() != Some(&b'\n') {
                break;
            }
            self.end += read as u64;
            if !self.may_matter(&line) {
                continue;
            }
            for parsed in self.format.lines(&line, self.end) {
                self.take(&parsed);
            }
            if self.of_agent && memmem::find(&line, br#""usage""#).is_some() {
                std::mem::swap(&mut line, &mut answer);
            }
        }
        // Each answer carries the whole count: the latest one is enough.
        if let Some(total) = tokens::answer_total(&answer) {
            self.says.tokens = Some(total);
        }
        self.modified_at = modified_at;
        self.size = size;
        Ok(())
    }

    /// Whether a line is worth decoding: nearly none of a transcript's bytes are.
    fn may_matter(&self, line: &[u8]) -> bool {
        const START: &[u8] = br#"{"type":""#;
        const KEPT: [&[u8]; 4] = [
            br#"user""#,
            br#"assistant""#,
            br#"attachment""#,
            br#"queue-operation""#,
        ];
        /// What Claude Code writes when a task starts, stops, ends.
        const MARKS: [&[u8]; 6] = [
            b"<task-notification>",
            b"background with ID: ",
            b"to the background (ID: ",
            b"backgroundTaskId",
            b"Monitor started (task ",
            b"Successfully stopped task",
        ];
        const AGENT_MARKS: [&[u8]; 2] = [b"[Request interrupted by user", br#""coordinator""#];
        // Claude Code's own records.
        if let Some(rest) = line.strip_prefix(START)
            && !KEPT.iter().any(|kind| rest.starts_with(kind))
        {
            return false;
        }
        let has = |mark: &[u8]| memmem::find(line, mark).is_some();
        // A user's line tells its kind before its content, which may be megabytes long.
        let head = &line[..line.len().min(512)];
        let user = memmem::find(head, br#""type":"user""#).is_some();
        if !user && has(br#""type":"assistant""#) {
            return self.of_agent || has(br#""tool_use""#);
        }
        MARKS.iter().any(|mark| has(mark))
            || if self.of_agent {
                self.says.first_at == 0 || AGENT_MARKS.iter().any(|mark| has(mark))
            } else {
                // An agent's report, as the result of its call.
                user && has(br#""agentId""#) && has(br#""tool_result""#)
            }
    }

    fn take(&mut self, line: &Line) {
        // A subagent's line in the transcript (older versions): not the session's own.
        if line.sidechain {
            return;
        }
        let at = line.at().unwrap_or_default();
        if self.of_agent {
            self.says.take(line, at);
        }
        for note in line.task_notes() {
            self.take_note(note, at);
        }
        for result in line.tool_outputs() {
            self.take_result(line, &result, at);
        }
        if let Some(Entry::Assistant { tools, .. }) = line.entry() {
            for call in tools {
                self.take_call(call);
            }
        }
    }

    fn take_call(&mut self, call: ToolCall) {
        let text = |key: &str| call.input.get(key).and_then(Value::as_str).map(str::trim);
        let tool = call.name.as_str();
        if !(is_command(tool) || is_stop(tool) || ["Monitor", "Agent", "Task"].contains(&tool)) {
            return;
        }
        let kept = Call {
            description: text("description")
                .map(|d| first_line(d, TITLE_CHARS))
                .filter(|d| !d.is_empty()),
            command: text("command")
                .or_else(|| call.input.get("ws")?.get("url")?.as_str())
                .filter(|c| !c.is_empty())
                .map(|c| truncate(c, COMMAND_CHARS)),
            timeout_ms: call.input.get("timeout_ms").and_then(Value::as_i64),
            persistent: call.input.get("persistent").and_then(Value::as_bool) == Some(true),
            tool: call.name,
        };
        if let Some(id) = call.id {
            self.calls.push_back((id, kept));
            if self.calls.len() > PENDING_CALLS {
                self.calls.pop_front();
            }
        }
    }

    /// The result of a call: the task it started, or stopped.
    fn take_result(&mut self, line: &Line, result: &ToolOutput, at: i64) {
        let index = self
            .calls
            .iter()
            .rposition(|(id, _)| *id == result.tool_use_id);
        let Some((_, call)) = index.and_then(|index| self.calls.remove(index)) else {
            return;
        };
        let kept = line.tool_use_result.as_ref();
        let text = result.text.as_str();
        let tool = call.tool.as_str();
        if ["Agent", "Task"].contains(&tool) {
            if let Some(kept) = kept.filter(|r| r.status.as_deref() == Some("completed"))
                && let Some(agent) = &kept.agent
            {
                self.reported.insert(agent.clone(), at);
            }
            return;
        }
        if is_stop(tool) {
            if let Some(id) = id_after(text, "Successfully stopped task: ") {
                self.stopped.entry(id.to_string()).or_insert(at);
            }
            return;
        }
        let (id, output) = if tool == "Monitor" {
            let told = kept.and_then(|r| r.monitor_task.as_deref());
            (
                told.or_else(|| id_after(text, "Monitor started (task ")),
                None,
            )
        } else {
            match kept.and_then(|r| r.background_task.as_deref()) {
                Some(id) => (Some(id), kept.and_then(|r| r.background_output.clone())),
                // An agent's file keeps only the text sent to it.
                None if self.of_agent => match started_command(text) {
                    Some((id, output)) if self.is_own_output(id, output) => {
                        (Some(id), Some(output.to_string()))
                    }
                    _ => (None, None),
                },
                None => (None, None),
            }
        };
        let Some(id) = id.filter(|id| output::is_id(id)) else {
            return;
        };
        let monitor = tool == "Monitor";
        self.started
            .entry(id.to_string())
            .or_insert_with(|| Started {
                kind: if monitor {
                    TaskKind::Monitor
                } else {
                    TaskKind::Command
                },
                at,
                expires_at: (monitor && !call.persistent)
                    .then(|| at + call.timeout_ms.unwrap_or(MONITOR_MS)),
                description: call.description,
                command: call.command,
                output: output.map(PathBuf::from),
            });
    }

    /// For an agent's file: the output is one of its session's. A command may print the same
    /// sentence, from another.
    fn is_own_output(&self, id: &str, output: &str) -> bool {
        let session = self.path.ancestors().nth(2).and_then(Path::file_name);
        session.is_some_and(|session| {
            let inside = Path::new(session)
                .join("tasks")
                .join(format!("{id}.output"));
            Path::new(output).ends_with(inside)
        })
    }

    fn take_note(&mut self, note: TaskNote, at: i64) {
        if let Some(event) = &note.event
            && let [id] = note.task_ids.as_slice()
        {
            let event = first_line(event, TITLE_CHARS);
            self.events.insert(id.clone(), event);
        }
        let Some(status) = note.status.as_deref() else {
            return;
        };
        if !self.notes_read.insert(note.fingerprint) {
            return;
        }
        let outcome = match status {
            "completed" if note.outcome().contains("waiting on its own") => Outcome::Waiting,
            "completed" => Outcome::Done,
            "failed" => Outcome::Failed,
            "stopped" if note.summary.contains("previous session") => Outcome::Lost,
            "killed" | "stopped" => Outcome::Stopped,
            _ => Outcome::Lost,
        };
        let kind = match note.summary.split(' ').next() {
            Some("Agent") => TaskKind::Agent,
            Some("Monitor") => TaskKind::Monitor,
            Some("Background") if note.summary.starts_with("Background command") => {
                TaskKind::Command
            }
            _ => TaskKind::Other,
        };
        // Several at once: their names are not told apart.
        let name = note
            .name()
            .filter(|_| note.task_ids.len() == 1)
            .map(str::to_string);
        for id in note.task_ids.iter().filter(|id| output::is_id(id)) {
            self.ends.entry(id.clone()).or_default().push(End {
                at,
                outcome,
                exit_code: note.exit_code(),
                kind,
                name: name.clone(),
            });
        }
    }
}

impl AgentSays {
    fn take(&mut self, line: &Line, at: i64) {
        if self.first_at == 0 {
            self.first_at = at;
        }
        match line.entry() {
            Some(Entry::Assistant { tools, error, .. }) => {
                self.last_at = self.last_at.max(at);
                self.interrupted = false;
                self.failed = error;
                if let Some(model) = line.model() {
                    self.model = Some(model.to_string());
                }
                if let Some(call) = tools.into_iter().next_back() {
                    self.last_call = Some(call);
                }
            }
            Some(Entry::Interrupted) => {
                self.last_at = self.last_at.max(at);
                self.interrupted = true;
            }
            Some(Entry::Prompt { .. }) if self.first_at != at => {
                self.last_at = self.last_at.max(at);
                self.told_at.push(at);
                self.interrupted = false;
            }
            _ if line.queued_prompt().is_some() => {
                self.last_at = self.last_at.max(at);
                self.told_at.push(at);
            }
            _ => {}
        }
    }
}

/// The task's id right after `mark`, in a sentence of Claude Code's.
fn id_after<'a>(text: &'a str, mark: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(mark)?;
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    Some(&rest[..end]).filter(|id| !id.is_empty())
}

/// The command left running, in the sentence that tells it, and where its output goes: « Command
/// running in background with ID: b1. Output is being written to: /…/b1.output. You will… ». The
/// command may have printed before it, not after.
fn started_command(text: &str) -> Option<(&str, &str)> {
    let (before, after) = text.rsplit_once("Output is being written to: ")?;
    let sentence = before.lines().next_back()?;
    let mark = ["background with ID: ", "to the background (ID: "]
        .into_iter()
        .find(|mark| sentence.starts_with("Command ") && sentence.contains(mark))?;
    let id = id_after(sentence, mark)?;
    let end = after.find(".output")? + ".output".len();
    Some((id, &after[..end]))
}

#[cfg(test)]
mod tests;
