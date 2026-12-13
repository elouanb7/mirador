//! The real `mirador-hook` binary, as Claude Code runs it.

use mirador_core::answer::Answer;
use mirador_core::client;
use mirador_core::detect::DetectConfig;
use mirador_core::model::Channel;
use mirador_core::protocol::{ClientMessage, ServerMessage};
use mirador_core::server::{Server, ServerConfig};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const HOOK: &str = env!("CARGO_BIN_EXE_mirador-hook");
/// "Leaves at once" rather than "waits for a decision": generous, because a freshly built binary
/// is scanned by macOS on first launch and CI machines are slow. Real latency is measured apart.
const MAX_QUICK_EXIT: Duration = Duration::from_secs(2);

fn address(dir: &tempfile::TempDir, tag: &str) -> String {
    if cfg!(windows) {
        format!("mirador-hook-test-{tag}-{}", std::process::id())
    } else {
        dir.path()
            .join(format!("{tag}.sock"))
            .to_string_lossy()
            .into_owned()
    }
}

fn start(dir: &tempfile::TempDir, tag: &str) -> String {
    let address = address(dir, tag);
    let server = Server::bind(ServerConfig {
        address: address.clone(),
        db_path: dir.path().join(format!("{tag}.db")),
        detect: DetectConfig {
            home: dir.path().to_path_buf(),
            claude_home: dir.path().join(".claude"),
            claude_json: dir.path().join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: None,
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    std::thread::spawn(move || server.run());
    address
}

fn spawn_hook(address: &str, input: &str) -> std::process::Child {
    let mut child = Command::new(HOOK)
        .args(["--socket", address])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child
}

fn run_hook(address: &str, input: &str) -> (Output, Duration) {
    let started = Instant::now();
    let output = spawn_hook(address, input).wait_with_output().unwrap();
    (output, started.elapsed())
}

fn permission(command: &str) -> String {
    json!({"session_id": "s1", "cwd": "/w/app", "hook_event_name": "PermissionRequest",
           "tool_name": "Bash", "tool_input": {"command": command}, "permission_suggestions": []})
    .to_string()
}

#[test]
fn mirador_closed_means_no_decision_and_no_delay() {
    let dir = tempfile::tempdir().unwrap();
    let (output, elapsed) = run_hook(&address(&dir, "absent"), &permission("ls"));
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(elapsed < MAX_QUICK_EXIT, "took {elapsed:?}");
}

#[test]
fn garbage_input_means_no_decision() {
    let dir = tempfile::tempdir().unwrap();
    let address = start(&dir, "garbage");
    for input in [
        "",
        "not json",
        "[1, 2]",
        r#"{"hook_event_name": "PermissionRequest"}"#,
    ] {
        let (output, _) = run_hook(&address, input);
        assert!(output.status.success());
        assert!(
            output.stdout.is_empty(),
            "input {input:?} printed something"
        );
    }
}

#[test]
fn a_decision_reaches_claude_code() {
    let dir = tempfile::tempdir().unwrap();
    let address = start(&dir, "decision");
    let child = spawn_hook(&address, &permission("npm run migrate"));

    let deadline = Instant::now() + Duration::from_secs(5);
    let id = loop {
        if let Ok(ServerMessage::Status { snapshot }) =
            client::request(&address, &ClientMessage::Status)
        {
            if let Some(request) = snapshot.pending.first() {
                break request.id;
            }
        }
        assert!(Instant::now() < deadline, "the request never showed up");
        std::thread::sleep(Duration::from_millis(20));
    };
    let reply = client::request(
        &address,
        &ClientMessage::Answer {
            request_id: id,
            answer: Answer::Deny {
                message: Some("Pas maintenant".into()),
            },
            channel: Channel::Cli,
        },
    )
    .unwrap();
    assert_eq!(reply, ServerMessage::Ok);

    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let printed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        printed,
        json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest",
                "decision": {"behavior": "deny", "message": "Pas maintenant"}}})
    );
}

#[test]
fn other_events_do_not_wait() {
    let dir = tempfile::tempdir().unwrap();
    let address = start(&dir, "events");
    let stop = json!({"session_id": "s1", "cwd": "/w/app", "hook_event_name": "Stop"}).to_string();
    let (output, elapsed) = run_hook(&address, &stop);
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(elapsed < MAX_QUICK_EXIT, "took {elapsed:?}");
}

// The status line (`mirador-hook statusline`).

fn run_status_line(args: &[&str], input: &str) -> (Output, Duration) {
    let started = Instant::now();
    let mut child = Command::new(HOOK)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (output, started.elapsed())
}

fn status_input(resets_at: i64) -> String {
    json!({"session_id": "s1", "model": {"display_name": "Opus"}, "workspace": {"current_dir": "/w/app"},
           "rate_limits": {"five_hour": {"used_percentage": 41.6, "resets_at": resets_at},
                           "seven_day": {"used_percentage": 18, "resets_at": resets_at + 86_400}}})
    .to_string()
}

#[test]
fn the_status_line_prints_the_usage_even_when_mirador_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let socket = address(&dir, "absent");
    let resets = mirador_core::util::now_ms() / 1000 + 3600;
    let (output, elapsed) =
        run_status_line(&["--socket", &socket, "statusline"], &status_input(resets));
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "5 h 42 % · semaine 18 %\n"
    );
    assert!(elapsed < MAX_QUICK_EXIT, "took {elapsed:?}");

    // No limits (API key, first message not answered yet), or not JSON: nothing printed.
    for input in [r#"{"session_id": "s1"}"#, "not json", ""] {
        let (output, _) = run_status_line(&["--socket", &socket, "statusline"], input);
        assert!(output.status.success());
        assert!(
            output.stdout.is_empty(),
            "input {input:?} printed something"
        );
    }
}

#[cfg(unix)]
#[test]
fn the_status_line_runs_the_users_own_and_hands_the_usage_over() {
    let dir = tempfile::tempdir().unwrap();
    let socket = address(&dir, "usage");
    let server = Server::bind(ServerConfig {
        address: socket.clone(),
        db_path: dir.path().join("usage.db"),
        detect: DetectConfig {
            home: dir.path().to_path_buf(),
            claude_home: dir.path().join(".claude"),
            claude_json: dir.path().join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: None,
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    let handle = server.handle();
    std::thread::spawn(move || server.run());

    let own = json!({"type": "command", "command": "printf 'mine: '; wc -c | tr -d ' '"});
    let previous = mirador_core::claude_settings::encode_previous(&own);
    let resets = mirador_core::util::now_ms() / 1000 + 3600;
    let input = status_input(resets);
    let (output, _) = run_status_line(
        &["--socket", &socket, "statusline", "--previous", &previous],
        &input,
    );
    assert!(output.status.success());
    // The user's line, fed the same input, printed as is.
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("mine: {}\n", input.len())
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    let usage = loop {
        if let Some(usage) = handle.usage() {
            break usage;
        }
        assert!(Instant::now() < deadline, "the usage never arrived");
        std::thread::sleep(Duration::from_millis(20));
    };
    let names: Vec<&str> = usage.windows.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["5 heures", "Semaine"]);
    assert_eq!(usage.windows[0].used_percent, Some(41.6));
}
