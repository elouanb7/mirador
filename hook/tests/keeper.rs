//! A hosted session held by `mirador-hook keeper` goes on when Mirador lets go of it, and comes
//! back, screen and all, when Mirador starts again. A harmless shell script stands in for
//! `claude`.
#![cfg(unix)]

use mirador_core::hosted::{Exit, HostedSessions, Keeping, STOP_GRACE, Spawn, command, keeper};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn keeping(dir: &Path) -> Keeping {
    Keeping {
        program: PathBuf::from(env!("CARGO_BIN_EXE_mirador-hook")),
        dir: dir.to_path_buf(),
    }
}

/// A new session id, as Mirador makes them.
fn new_id() -> String {
    command::new_session_id()
}

fn script(id: &str, body: &str) -> Spawn {
    Spawn {
        session_id: id.to_string(),
        program: PathBuf::from("/bin/sh"),
        args: vec!["-c".to_string(), body.to_string()],
        cwd: std::env::temp_dir(),
        env: command::session_env([("PATH".to_string(), "/usr/bin:/bin".to_string())]),
        terminal: None,
    }
}

fn eventually(mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn screen_has(hosted: &HostedSessions, id: &str, words: &str) -> bool {
    hosted
        .status(id)
        .is_some_and(|s| s.tail.iter().any(|line| line.contains(words)))
}

fn alive(pid: u32) -> bool {
    // SAFETY: kill(2) with signal 0 only checks that the process exists.
    unsafe { libc_kill(pid as i32, 0) == 0 }
}

unsafe extern "C" {
    #[link_name = "kill"]
    fn libc_kill(pid: i32, signal: i32) -> i32;
}

/// The ends the exit listener was told, by session id.
type Ended = Arc<Mutex<Vec<(String, Exit)>>>;

/// Mirador with its exit listener, which records the sessions whose end it was told.
fn mirador(dir: &Path) -> (HostedSessions, Ended) {
    let hosted = HostedSessions::new(None);
    let ended = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&ended);
    hosted.set_exit_listener(Arc::new(move |id: &str, exit: &Exit| {
        sink.lock().unwrap().push((id.to_string(), exit.clone()))
    }));
    hosted.keep_with(keeping(dir));
    (hosted, ended)
}

#[test]
fn a_kept_session_outlives_mirador_and_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let id = new_id();
    let echo = "printf '\\033[?2004hpret\\n'; while IFS= read -r line; do printf 'recu:%s\\n' \"$line\"; done";

    let (first, _) = mirador(dir.path());
    first.start(script(&id, echo)).unwrap();
    assert!(first.survives(&id));
    assert!(eventually(|| screen_has(&first, &id, "pret")));
    first.send(&id, "Bonjour Claude", &[]).unwrap();
    assert!(eventually(|| screen_has(&first, &id, "recu:")));
    let pid = first.running_pids()[0].1.unwrap();
    assert!(keeper::socket_path(dir.path(), &id).exists());

    // Mirador quits, keeping its sessions.
    first.on_quit(STOP_GRACE);
    drop(first);
    std::thread::sleep(Duration::from_millis(300));
    assert!(alive(pid), "the session goes on without Mirador");

    // Mirador starts again: the session is back, with its screen and its input modes.
    let (second, ended) = mirador(dir.path());
    assert!(second.is_running(&id));
    assert!(second.survives(&id));
    assert!(eventually(|| screen_has(&second, &id, "Bonjour Claude")));
    assert_eq!(second.running_pids(), vec![(id.clone(), Some(pid))]);
    second.send(&id, "encore", &[]).unwrap();
    assert!(eventually(|| screen_has(&second, &id, "recu:encore")));

    // « Arrêter » : it ends as before, and its files go.
    second.stop(&id, STOP_GRACE).unwrap();
    let exit = second.status(&id).unwrap().exit.unwrap();
    assert!(exit.by_mirador);
    assert!(eventually(|| ended.lock().unwrap().len() == 1));
    assert!(eventually(|| keeper::list(dir.path()).is_empty()));
    assert!(!keeper::socket_path(dir.path(), &id).exists());
    assert!(!alive(pid));
}

#[test]
fn a_session_that_ends_while_mirador_is_closed_is_told_at_its_next_start() {
    let dir = tempfile::tempdir().unwrap();
    let id = new_id();
    let (first, _) = mirador(dir.path());
    first
        .start(script(&id, "printf 'bientot\\n'; sleep 0.6; exit 3"))
        .unwrap();
    drop(first);
    assert!(eventually(
        || keeper::read_manifest(dir.path(), &id).is_some_and(|m| m.ended.is_some())
    ));

    let (second, ended) = mirador(dir.path());
    let status = second.status(&id).expect("listed as ended");
    assert!(!status.is_running());
    assert_eq!(status.exit.as_ref().unwrap().code, Some(3));
    assert!(!status.exit.unwrap().by_mirador);
    assert_eq!(ended.lock().unwrap().len(), 1);
    assert!(
        keeper::list(dir.path()).is_empty(),
        "told once, then removed"
    );
}

#[test]
fn a_keeper_gone_with_a_restart_ends_its_session() {
    let dir = tempfile::tempdir().unwrap();
    let id = new_id();
    std::fs::create_dir_all(dir.path()).unwrap();
    let manifest = keeper::Manifest {
        protocol: keeper::PROTOCOL,
        session_id: id.clone(),
        cwd: std::env::temp_dir(),
        started_at: 1,
        pid: 999_999,
        keeper_pid: 999_998,
        started_in: None,
        ended: None,
    };
    std::fs::write(
        keeper::manifest_path(dir.path(), &id),
        serde_json::to_string(&manifest).unwrap(),
    )
    .unwrap();
    let (hosted, ended) = mirador(dir.path());
    let exit = hosted.status(&id).unwrap().exit.unwrap();
    assert_eq!(exit.code, None);
    assert_eq!(ended.lock().unwrap().len(), 1);
    assert!(keeper::list(dir.path()).is_empty());
}

#[test]
fn quitting_and_stopping_stops_the_kept_sessions_too() {
    let dir = tempfile::tempdir().unwrap();
    let id = new_id();
    let (hosted, _) = mirador(dir.path());
    hosted.start(script(&id, "sleep 30")).unwrap();
    let pid = hosted.running_pids()[0].1.unwrap();
    hosted.stop_all(STOP_GRACE);
    assert!(hosted.running().is_empty());
    assert!(eventually(|| !alive(pid)));
    assert!(eventually(|| keeper::list(dir.path()).is_empty()));
}

#[test]
fn a_program_that_cannot_start_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let (hosted, _) = mirador(dir.path());
    let mut spawn = script(&new_id(), "true");
    spawn.program = PathBuf::from("/nonexistent/claude");
    let error = hosted.start(spawn).unwrap_err().to_string();
    assert!(
        error.starts_with("Claude Code n’a pas pu démarrer"),
        "{error}"
    );
    assert!(keeper::list(dir.path()).is_empty());
}
