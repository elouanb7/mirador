//! « En cours » followed live: the server watches the `STATUS.md` of a workspace at work and
//! tells the apps when Claude ticks a box.

use mirador_core::detect::{Candidate, DetectConfig};
use mirador_core::protocol::{ClientMessage, write_message};
use mirador_core::server::{Server, ServerConfig};
use mirador_core::store::Store;
use mirador_core::transport;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// Writes the file with a date other than the one it had (coarse clocks).
fn write_status(path: &Path, text: &str) {
    let before = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    loop {
        std::fs::write(path, text).unwrap();
        let after: Option<SystemTime> = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if after != before {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_gauge_follows_the_boxes_claude_ticks() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("app");
    std::fs::create_dir(&project).unwrap();
    // Sessions are matched on the real path (`/private/var/…` for `/var/…` on macOS).
    let project = mirador_core::paths::canonical(&project).unwrap();
    let folder = project.to_string_lossy().into_owned();
    let db_path = dir.path().join("status.db");
    Store::open(&db_path)
        .unwrap()
        .upsert_candidates(
            &[Candidate {
                key: project.clone(),
                name: "app".into(),
                folders: vec![project.clone()],
                ..Candidate::default()
            }],
            1,
        )
        .unwrap();
    let address = if cfg!(windows) {
        format!("mirador-status-{}", std::process::id())
    } else {
        dir.path()
            .join("status.sock")
            .to_string_lossy()
            .into_owned()
    };
    let changes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&changes);
    let server = Server::bind(ServerConfig {
        address: address.clone(),
        db_path,
        detect: DetectConfig {
            home: dir.path().to_path_buf(),
            claude_home: dir.path().join(".claude"),
            claude_json: dir.path().join(".claude.json"),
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

    let status_path = project.join("STATUS.md");
    write_status(
        &status_path,
        "## En cours : Jauge\n- [x] Cœur\n- [ ] FFI\n- [ ] App Mac\n",
    );
    let progress = || {
        handle
            .project_status(&project)
            .and_then(|status| status.tasks.into_iter().next())
            .map(|task| task.label())
    };
    assert_eq!(progress().as_deref(), Some("1/3"));

    // Claude works in the workspace.
    let stream = transport::connect(&address).unwrap();
    write_message(
        &stream,
        &ClientMessage::Hook {
            event: json!({"session_id": "s1", "cwd": folder, "hook_event_name": "UserPromptSubmit",
                          "prompt": "Ajoute la jauge"}),
            entrypoint: Some("claude-vscode".into()),
            host: None,
        },
    )
    .unwrap();
    drop(stream);
    let deadline = Instant::now() + Duration::from_secs(5);
    while handle
        .snapshot()
        .unwrap()
        .session("s1")
        .and_then(|s| s.workspace_id)
        .is_none()
    {
        assert!(Instant::now() < deadline, "the session never came");
        std::thread::sleep(Duration::from_millis(20));
    }

    // It ticks a box: the apps hear of it within the watch's interval, without asking.
    let before = changes.load(Ordering::SeqCst);
    write_status(
        &status_path,
        "## En cours : Jauge\n- [x] Cœur\n- [x] FFI\n- [ ] App Mac\n",
    );
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        if changes.load(Ordering::SeqCst) > before && progress().as_deref() == Some("2/3") {
            break;
        }
        assert!(Instant::now() < deadline, "the new box was never seen");
        std::thread::sleep(Duration::from_millis(50));
    }

    // The task is over: the section goes away.
    write_status(&status_path, "## Fait récemment\n- Jauge\n");
    let deadline = Instant::now() + Duration::from_secs(6);
    while progress().is_some() {
        assert!(Instant::now() < deadline, "the finished task stayed");
        std::thread::sleep(Duration::from_millis(50));
    }
}
