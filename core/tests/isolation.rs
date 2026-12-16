//! « Copies isolées » through the server: a task's copy from its creation to its removal, with
//! a session at work in it. Alone in its file: it sets where the copies go.
// Not on Windows: see the tests of `core/src/isolation.rs`.
#![cfg(not(windows))]

use mirador_core::detect::{Candidate, DetectConfig};
use mirador_core::model::SessionState;
use mirador_core::protocol::{ClientMessage, write_message};
use mirador_core::server::{Server, ServerConfig};
use mirador_core::store::Store;
use mirador_core::transport;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

fn git(folder: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

#[test]
fn a_task_lives_and_goes_in_its_copy() {
    let dir = tempfile::tempdir().unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    // SAFETY: the only test of this file, before any other thread starts.
    unsafe { std::env::set_var("MIRADOR_COPIES_DIR", home.join("copies")) };
    let project = home.join("atelier");
    std::fs::create_dir(&project).unwrap();
    git(&project, &["init", "--initial-branch=main"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
        ("core.hooksPath", ".git/hooks"),
    ] {
        git(&project, &["config", key, value]);
    }
    std::fs::write(project.join("a.txt"), "a\n").unwrap();
    git(&project, &["add", "--all"]);
    git(&project, &["commit", "--message", "Un"]);

    let db_path = home.join("test.db");
    Store::open(&db_path)
        .unwrap()
        .upsert_candidates(
            &[Candidate {
                key: project.clone(),
                name: "atelier".into(),
                folders: vec![project.clone()],
                ..Candidate::default()
            }],
            1,
        )
        .unwrap();
    let address = if cfg!(windows) {
        format!("mirador-isolation-{}", std::process::id())
    } else {
        home.join("test.sock").to_string_lossy().into_owned()
    };
    let server = Server::bind(ServerConfig {
        address: address.clone(),
        db_path,
        detect: DetectConfig {
            home: home.clone(),
            claude_home: home.join(".claude"),
            claude_json: home.join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: None,
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    let handle = server.handle();
    std::thread::spawn(move || server.run());
    let id = handle.all_workspaces().unwrap()[0].id;

    let sources = handle.copy_sources(id).unwrap();
    assert_eq!(sources.len(), 1);
    assert!(
        handle
            .create_copy(id, &home, None, "Ailleurs")
            .is_err_and(|e| e.contains("dépôt git")),
        "only a repository of the workspace"
    );
    let copy = handle
        .create_copy(id, &sources[0].repository, None, "Export PDF")
        .unwrap();
    assert_eq!(
        handle.copy_holding(&copy.folder.join("src")),
        Some(copy.clone())
    );
    assert_eq!(handle.copy_holding(&project), None);

    // A session works there: listed with its project, and nothing touches the copy meanwhile.
    let send = |event: Value| {
        let stream = transport::connect(&address).unwrap();
        let message = ClientMessage::Hook {
            event,
            entrypoint: None,
            host: None,
        };
        write_message(&stream, &message).unwrap();
    };
    let wait_for = |state: SessionState| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snapshot = handle.snapshot().unwrap();
            if let Some(session) = snapshot.session("s1").filter(|s| s.state == state) {
                return session.clone();
            }
            assert!(Instant::now() < deadline, "never {state:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    send(
        json!({"session_id": "s1", "cwd": copy.folder, "hook_event_name": "UserPromptSubmit",
                "prompt": "Export PDF"}),
    );
    assert_eq!(wait_for(SessionState::Running).workspace_id, Some(id));
    std::fs::write(copy.folder.join("b.txt"), "b\n").unwrap();
    git(&copy.folder, &["add", "--all"]);
    git(&copy.folder, &["commit", "--message", "Deux"]);
    for refused in [
        handle.integrate_copy(&copy.folder).map(drop),
        handle.remove_copy(&copy.folder, None).map(drop),
    ] {
        assert!(refused.unwrap_err().contains("Une session travaille"));
    }
    let listed = handle.workspace_copies(id).unwrap();
    assert_eq!(listed[0].session.as_ref().unwrap().session_id, "s1");
    assert!(listed[0].cannot_integrate.is_some());

    // Its turn ends: the work goes back, then the copy goes.
    send(json!({"session_id": "s1", "cwd": copy.folder, "hook_event_name": "SessionEnd"}));
    let deadline = Instant::now() + Duration::from_secs(5);
    while handle.workspace_copies(id).unwrap()[0]
        .cannot_integrate
        .is_some()
    {
        assert!(Instant::now() < deadline, "the session never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(handle.integrate_copy(&copy.folder).unwrap().commits, 1);
    assert!(project.join("b.txt").exists());
    handle.remove_copy(&copy.folder, None).unwrap();
    assert!(!copy.folder.exists());
    assert!(handle.workspace_copies(id).unwrap().is_empty());
    // A folder Mirador did not make is never touched.
    assert!(handle.remove_copy(&project, None).is_err());
    assert!(project.join("a.txt").exists());

    // Its conversation stays with the project.
    handle.detect().unwrap();
    let session = handle.snapshot().unwrap().session("s1").cloned().unwrap();
    assert_eq!(session.workspace_id, Some(id));
}
