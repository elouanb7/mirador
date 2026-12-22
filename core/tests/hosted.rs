//! « Sessions sans éditeur » through the server, with a harmless program in place of `claude`:
//! the session is listed at once, remembered as Mirador's, and closed when its process ends; a
//! blocking screen waits in the queue with the requests until the user's click.

#![cfg(unix)]

use mirador_core::answer::Answer;
use mirador_core::chat_tools::compose::SessionChoice;
use mirador_core::detect::DetectConfig;
use mirador_core::hosted::{self, DialogKind, Spawn};
use mirador_core::model::{Channel, PermissionMode, RequestKind, SessionState, Snapshot};
use mirador_core::protocol::{ClientMessage, write_message};
use mirador_core::server::{ChangeListener, Server, ServerConfig, ServerHandle};
use mirador_core::transport::{self, LocalStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

fn start(dir: &tempfile::TempDir) -> ServerHandle {
    start_with(dir, None)
}

fn start_with(dir: &tempfile::TempDir, on_change: Option<ChangeListener>) -> ServerHandle {
    let config = ServerConfig {
        address: dir.path().join("m.sock").to_string_lossy().into_owned(),
        db_path: dir.path().join("mirador.db"),
        detect: DetectConfig {
            home: dir.path().to_path_buf(),
            claude_home: dir.path().join(".claude"),
            claude_json: dir.path().join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change,
        probe_usage: false,
        fetch_rates: false,
    };
    let server = Server::bind(config).unwrap();
    let handle = server.handle();
    std::thread::spawn(move || server.run());
    handle
}

fn stand_in(id: &str, cwd: PathBuf) -> Spawn {
    script(id, cwd, "printf 'pret\\n'; sleep 30")
}

fn script(id: &str, cwd: PathBuf, body: &str) -> Spawn {
    Spawn {
        session_id: id.to_string(),
        program: PathBuf::from("/bin/sh"),
        args: vec!["-c".into(), body.into()],
        cwd,
        env: hosted::command::session_env([("PATH".to_string(), "/usr/bin:/bin".to_string())]),
        terminal: None,
    }
}

/// Claude Code's folder-trust prompt; once Enter comes, the prompt of the conversation.
const TRUST: &str = "printf 'Accessing workspace:\\n\\nQuick safety check: Is this a project you created or one you trust?\\n\\n> 1. Yes, I trust this folder\\n  2. No, exit\\n'; read answer; printf '\\033[2J\\033[1;1H> \\n'; sleep 30";

/// A permission asked in the terminal, that stays (the stand-in reads no key).
const PERMISSION: &str = "printf '│ Bash command\\n│   npm test\\n│ Do you want to proceed?\\n│ > 1. Yes\\n│   2. No (esc)\\n'; sleep 30";

fn snapshot_has(handle: &ServerHandle, test: impl Fn(&Snapshot) -> bool) -> bool {
    eventually(|| handle.snapshot().is_ok_and(|s| test(&s)))
}

fn send_permission_hook(dir: &tempfile::TempDir, session_id: &str) -> LocalStream {
    let address = dir.path().join("m.sock").to_string_lossy().into_owned();
    let stream = transport::connect(&address).unwrap();
    let event = serde_json::json!({
        "session_id": session_id,
        "cwd": dir.path(),
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": {"command": "npm test"},
    });
    write_message(
        &stream,
        &ClientMessage::Hook {
            event,
            entrypoint: Some("cli".into()),
            host: None,
        },
    )
    .unwrap();
    stream
}

fn eventually(mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn a_hosted_session_is_listed_then_closed() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(&dir);
    let id = "0b1c2d3e-0000-4000-8000-000000000001";
    handle
        .host(
            stand_in(id, dir.path().to_path_buf()),
            "Corrige le bug du panier\net teste",
        )
        .unwrap();

    let session = handle
        .snapshot()
        .unwrap()
        .session(id)
        .cloned()
        .expect("listed at once");
    assert_eq!(session.state, SessionState::Running);
    assert_eq!(session.title.as_deref(), Some("Corrige le bug du panier"));
    assert_eq!(session.entrypoint.as_deref(), Some("cli"));
    assert!(handle.hosted().is_running(id));
    assert!(handle.hosted_history().contains(id));

    handle.hosted().stop(id, hosted::STOP_GRACE).unwrap();
    assert!(
        eventually(|| handle
            .snapshot()
            .unwrap()
            .session(id)
            .is_some_and(|s| s.state == SessionState::Idle && s.ended_at.is_some())),
        "no hook closed it: the server did"
    );
    assert!(
        handle.hosted_history().contains(id),
        "still Mirador's once stopped"
    );
}

#[test]
fn a_session_changes_mode_without_ending() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(&dir);
    let id = "0b1c2d3e-0000-4000-8000-000000000031";
    let mut spawn = stand_in(id, dir.path().to_path_buf());
    let session = || handle.snapshot().unwrap().session(id).cloned().unwrap();
    handle.host(spawn.clone(), "Corrige le panier").unwrap();
    assert_eq!(session().mode, None, "none picked, none told yet");
    // Claude works: its process is not stopped for « Accès complet », nor for a mode its screen
    // does not tell (the stand-in draws none).
    let before = handle.hosted().running_pids();
    let refused = handle
        .change_hosted_mode(id, PermissionMode::FullAccess)
        .unwrap_err();
    assert!(refused.contains("tour"), "{refused}");
    let choice = SessionChoice {
        effort: Some("low".into()),
        ..SessionChoice::default()
    };
    for refused in [
        handle.change_hosted_mode(id, PermissionMode::Supervised),
        handle.change_hosted_choice(id, &choice),
    ] {
        assert!(refused.unwrap_err().contains("rien n’a changé"));
    }
    assert_eq!(handle.hosted().running_pids(), before, "left alone");
    assert_eq!(session().mode, None);

    spawn.args.extend([
        "--permission-mode".to_string(),
        "bypassPermissions".to_string(),
    ]);
    handle
        .restart_hosted(spawn, PermissionMode::FullAccess)
        .unwrap();
    assert!(handle.hosted().is_running(id));
    assert_ne!(handle.hosted().running_pids(), before, "another process");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        session().ended_at,
        None,
        "the first one's end closed nothing"
    );
    assert_eq!(session().mode, Some(PermissionMode::FullAccess));

    // The next end is the session's own.
    handle.hosted().stop(id, hosted::STOP_GRACE).unwrap();
    assert!(eventually(|| session().ended_at.is_some()));
}

#[test]
fn quitting_asks_only_for_the_sessions_at_work() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(&dir);
    assert!(handle.hosted_at_work().is_empty(), "none runs");
    let id = "0b1c2d3e-0000-4000-8000-000000000021";
    handle
        .host(stand_in(id, dir.path().to_path_buf()), "Corrige le panier")
        .unwrap();
    assert_eq!(handle.hosted_at_work(), vec![id.to_string()], "at work");

    // Claude's turn ends (its Stop hook): it rests at its prompt, stopping it loses nothing.
    let address = dir.path().join("m.sock").to_string_lossy().into_owned();
    let stream = transport::connect(&address).unwrap();
    let event = serde_json::json!({
        "session_id": id,
        "cwd": dir.path(),
        "hook_event_name": "Stop",
    });
    write_message(
        &stream,
        &ClientMessage::Hook {
            event,
            entrypoint: Some("cli".into()),
            host: None,
        },
    )
    .unwrap();
    assert!(
        eventually(|| handle.hosted_at_work().is_empty()),
        "resting at its prompt"
    );
    assert!(handle.hosted().is_running(id), "still running");

    handle.hosted().stop(id, hosted::STOP_GRACE).unwrap();
    assert!(handle.hosted_at_work().is_empty());
}

#[test]
fn a_blocking_screen_waits_in_the_queue_until_clicked() {
    let dir = tempfile::tempdir().unwrap();
    let changes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&changes);
    let handle = start_with(
        &dir,
        Some(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })),
    );
    let id = "0b1c2d3e-0000-4000-8000-000000000002";
    let started = Instant::now();
    handle
        .host(script(id, dir.path().to_path_buf(), TRUST), "Bonjour")
        .unwrap();
    assert!(eventually(|| handle
        .hosted()
        .status(id)
        .is_some_and(|s| s.dialog.is_some())));
    let told = changes.load(Ordering::SeqCst);
    if started.elapsed() < hosted::REVEAL_DELAY {
        assert!(
            handle.snapshot().unwrap().terminal_dialogs.is_empty(),
            "not before its reveal delay"
        );
    }

    // Once its delay is over: in the queue, the app told, the session « En attente ».
    assert!(snapshot_has(&handle, |s| s.terminal_dialogs.len() == 1));
    assert!(eventually(|| changes.load(Ordering::SeqCst) > told));
    let snapshot = handle.snapshot().unwrap();
    let dialog = &snapshot.terminal_dialogs[0];
    assert_eq!(
        (dialog.session_id.as_str(), dialog.kind),
        (id, DialogKind::FolderTrust)
    );
    assert!(
        dialog.prompt.is_empty(),
        "only a permission shows its lines"
    );
    assert_eq!(snapshot.waiting_count(), 1);
    assert!(snapshot.waits(id));
    assert_eq!(snapshot.session(id).unwrap().state, SessionState::Waiting);

    // The user's click: the key goes, the screen leaves the queue.
    handle.hosted().answer_dialog(id, dialog.id, 0).unwrap();
    let snapshot = handle.snapshot().unwrap();
    assert!(snapshot.terminal_dialogs.is_empty(), "out at once");
    assert_eq!(snapshot.session(id).unwrap().state, SessionState::Running);
    assert!(eventually(|| handle.hosted().status(id).is_some_and(|s| {
        !s.tail.iter().any(|l| l.contains("Quick safety check"))
    })));
    assert!(handle.snapshot().unwrap().terminal_dialogs.is_empty());
    handle.hosted().stop(id, hosted::STOP_GRACE).unwrap();
}

#[test]
fn a_permission_its_hook_holds_is_not_listed_twice() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(&dir);
    let id = "0b1c2d3e-0000-4000-8000-000000000003";
    handle
        .host(script(id, dir.path().to_path_buf(), PERMISSION), "Teste")
        .unwrap();
    let hook = send_permission_hook(&dir, id);
    assert!(snapshot_has(&handle, |s| s.pending.len() == 1));
    std::thread::sleep(hosted::REVEAL_DELAY);
    let snapshot = handle.snapshot().unwrap();
    assert!(
        snapshot.terminal_dialogs.is_empty(),
        "the hook's card is the one"
    );
    assert_eq!(snapshot.pending[0].kind, RequestKind::Permission);

    // The hook gave up (its wait ran out): the prompt in the terminal is the way left.
    drop(hook);
    assert!(snapshot_has(&handle, |s| s.pending.is_empty()
        && s.terminal_dialogs.len() == 1));
    let snapshot = handle.snapshot().unwrap();
    let dialog = &snapshot.terminal_dialogs[0];
    assert_eq!(dialog.kind, DialogKind::Permission);
    assert_eq!(dialog.prompt, ["Bash command", "  npm test"]);
    assert_eq!(snapshot.session(id).unwrap().state, SessionState::Waiting);
    handle.hosted().stop(id, hosted::STOP_GRACE).unwrap();
}

#[test]
fn a_permission_answered_on_its_hook_card_leaves_the_terminal_alone() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(&dir);
    let id = "0b1c2d3e-0000-4000-8000-000000000004";
    handle
        .host(script(id, dir.path().to_path_buf(), PERMISSION), "Teste")
        .unwrap();
    let _hook = send_permission_hook(&dir, id);
    assert!(snapshot_has(&handle, |s| s.pending.len() == 1));
    assert!(eventually(|| handle
        .hosted()
        .status(id)
        .is_some_and(|s| s.dialog.is_some())));
    let request = handle.snapshot().unwrap().pending[0].id;
    handle
        .answer(request, Answer::Allow, Channel::Notch)
        .unwrap();
    // Claude Code takes the prompt away once the hook's decision comes; meanwhile it is not
    // shown as waiting (this stand-in never takes it away).
    std::thread::sleep(hosted::REVEAL_DELAY);
    let snapshot = handle.snapshot().unwrap();
    assert!(snapshot.pending.is_empty());
    assert!(snapshot.terminal_dialogs.is_empty());
    assert_eq!(handle.hosted().status(id).unwrap().dialog, None);
    handle.hosted().stop(id, hosted::STOP_GRACE).unwrap();
}

/// A live process that is not Mirador's, listed by Claude Code as holding `session_id`.
fn other_holder(
    dir: &tempfile::TempDir,
    session_id: &str,
    entrypoint: &str,
    status: &str,
) -> std::process::Child {
    let child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .unwrap();
    let sessions = dir.path().join(".claude").join("sessions");
    std::fs::create_dir_all(&sessions).unwrap();
    let record = serde_json::json!({
        "pid": child.id(),
        "sessionId": session_id,
        "cwd": dir.path(),
        "kind": "interactive",
        "entrypoint": entrypoint,
        "status": status,
    });
    std::fs::write(
        sessions.join(format!("{}.json", child.id())),
        record.to_string(),
    )
    .unwrap();
    child
}

#[test]
fn a_hosted_session_opened_elsewhere_is_let_go() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(&dir);
    let id = "0b1c2d3e-0000-4000-8000-000000000010";
    handle
        .host(stand_in(id, dir.path().to_path_buf()), "Corrige le bug")
        .unwrap();
    assert!(handle.hosted().is_running(id));
    // The editor's « Open here anyway »: its own process now holds the conversation.
    let mut editor = other_holder(&dir, id, "claude-vscode", "idle");
    let deadline = Instant::now() + Duration::from_secs(10);
    while handle.hosted().status(id).is_some() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!handle.hosted().is_running(id), "Mirador let it go");
    assert!(handle.hosted().status(id).is_none(), "back to the editor's");
    assert!(
        eventually(|| handle
            .snapshot()
            .unwrap()
            .session(id)
            .is_some_and(|s| s.ended_at.is_none())),
        "it goes on in the editor"
    );
    editor.kill().unwrap();
    editor.wait().unwrap();
}

#[test]
fn continue_in_mirador_leaves_a_working_or_terminal_conversation_alone() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(&dir);
    let id = "0b1c2d3e-0000-4000-8000-000000000011";
    let missing = handle.continue_in_mirador(id).unwrap_err();
    assert!(missing.contains("introuvable"), "{missing}");

    // The session, as the editor's hooks report it.
    let address = dir.path().join("m.sock").to_string_lossy().into_owned();
    let stream = transport::connect(&address).unwrap();
    write_message(
        &stream,
        &ClientMessage::Hook {
            event: serde_json::json!({
                "session_id": id,
                "cwd": dir.path(),
                "hook_event_name": "SessionStart",
            }),
            entrypoint: Some("claude-vscode".into()),
            host: None,
        },
    )
    .unwrap();
    assert!(snapshot_has(&handle, |s| s.session(id).is_some()));

    let mut busy = other_holder(&dir, id, "claude-vscode", "busy");
    let working = handle.continue_in_mirador(id).unwrap_err();
    assert!(working.contains("travaille"), "{working}");
    assert!(busy.try_wait().unwrap().is_none(), "never asked to leave");
    busy.kill().unwrap();
    busy.wait().unwrap();

    let mut terminal = other_holder(&dir, id, "cli", "idle");
    let in_terminal = handle.continue_in_mirador(id).unwrap_err();
    assert!(in_terminal.contains("terminal"), "{in_terminal}");
    assert!(
        terminal.try_wait().unwrap().is_none(),
        "never asked to leave"
    );
    terminal.kill().unwrap();
    terminal.wait().unwrap();
    assert!(handle.hosted().running().is_empty());
}

/// The way to `claude --resume`, up to the folder it needs: nothing starts here. It asks the session
/// for its model, its effort and Ultracode in turn, and must not wait for itself.
#[test]
fn continue_in_mirador_gets_to_the_folder_and_says_it_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let handle = std::sync::Arc::new(start(&dir));
    let id = "0b1c2d3e-0000-4000-8000-000000000041";
    let address = dir.path().join("m.sock").to_string_lossy().into_owned();
    let stream = transport::connect(&address).unwrap();
    write_message(
        &stream,
        &ClientMessage::Hook {
            event: serde_json::json!({
                "session_id": id,
                "cwd": dir.path().join("gone"),
                "hook_event_name": "SessionStart",
            }),
            entrypoint: Some("claude-vscode".into()),
            host: None,
        },
    )
    .unwrap();
    assert!(snapshot_has(&handle, |s| s.session(id).is_some()));

    let (tell, told) = std::sync::mpsc::channel();
    let asked = handle.clone();
    std::thread::spawn(move || tell.send(asked.continue_in_mirador(id)));
    let answer = told
        .recv_timeout(Duration::from_secs(20))
        .expect("it answers");
    assert!(answer.unwrap_err().contains("gone"));
    assert!(handle.hosted().running().is_empty());
}
