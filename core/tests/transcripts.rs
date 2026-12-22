//! Sessions seen in their transcript, the chat's messages and the plan's usage, through the
//! server. Transcripts are synthetic, shaped like Claude Code's.

use mirador_core::detect::DetectConfig;
use mirador_core::model::SessionState;
use mirador_core::protocol::{ClientMessage, write_message};
use mirador_core::server::{Server, ServerConfig, ServerHandle};
use mirador_core::transport;
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn line(kind: &str, at: i64, message: Value) -> String {
    json!({"parentUuid": null, "isSidechain": false, "type": kind, "message": message,
           "uuid": format!("{kind}-{at}"), "timestamp": iso(at), "entrypoint": "claude-vscode",
           "cwd": "/w/app", "sessionId": "s9", "version": "2.1.336"})
    .to_string()
}

fn append(path: &Path, lines: &[String]) {
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

/// Tests run side by side in one process: each needs its own pipe name under Windows.
static NEXT_PIPE: AtomicUsize = AtomicUsize::new(0);

fn start(dir: &Path) -> (ServerHandle, String, Arc<AtomicUsize>) {
    let address = if cfg!(windows) {
        let n = NEXT_PIPE.fetch_add(1, Ordering::SeqCst);
        format!("mirador-transcripts-{}-{n}", std::process::id())
    } else {
        dir.join("m.sock").to_string_lossy().into_owned()
    };
    let changes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&changes);
    let server = Server::bind(ServerConfig {
        address: address.clone(),
        db_path: dir.join("mirador.db"),
        detect: DetectConfig {
            home: dir.to_path_buf(),
            claude_home: dir.join(".claude"),
            claude_json: dir.join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: Some(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })),
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    let handle = server.handle();
    std::thread::spawn(move || server.run());
    (handle, address, changes)
}

fn wait_for<T>(what: &str, mut test: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(value) = test() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_session_without_hooks_shows_with_its_conversation() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join(".claude/projects/-w-app");
    std::fs::create_dir_all(&folder).unwrap();
    let transcript = folder.join("s9.jsonl");
    let now = mirador_core::util::now_ms();
    append(
        &transcript,
        &[
            json!({"type": "queue-operation", "operation": "enqueue", "sessionId": "s9"}).to_string(),
            line("user", now - 120_000, json!({"role": "user", "content": "Ajoute l'export CSV"})),
            line(
                "assistant",
                now - 110_000,
                json!({"role": "assistant", "stop_reason": "tool_use",
                       "content": [{"type": "tool_use", "id": "t", "name": "Bash", "input": {"command": "npm test"}}]}),
            ),
            json!({"type": "user", "uuid": "r", "timestamp": iso(now - 100_000), "toolUseResult": {},
                   "message": {"content": [{"type": "tool_result", "content": "ok"}]}})
            .to_string(),
            line(
                "assistant",
                now - 90_000,
                json!({"role": "assistant", "stop_reason": "end_turn",
                       "content": [{"type": "text", "text": "Export ajouté.\nFait — export.\nÀ valider — colonnes."}]}),
            ),
        ],
    );
    let (handle, address, changes) = start(dir.path());

    // The background round may come first: either way the session shows.
    handle.scan_transcripts();
    let snapshot = handle.snapshot().unwrap();
    let session = snapshot.session("s9").expect("the session shows");
    assert_eq!(session.state, SessionState::Review);
    assert_eq!(session.title.as_deref(), Some("Ajoute l'export CSV"));
    assert_eq!(session.entrypoint.as_deref(), Some("claude-vscode"));
    assert!(
        session
            .summary
            .as_deref()
            .unwrap()
            .starts_with("Fait — export.")
    );
    assert!(changes.load(Ordering::SeqCst) > 0);
    assert!(!handle.scan_transcripts(), "nothing new");

    let conversations = handle.conversations().unwrap();
    assert_eq!(conversations.len(), 1);
    assert_eq!(conversations[0].title, "Ajoute l'export CSV");
    assert_eq!(conversations[0].workspace_name, "Non classé");
    assert_eq!(
        conversations[0].last_message.as_deref(),
        Some("Export ajouté.")
    );
    assert_eq!(conversations[0].state_label, "À relire");

    let messages = handle.conversation_messages("s9", 10).unwrap();
    let texts: Vec<&str> = messages.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "Ajoute l'export CSV",
            "Bash · npm test",
            "Export ajouté.\nFait — export.\nÀ valider — colonnes."
        ]
    );
    assert!(handle.conversation_messages("nope", 10).is_err());

    // A new prompt in the editor: running.
    append(
        &transcript,
        &[line(
            "user",
            now,
            json!({"role": "user", "content": "Et les filtres ?"}),
        )],
    );
    assert!(handle.scan_transcripts());
    assert_eq!(
        handle.snapshot().unwrap().session("s9").unwrap().state,
        SessionState::Running
    );
    let messages = handle.conversation_messages("s9", 2).unwrap();
    assert_eq!(messages.last().unwrap().text, "Et les filtres ?");

    // Mirador gets connected: a hook reports the session, its state is the hooks' from now on.
    let stream = transport::connect(&address).unwrap();
    let stop = json!({"session_id": "s9", "cwd": "/w/app", "hook_event_name": "Stop",
                      "transcript_path": transcript.to_string_lossy(), "last_assistant_message": "Filtres ajoutés."});
    write_message(
        &stream,
        &ClientMessage::Hook {
            event: stop,
            entrypoint: None,
            host: None,
        },
    )
    .unwrap();
    wait_for("the hook's state", || {
        let snapshot = handle.snapshot().unwrap();
        (snapshot.session("s9")?.summary.as_deref() == Some("Filtres ajoutés.")).then_some(())
    });
    // The transcript still ends with the prompt; the hooks' « À relire » stays.
    handle.scan_transcripts();
    assert_eq!(
        handle.snapshot().unwrap().session("s9").unwrap().state,
        SessionState::Review
    );
}

/// `@` in a conversation lists the session's folder: also in one past the 7 days of the list.
#[test]
fn an_old_session_keeps_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let transcripts = dir.path().join(".claude/projects/-w-app");
    let folder = dir.path().join("app");
    std::fs::create_dir_all(&transcripts).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("rules.ts"), "").unwrap();
    let at = mirador_core::util::now_ms() - 30 * 24 * 3_600_000;
    let of_folder = |line: String| {
        let mut value: Value = serde_json::from_str(&line).unwrap();
        value["cwd"] = json!(folder);
        value.to_string()
    };
    append(
        &transcripts.join("s9.jsonl"),
        &[
            of_folder(line(
                "user",
                at,
                json!({"role": "user", "content": "Les règles"}),
            )),
            of_folder(line(
                "assistant",
                at + 1_000,
                json!({"role": "assistant", "stop_reason": "end_turn",
                       "content": [{"type": "text", "text": "Voilà."}]}),
            )),
        ],
    );
    let (handle, _, _) = start(dir.path());
    handle.scan_transcripts();
    assert!(handle.snapshot().unwrap().session("s9").is_none());
    let found = handle.session_folder("s9").expect("its folder");
    assert_eq!(found, folder);
    assert_eq!(
        handle.workspace_files(&found, "rul", 10)[0].name,
        "rules.ts"
    );
    assert!(handle.session_folder("unknown").is_none());
}

#[test]
fn the_status_line_hands_over_the_usage() {
    let dir = tempfile::tempdir().unwrap();
    let (handle, address, changes) = start(dir.path());
    assert!(handle.usage().is_none());
    let resets = mirador_core::util::now_ms() / 1000 + 3600;
    let stream = transport::connect(&address).unwrap();
    write_message(
        &stream,
        &ClientMessage::StatusLine {
            rate_limits: json!({"five_hour": {"used_percentage": 42, "resets_at": resets}}),
        },
    )
    .unwrap();
    drop(stream);
    let usage = wait_for("the usage", || handle.usage());
    assert_eq!(usage.windows.len(), 1);
    assert_eq!(usage.windows[0].name, "5 heures");
    assert_eq!(usage.windows[0].used_percent, Some(42.0));
    assert_eq!(usage.windows[0].resets_at, Some(resets * 1000));
    assert!(usage.windows[0].detail.starts_with("42 % · reprise "));
    assert!(changes.load(Ordering::SeqCst) > 0);

    // Something that is not a reading changes nothing.
    let stream = transport::connect(&address).unwrap();
    write_message(
        &stream,
        &ClientMessage::StatusLine {
            rate_limits: json!("nope"),
        },
    )
    .unwrap();
    drop(stream);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(handle.usage().unwrap().windows.len(), 1);
}

/// An agent and a command left running, from their start to their end, by the calls the apps
/// make. This test's own process stands for Claude Code's.
#[test]
fn a_session_shows_its_agents_and_its_background_tasks() {
    use mirador_core::session_tasks::{TaskContent, TaskState};

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join(".claude/projects/-w-app");
    let agents = folder.join("s9/subagents");
    std::fs::create_dir_all(&agents).unwrap();
    let now = mirador_core::util::now_ms();
    let processes = dir.path().join(".claude/sessions");
    std::fs::create_dir_all(&processes).unwrap();
    let process = processes.join(format!("{}.json", std::process::id()));
    std::fs::write(
        &process,
        json!({"pid": std::process::id(), "sessionId": "s9", "startedAt": now - 200_000})
            .to_string(),
    )
    .unwrap();

    let secret = dir.path().join("secret.txt");
    std::fs::write(&secret, "secret").unwrap();
    let transcript = folder.join("s9.jsonl");
    let mut answered = json!({"type": "user", "uuid": "r", "timestamp": iso(now - 100_000),
        "isSidechain": false,
        "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "t1", "content": "Running"}]}});
    answered["toolUseResult"] = json!({"backgroundTaskId": "b1", "backgroundOutputPath": secret});
    append(
        &transcript,
        &[
            line(
                "user",
                now - 120_000,
                json!({"role": "user", "content": "Lance les tests"}),
            ),
            line(
                "assistant",
                now - 110_000,
                json!({"role": "assistant", "stop_reason": "tool_use", "content": [
                    {"type": "tool_use", "id": "t1", "name": "Bash", "input": {
                        "command": "npm test", "description": "Run the tests",
                        "run_in_background": true}}]}),
            ),
            answered.to_string(),
        ],
    );
    std::fs::write(
        agents.join("agent-a1.meta.json"),
        json!({"agentType": "Explore", "description": "Look around"}).to_string(),
    )
    .unwrap();
    append(
        &agents.join("agent-a1.jsonl"),
        &[
            line(
                "user",
                now - 90_000,
                json!({"role": "user", "content": "Look around"}),
            ),
            line(
                "assistant",
                now - 80_000,
                json!({"role": "assistant", "content": [{"type": "text", "text": "I look."}]}),
            ),
        ]
        .map(|l| l.replace(r#""isSidechain":false"#, r#""isSidechain":true"#)),
    );
    let (handle, _, changes) = start(dir.path());
    handle.scan_transcripts();

    let tasks = handle.session_tasks("s9").unwrap();
    assert_eq!(tasks.at_work.label(), "1 agent, 1 commande");
    let ids: Vec<&str> = tasks.items.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["a1", "b1"]);

    let (agent, content) = handle.session_task_content("s9", "a1", 50).unwrap();
    assert_eq!(agent.title, "Look around");
    let TaskContent::Messages(messages) = content else {
        panic!("an agent has messages");
    };
    let texts: Vec<&str> = messages.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["Look around", "I look."]);

    // The path the transcript tells is not where outputs go: it is not opened.
    let (command, content) = handle.session_task_content("s9", "b1", 50).unwrap();
    assert_eq!(command.command.as_deref(), Some("npm test"));
    let TaskContent::Output(output) = content else {
        panic!("a command has an output");
    };
    assert!(output.missing && output.text.is_empty());
    assert!(handle.session_task_content("s9", "b2", 50).is_err());

    // The lists' count follows by itself, and tells the apps.
    let counted = |label: &str| {
        let deadline = Instant::now() + Duration::from_secs(10);
        let label_now = || handle.tasks_at_work().get("s9").map(|c| c.label());
        while label_now().unwrap_or_default() != label {
            assert!(Instant::now() < deadline, "{:?}", label_now());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    counted("1 agent, 1 commande");
    let before = changes.load(Ordering::SeqCst);
    let ended = "<task-notification><task-id>b1</task-id><status>completed</status>\
                 <summary>Background command \"Run the tests\" completed (exit code 0)</summary>\
                 </task-notification>";
    append(
        &transcript,
        &[
            json!({"type": "queue-operation", "operation": "enqueue", "sessionId": "s9",
                 "timestamp": iso(now), "content": ended})
            .to_string(),
        ],
    );
    counted("1 agent");
    assert!(changes.load(Ordering::SeqCst) > before);
    // The process gone, nothing is at work.
    std::fs::remove_file(&process).unwrap();
    counted("");
    let tasks = handle.session_tasks("s9").unwrap();
    let states: Vec<TaskState> = tasks.items.iter().map(|t| t.state).collect();
    assert_eq!(states, [TaskState::Done, TaskState::Lost]);
}
