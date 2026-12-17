//! The queued tasks and the alerts through the running server: what the apps call.

use mirador_core::alerts::{Alert, AlertKind, Dismissal};
use mirador_core::detect::{Candidate, DetectConfig};
use mirador_core::server::{Server, ServerConfig, ServerHandle};
use mirador_core::util::now_ms;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Tests run side by side in one process: each needs its own pipe name under Windows.
static NEXT_PIPE: AtomicUsize = AtomicUsize::new(0);

fn start(dir: &Path) -> ServerHandle {
    let address = if cfg!(windows) {
        let n = NEXT_PIPE.fetch_add(1, Ordering::SeqCst);
        format!("mirador-queue-{}-{n}", std::process::id())
    } else {
        dir.join("m.sock").to_string_lossy().into_owned()
    };
    let server = Server::bind(ServerConfig {
        address,
        db_path: dir.join("mirador.db"),
        detect: DetectConfig {
            home: dir.to_path_buf(),
            claude_home: dir.join(".claude"),
            claude_json: dir.join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: None,
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    let handle = server.handle();
    std::thread::spawn(move || server.run());
    handle
}

fn workspace(handle: &ServerHandle, folder: &str) -> i64 {
    let candidate = Candidate {
        key: PathBuf::from(folder),
        name: "portail".into(),
        folders: vec![PathBuf::from(folder)],
        ..Candidate::default()
    };
    handle
        .with_store(|store| store.add_workspace(&candidate, now_ms()))
        .unwrap()
}

/// A finished conversation in `/w/portail` whose command failed three times.
fn write_transcript(dir: &Path) {
    let iso = |ms: i64| {
        chrono::DateTime::from_timestamp_millis(ms)
            .unwrap()
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    };
    let start = now_ms() - 60_000;
    let mut lines = Vec::new();
    let mut push = |kind: &str, message: Value| {
        let at = start + lines.len() as i64 * 1000;
        lines.push(
            json!({"type": kind, "isSidechain": false, "message": message, "cwd": "/w/portail",
                "uuid": format!("u{at}"), "timestamp": iso(at), "sessionId": "s1",
                "entrypoint": "claude-vscode", "version": "2.1.336"})
            .to_string(),
        );
    };
    push(
        "user",
        json!({"role": "user", "content": "Corrige les tests du panier"}),
    );
    for index in 0..3 {
        let id = format!("toolu_{index}");
        push(
            "assistant",
            json!({"role": "assistant", "stop_reason": "tool_use", "content": [
                {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": "npm test"}}]}),
        );
        push(
            "user",
            json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": id,
                "content": "Exit code 1\n2 failed", "is_error": true}]}),
        );
    }
    push(
        "assistant",
        json!({"role": "assistant", "stop_reason": "end_turn",
            "content": [{"type": "text", "text": "Les tests échouent encore."}]}),
    );
    let folder = dir.join(".claude/projects/-w-portail");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("s1.jsonl"), lines.join("\n") + "\n").unwrap();
}

fn wait_for<T>(what: &str, mut read: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(value) = read() {
            return value;
        }
        assert!(Instant::now() < deadline, "no {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_queued_task_starts_on_demand_only_and_stays_when_its_launch_fails() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(dir.path());
    let portail = workspace(&handle, "/w/portail");
    let first = handle.queue_task(portail, "Corriger l'export PDF").unwrap();
    let second = handle
        .queue_task(portail, "Mettre à jour les tests")
        .unwrap();
    handle.move_queued_task(second.id, 0).unwrap();
    let ids = || -> Vec<i64> {
        let tasks = handle.queued_tasks().unwrap();
        tasks.iter().map(|t| t.id).collect()
    };
    assert_eq!(ids(), [second.id, first.id]);

    // The editor did not open: the task is still there, and can be tried again.
    let refused = handle.launch_queued_task(first.id, |_| Err::<(), _>("Cursor absent".into()));
    assert_eq!(refused, Err("Cursor absent".to_string()));
    assert_eq!(ids(), [second.id, first.id]);

    let started = handle.launch_queued_task(first.id, |task| {
        // A second click while the editor opens starts nothing.
        let again = handle.launch_queued_task(first.id, |_| Ok(()));
        assert_eq!(
            again,
            Err("Cette tâche est déjà en cours de lancement.".to_string())
        );
        Ok((task.workspace_id, task.text.clone()))
    });
    assert_eq!(started, Ok((portail, "Corriger l'export PDF".to_string())));
    assert_eq!(ids(), [second.id]);
    assert_eq!(
        handle.launch_queued_task(first.id, |_| Ok(())),
        Err("Cette tâche n’est plus dans la file.".to_string())
    );
}

#[test]
fn a_finished_session_shows_its_alert_and_the_next_task_and_starts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    write_transcript(dir.path());
    let handle = start(dir.path());
    let portail = workspace(&handle, "/w/portail");
    let task = handle.queue_task(portail, "Publier la page").unwrap();

    let proposal = wait_for("proposal", || handle.proposed_tasks().unwrap().pop());
    assert_eq!(proposal.session_id, "s1");
    assert_eq!((proposal.task, proposal.then), (task.clone(), 0));

    let alert = wait_for("alert", || handle.alerts().unwrap().pop());
    assert!(matches!(
        &alert,
        Alert { session_id: Some(id), kind: AlertKind::RepeatedFailure { times: 3, .. }, .. }
            if id == "s1"
    ));
    handle
        .dismiss_alert(&Dismissal {
            session_id: "s1".into(),
            kind: alert.kind.as_str().into(),
            since: alert.since,
        })
        .unwrap();
    assert!(handle.alerts().unwrap().is_empty());

    // Read in the chat: the proposal goes, the task waits where it was.
    handle.mark_session_read("s1").unwrap();
    assert!(handle.proposed_tasks().unwrap().is_empty());
    assert_eq!(handle.queued_tasks().unwrap(), [task]);
}
