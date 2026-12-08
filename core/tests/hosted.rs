//! « Sessions sans éditeur » through the server, with a harmless program in place of `claude`:
//! the session is listed at once, remembered as Mirador's, and closed when its process ends.

#![cfg(unix)]

use mirador_core::detect::DetectConfig;
use mirador_core::hosted::{self, Spawn};
use mirador_core::model::SessionState;
use mirador_core::server::{Server, ServerConfig, ServerHandle};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn start(dir: &tempfile::TempDir) -> ServerHandle {
    let config = ServerConfig {
        address: dir.path().join("m.sock").to_string_lossy().into_owned(),
        db_path: dir.path().join("mirador.db"),
        detect: DetectConfig {
            home: dir.path().to_path_buf(),
            claude_home: dir.path().join(".claude"),
            claude_json: dir.path().join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: None,
        probe_usage: false,
    };
    let server = Server::bind(config).unwrap();
    let handle = server.handle();
    std::thread::spawn(move || server.run());
    handle
}

fn stand_in(id: &str, cwd: PathBuf) -> Spawn {
    Spawn {
        session_id: id.to_string(),
        program: PathBuf::from("/bin/sh"),
        args: vec!["-c".into(), "printf 'pret\\n'; sleep 30".into()],
        cwd,
        env: hosted::command::session_env([("PATH".to_string(), "/usr/bin:/bin".to_string())]),
    }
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
fn the_setting_is_off_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(&dir);
    let error = handle
        .start_hosted_session(dir.path(), "Bonjour")
        .unwrap_err();
    assert!(error.contains("Réglages"), "{error}");
    assert!(handle.hosted().running().is_empty());
}
