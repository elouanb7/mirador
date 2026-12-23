use super::*;
use crate::session_tasks::SessionTasks;
use serde_json::json;
use std::io::Write;

const SESSION: &str = "5f0c1d2e-0000-4000-8000-000000000001";
/// 2026-12-01T10:00:00Z.
const TEN: i64 = 1_796_119_200_000;
const MINUTE: i64 = 60_000;

/// `minutes` after ten, as a transcript writes it.
fn at(minutes: f64) -> String {
    let ms = TEN + (minutes * MINUTE as f64) as i64;
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn call(id: &str, tool: &str, input: Value, minutes: f64) -> Value {
    json!({"parentUuid": null, "isSidechain": false,
           "message": {"id": format!("m-{id}"), "role": "assistant", "model": "claude-opus-5-5",
                       "content": [{"type": "tool_use", "id": id, "name": tool, "input": input}],
                       "stop_reason": "tool_use"},
           "type": "assistant", "uuid": format!("u-{id}"), "timestamp": at(minutes)})
}

fn result(id: &str, text: &str, kept: Value, minutes: f64) -> Value {
    json!({"parentUuid": null, "isSidechain": false, "type": "user",
           "message": {"role": "user", "content": [
               {"type": "tool_result", "tool_use_id": id, "content": text}]},
           "uuid": format!("r-{id}"), "timestamp": at(minutes), "toolUseResult": kept})
}

/// A command left running: its call and its result.
fn command(id: &str, line: &str, does: &str, minutes: f64) -> [Value; 2] {
    let call_id = format!("t-{id}");
    [
        call(
            &call_id,
            "Bash",
            json!({"command": line, "description": does, "run_in_background": true}),
            minutes,
        ),
        result(
            &call_id,
            &format!("Command running in background with ID: {id}."),
            json!({"stdout": "", "stderr": "", "interrupted": false, "backgroundTaskId": id}),
            minutes,
        ),
    ]
}

fn note(id: &str, status: &str, summary: &str) -> String {
    format!(
        "<task-notification>\n<task-id>{id}</task-id>\n<status>{status}</status>\n\
         <summary>{summary}</summary>\n</task-notification>"
    )
}

/// The result of a command left running, as an agent's file keeps it.
fn left_running(id: &str) -> String {
    format!(
        "Command running in background with ID: {id}. Output is being written to: \
         /tmp/claude-0/-w-app/{SESSION}/tasks/{id}.output. You will be notified when it completes."
    )
}

/// A note as Claude Code writes it: queued, then given to Claude a little later.
fn told(text: &str, minutes: f64) -> [Value; 2] {
    [
        json!({"type": "queue-operation", "operation": "enqueue", "timestamp": at(minutes),
               "content": text}),
        json!({"parentUuid": null, "isSidechain": false, "type": "user",
               "origin": {"kind": "task-notification"}, "timestamp": at(minutes + 3.0),
               "message": {"role": "user", "content": text}}),
    ]
}

/// A line of an agent's own file.
fn of_agent(mut line: Value) -> Value {
    line["isSidechain"] = json!(true);
    if let Some(line) = line.as_object_mut() {
        line.remove("toolUseResult");
    }
    line
}

fn prompt(text: &str, minutes: f64) -> Value {
    json!({"parentUuid": null, "isSidechain": true, "type": "user", "timestamp": at(minutes),
           "message": {"role": "user", "content": text}, "uuid": format!("p-{minutes}")})
}

fn says(text: &str, tokens: u64, minutes: f64) -> Value {
    json!({"parentUuid": null, "isSidechain": true,
           "message": {"id": format!("m-{minutes}"), "role": "assistant",
                       "model": "claude-haiku-5-5",
                       "content": [{"type": "text", "text": text}],
                       "usage": {"input_tokens": 1, "output_tokens": 9,
                                 "cache_read_input_tokens": tokens - 10}},
           "type": "assistant", "uuid": format!("s-{minutes}"), "timestamp": at(minutes)})
}

fn interrupted(minutes: f64) -> Value {
    json!({"parentUuid": null, "isSidechain": true, "type": "user", "timestamp": at(minutes),
           "message": {"role": "user",
                       "content": [{"type": "text", "text": "[Request interrupted by user]"}]}})
}

struct Fixture {
    dir: tempfile::TempDir,
    reader: TaskReader,
    /// Minutes after ten.
    now: f64,
    process_started: Option<f64>,
}

impl Fixture {
    fn new(lines: &[Value]) -> Self {
        let fixture = Self {
            dir: tempfile::tempdir().unwrap(),
            reader: TaskReader::default(),
            now: 30.0,
            process_started: Some(0.0),
        };
        std::fs::create_dir_all(fixture.transcript().parent().unwrap()).unwrap();
        std::fs::write(fixture.transcript(), "").unwrap();
        fixture.append(lines);
        fixture
    }

    fn transcript(&self) -> PathBuf {
        self.dir
            .path()
            .join("projects/-w-app")
            .join(format!("{SESSION}.jsonl"))
    }

    fn agents(&self) -> PathBuf {
        self.transcript().with_extension("").join("subagents")
    }

    fn append(&self, lines: &[Value]) {
        append(&self.transcript(), lines);
    }

    fn agent(&self, id: &str, about: Value, lines: &[Value]) {
        let folder = self.agents();
        std::fs::create_dir_all(&folder).unwrap();
        self.about(id, about);
        append(&folder.join(format!("agent-{id}.jsonl")), lines);
    }

    fn about(&self, id: &str, about: Value) {
        let path = self.agents().join(format!("agent-{id}.meta.json"));
        std::fs::write(&path, about.to_string()).unwrap();
        // Written long ago: only what the files say counts.
        let file = File::options().write(true).open(&path).unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_millis(about_age(&about));
        file.set_modified(old).unwrap();
    }

    fn tasks(&mut self) -> Vec<SessionTask> {
        let moment = Moment {
            now: TEN + (self.now * MINUTE as f64) as i64,
            process_started_at: self
                .process_started
                .map(|m| TEN + (m * MINUTE as f64) as i64),
        };
        let transcript = self.transcript();
        let tasks = self
            .reader
            .read(&transcript, Some(Path::new("/w/app")), moment)
            .unwrap();
        SessionTasks::arrange(tasks).items
    }

    fn task(&mut self, id: &str) -> SessionTask {
        let tasks = self.tasks();
        let found = tasks.iter().find(|t| t.id == id);
        found.unwrap_or_else(|| panic!("no {id}")).clone()
    }
}

/// A date of its own per content: a rewritten file is seen as changed.
fn about_age(about: &Value) -> u64 {
    1_000 * (1 + about.to_string().len() as u64)
}

fn append(path: &Path, lines: &[Value]) {
    let mut file = File::options()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

fn minutes(at: i64) -> i64 {
    (at - TEN) / MINUTE
}

#[test]
fn a_command_goes_from_its_start_to_its_end() {
    let mut f = Fixture::new(&command("b1", "npm test\n", "Run the tests", 2.0));
    let task = f.task("b1");
    assert_eq!(task.kind, TaskKind::Command);
    assert_eq!(task.title, "Run the tests");
    assert_eq!(task.detail.as_deref(), Some("npm test"));
    assert_eq!(task.state, TaskState::AtWork);
    assert_eq!(minutes(task.started_at), 2);
    // Only what was appended is read, and the copy given later does not move the end.
    f.append(&told(
        &note(
            "b1",
            "completed",
            "Background command \"Run the tests\" completed (exit code 0)",
        ),
        5.0,
    ));
    let task = f.task("b1");
    assert_eq!(task.state, TaskState::Done);
    assert_eq!(task.exit_code, Some(0));
    assert_eq!(minutes(task.ended_at.unwrap()), 5);
}

#[test]
fn a_command_that_failed_one_stopped_and_one_the_user_stopped() {
    let mut f = Fixture::new(
        &[
            command("b1", "make", "Build", 1.0),
            command("b2", "npm run dev", "Serve", 1.0),
            command("b3", "sleep 900", "Wait", 1.0),
        ]
        .concat(),
    );
    f.append(&told(
        &note(
            "b1",
            "failed",
            "Background command \"Build\" failed with exit code 2",
        ),
        4.0,
    ));
    f.append(&[
        call("t9", "TaskStop", json!({"task_id": "b2"}), 6.0),
        result(
            "t9",
            "{\"message\":\"Successfully stopped task: b2 (npm run dev)\",\"task_id\":\"b2\"}",
            json!({"task_id": "b2"}),
            6.0,
        ),
    ]);
    f.append(&told(
        &note("b3", "killed", "Background command \"Wait\" was stopped"),
        7.0,
    ));
    let failed = f.task("b1");
    assert_eq!(
        (failed.state, failed.exit_code),
        (TaskState::Failed, Some(2))
    );
    assert_eq!(f.task("b2").state, TaskState::Stopped);
    assert_eq!(minutes(f.task("b2").ended_at.unwrap()), 6);
    assert_eq!(f.task("b3").state, TaskState::Stopped);
}

/// A foreground command moved to the background: Claude Code tells it in the result only.
#[test]
fn a_command_without_a_description_is_named_by_its_line() {
    let mut f = Fixture::new(&[
        call(
            "t1",
            "Bash",
            json!({"command": "cargo build --release"}),
            1.0,
        ),
        result(
            "t1",
            "…",
            json!({"stdout": "", "backgroundTaskId": "b7", "timedOutAfterMs": 120_000}),
            3.0,
        ),
        // One that ended by itself is no background task.
        call("t2", "Bash", json!({"command": "ls"}), 3.0),
        result("t2", "a.rs", json!({"stdout": "a.rs"}), 3.0),
    ]);
    let tasks = f.tasks();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "cargo build --release");
}

#[test]
fn a_session_that_died_leaves_its_tasks_lost() {
    let mut f = Fixture::new(&command("b1", "npm run dev", "Serve", 2.0));
    f.agent(
        "a1",
        json!({"agentType": "Explore", "description": "Look around"}),
        &[prompt("Look around", 3.0), says("I look.", 500, 4.0)],
    );
    f.process_started = None;
    assert_eq!(f.task("b1").state, TaskState::Lost);
    assert_eq!(f.task("b1").ended_at, None);
    assert_eq!(f.task("a1").state, TaskState::Lost);
    assert_eq!(minutes(f.task("a1").ended_at.unwrap()), 4);
    // Resumed in another process: they are not its own.
    f.process_started = Some(20.0);
    assert_eq!(f.task("b1").state, TaskState::Lost);
    assert_eq!(f.task("a1").state, TaskState::Lost);
    // It then says so itself.
    let summary = "2 background shell command tasks didn't finish before the previous session \
                   ended. Task ids: b1, b2.";
    f.append(&told(
        &note("b1</task-id>\n<task-id>b2", "stopped", summary),
        21.0,
    ));
    assert_eq!(f.task("b1").state, TaskState::Lost);
    assert_eq!(f.tasks().len(), 2, "b2, never seen, has no name to show");
}

#[test]
fn an_agent_at_work_says_what_it_does() {
    let mut f = Fixture::new(&[]);
    f.agent(
        "a1",
        json!({"agentType": "general-purpose", "description": "Core review", "model": "inherit"}),
        &[
            prompt("Review the core", 3.0),
            says("I read.", 12_345, 4.0),
            of_agent(call(
                "t1",
                "Read",
                json!({"file_path": "/w/app/src/a.rs"}),
                5.0,
            )),
        ],
    );
    let task = f.task("a1");
    assert_eq!(task.kind, TaskKind::Agent);
    assert_eq!(task.title, "Core review");
    assert_eq!(task.detail.as_deref(), Some("general-purpose · Opus 5.5"));
    assert_eq!(task.state, TaskState::AtWork);
    assert_eq!(minutes(task.started_at), 3);
    assert_eq!(task.tokens, Some(12_345));
    assert_eq!(task.activity.as_deref(), Some("Lecture · src/a.rs"));
    append(
        &f.agents().join("agent-a1.jsonl"),
        &[of_agent(call(
            "t2",
            "Bash",
            json!({"command": "cd /w && make", "description": "Build it"}),
            6.0,
        ))],
    );
    assert_eq!(f.task("a1").activity.as_deref(), Some("Bash · Build it"));
}

#[test]
fn an_agent_ends_fails_is_stopped_and_goes_back_to_work() {
    let about = |finished: bool| {
        let mut about = json!({"agentType": "Explore", "description": "Search"});
        if finished {
            about["finished"] = json!(true);
        }
        about
    };
    let mut f = Fixture::new(&[]);
    let lines = [prompt("Search", 1.0), says("Found.", 900, 4.0)];
    f.agent("a1", about(false), &lines);
    f.agent("a2", about(false), &lines);
    f.agent(
        "a3",
        about(false),
        &[lines.to_vec(), vec![interrupted(5.0)]].concat(),
    );
    f.agent("a4", about(true), &lines);
    f.append(&told(
        &note("a1", "completed", "Agent \"Search\" finished"),
        4.0,
    ));
    let failure = "Agent \"Search\" failed: Agent terminated early due to an API error: \"x\"";
    f.append(&told(&note("a2", "failed", failure), 4.0));
    assert_eq!(f.task("a1").state, TaskState::Done);
    assert_eq!(f.task("a1").activity, None);
    assert_eq!(f.task("a2").state, TaskState::Failed);
    assert_eq!(f.task("a3").state, TaskState::Stopped);
    assert_eq!(f.task("a4").state, TaskState::Done);

    // Told something once ended: at work again, since then.
    let more = json!({"parentUuid": null, "isSidechain": true, "type": "user", "isMeta": true,
        "origin": {"kind": "coordinator"}, "timestamp": at(10.0),
        "message": {"role": "user", "content": "The coordinator sent a message while you were \
                    working:\nLook further\n\nAddress this before completing."}});
    append(
        &f.agents().join("agent-a1.jsonl"),
        &[more, says("On it.", 950, 11.0)],
    );
    let task = f.task("a1");
    assert_eq!(task.state, TaskState::AtWork);
    assert_eq!(minutes(task.started_at), 10);
    f.append(&told(
        &note("a1", "completed", "Agent \"Search\" finished again"),
        12.0,
    ));
    let task = f.task("a1");
    assert_eq!(
        (task.state, minutes(task.started_at)),
        (TaskState::Done, 10)
    );
    assert_eq!(minutes(task.ended_at.unwrap()), 12);

    // Its conversation, as the chat reads one: the later message without its wrapping.
    let file = f.agents().join("agent-a1.jsonl");
    let mut reader = crate::conversation::MessageReader::default();
    let thread = reader.read(&file, None, 50).unwrap();
    let texts: Vec<&str> = thread.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["Search", "Found.", "Look further", "On it."]);
}

/// The agent Claude waits for: its report is the result of its call, and what it left running
/// stops with it.
#[test]
fn an_agent_whose_report_came_back_is_done() {
    let mut f = Fixture::new(&[
        call(
            "t1",
            "Agent",
            json!({"description": "Fetch", "prompt": "…"}),
            1.0,
        ),
        result(
            "t1",
            "Report",
            json!({"status": "completed", "agentId": "a1"}),
            5.0,
        ),
    ]);
    f.agent(
        "a1",
        json!({"agentType": "web-fetch", "description": "Fetch"}),
        &[
            prompt("Fetch", 1.0),
            of_agent(call("t5", "Bash", json!({"command": "npm run dev"}), 2.0)),
            of_agent(result("t5", &left_running("b5"), Value::Null, 2.0)),
            says("Report", 100, 5.0),
        ],
    );
    assert_eq!(f.task("a1").state, TaskState::Done);
    let command = f.task("b5");
    assert_eq!(command.state, TaskState::Stopped);
    assert_eq!(minutes(command.ended_at.unwrap()), 5);
}

#[test]
fn nested_agents_and_the_commands_of_an_agent() {
    let mut f = Fixture::new(&[]);
    let output = format!("/tmp/claude-0/-w-app/{SESSION}/tasks/b5.output");
    let started = format!(
        "Compiling\nCommand was moved to the background (ID: b5) after running for 60s. Output is \
         being written to: {output}. You will be notified when it completes."
    );
    // The same sentence, printed by a command that shows another session's.
    let printed = "Command running in background with ID: b6. Output is being written to: \
                   /tmp/claude-0/-w-app/other/tasks/b6.output. You will be notified.";
    f.agent(
        "a1",
        json!({"agentType": "general-purpose", "description": "Lead", "finished": true}),
        &[
            prompt("Lead", 1.0),
            of_agent(call("t5", "Bash", json!({"command": "cargo test"}), 2.0)),
            of_agent(result("t5", &started, Value::Null, 3.0)),
            of_agent(call("t6", "Bash", json!({"command": "cat notes"}), 3.0)),
            of_agent(result("t6", printed, Value::Null, 3.0)),
            says("I wait.", 100, 4.0),
        ],
    );
    f.agent(
        "a2",
        json!({"agentType": "Explore", "description": "Help", "parentAgentId": "a1",
               "spawnDepth": 2}),
        &[prompt("Help", 2.0), says("I help.", 100, 5.0)],
    );
    f.append(&told(
        &note(
            "a1",
            "completed",
            "Agent \"Lead\" is waiting on its own background work",
        ),
        4.0,
    ));
    let tasks = f.tasks();
    assert_eq!(tasks.len(), 3);
    let nested = f.task("a2");
    assert_eq!(nested.parent_id.as_deref(), Some("a1"));
    assert_eq!(nested.parent_label().as_deref(), Some("Lancé par Lead"));
    let command = f.task("b5");
    assert_eq!(command.parent_id.as_deref(), Some("a1"));
    assert_eq!(command.state, TaskState::AtWork);
    let lead = f.task("a1");
    assert_eq!(lead.state, TaskState::AtWork, "it waits for them");
    assert_eq!(
        lead.activity.as_deref(),
        Some("Attend la fin de ses tâches en arrière-plan")
    );
    f.process_started = None;
    assert_eq!(f.task("b5").state, TaskState::Lost);
    f.process_started = Some(0.0);
    // Both ended, it is done.
    f.append(&told(
        &note(
            "b5",
            "completed",
            "Background command \"x\" completed (exit code 0)",
        ),
        8.0,
    ));
    f.append(&told(
        &note("a2", "killed", "Agent \"Help\" was stopped by Claude"),
        8.0,
    ));
    assert_eq!(f.task("a2").state, TaskState::Stopped);
    assert_eq!(f.task("a1").state, TaskState::Done);
}

#[test]
fn a_monitor_shows_its_last_event_until_it_expires() {
    let mut f = Fixture::new(&[
        call(
            "t1",
            "Monitor",
            json!({"command": "tail -f log", "description": "errors", "timeout_ms": 1_800_000}),
            10.0,
        ),
        result(
            "t1",
            "Monitor started (task m1, expires in 30m unless the source ends first).",
            json!({"taskId": "m1", "timeoutMs": 1_800_000, "persistent": false}),
            10.0,
        ),
    ]);
    let event = "<task-notification><task-id>m1</task-id><summary>Monitor event: \"errors\"\
                 </summary><event>line 12: refused</event></task-notification>";
    f.append(&told(event, 12.0));
    let task = f.task("m1");
    assert_eq!(
        (task.kind, task.state),
        (TaskKind::Monitor, TaskState::AtWork)
    );
    assert_eq!(task.activity.as_deref(), Some("line 12: refused"));
    f.now = 41.0;
    let task = f.task("m1");
    assert_eq!(task.state, TaskState::Done);
    assert_eq!(minutes(task.ended_at.unwrap()), 40);
}

#[test]
fn a_line_being_written_is_read_once_whole() {
    let mut f = Fixture::new(&[]);
    let [started, answered] = command("b1", "npm test", "Run the tests", 2.0);
    f.append(&[started]);
    let line = answered.to_string();
    let (first, second) = line.split_at(line.len() / 2);
    let mut file = File::options().append(true).open(f.transcript()).unwrap();
    write!(file, "{first}").unwrap();
    assert!(f.tasks().is_empty());
    writeln!(file, "{second}").unwrap();
    assert_eq!(f.tasks().len(), 1);
    // Rewritten, shorter: read again from its start.
    std::fs::write(f.transcript(), "").unwrap();
    assert!(f.tasks().is_empty());
}

/// Nothing Mirador does not know stops the reading.
#[test]
fn unknown_lines_and_files_are_left_out() {
    let mut f = Fixture::new(&command("b1", "npm test", "Run the tests", 2.0));
    append(
        &f.transcript(),
        &[
            json!({"type": "api-request-blob", "message": "backgroundTaskId <task-notification>"}),
            json!([1, 2]),
            json!({"type": "user", "message": 3, "toolUseResult": "backgroundTaskId"}),
        ],
    );
    let folder = f.agents();
    std::fs::create_dir_all(folder.join("agent-dir.jsonl")).unwrap();
    std::fs::write(folder.join("notes.txt"), "x").unwrap();
    // Its description is not written yet.
    append(&folder.join("agent-a1.jsonl"), &[prompt("Go", 3.0)]);
    let tasks = f.tasks();
    assert_eq!(tasks.len(), 2);
    let agent = f.task("a1");
    assert_eq!(
        (agent.title.as_str(), agent.state),
        ("Agent", TaskState::AtWork)
    );
}

#[cfg(unix)]
#[test]
fn an_agents_file_that_leads_elsewhere_is_not_read() {
    let mut f = Fixture::new(&[]);
    let elsewhere = f.dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    append(&elsewhere.join("agent-a1.jsonl"), &[prompt("Secret", 1.0)]);
    let folder = f.agents();
    std::fs::create_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(
        elsewhere.join("agent-a1.jsonl"),
        folder.join("agent-a1.jsonl"),
    )
    .unwrap();
    assert!(f.tasks().is_empty());
    std::fs::remove_dir_all(&folder).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &folder).unwrap();
    assert!(f.tasks().is_empty());
}
