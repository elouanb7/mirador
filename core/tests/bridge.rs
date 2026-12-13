//! The server end to end, with a fake hook speaking the protocol.

use mirador_core::answer::Answer;
use mirador_core::client;
use mirador_core::detect::{Candidate, DetectConfig};
use mirador_core::model::{Channel, RequestKind, SessionState, Snapshot, WorkspaceStatus};
use mirador_core::protocol::{ClientMessage, ServerMessage, read_message, write_message};
use mirador_core::server::{Server, ServerConfig};
use mirador_core::store::Store;
use mirador_core::transport::{self, LocalStream};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::BufReader;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TestServer {
    address: String,
    _dir: tempfile::TempDir,
}

fn start() -> TestServer {
    let dir = tempfile::tempdir().unwrap();
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let address = if cfg!(windows) {
        format!("mirador-bridge-{}-{n}", std::process::id())
    } else {
        dir.path()
            .join(format!("m{n}.sock"))
            .to_string_lossy()
            .into_owned()
    };
    let config = ServerConfig {
        address: address.clone(),
        db_path: dir.path().join("mirador.db"),
        detect: DetectConfig {
            home: dir.path().to_path_buf(),
            claude_home: dir.path().join(".claude"),
            claude_json: dir.path().join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: None,
        probe_usage: false,
        fetch_rates: false,
    };
    let server = Server::bind(config).unwrap();
    std::thread::spawn(move || server.run());
    TestServer { address, _dir: dir }
}

fn event(name: &str, extra: Value) -> Value {
    let mut event = json!({"session_id": "s1", "cwd": "/w/app", "transcript_path": "/t.jsonl", "hook_event_name": name});
    for (k, v) in extra.as_object().unwrap() {
        event[k] = v.clone();
    }
    event
}

fn send_hook(address: &str, event: Value) -> LocalStream {
    let stream = transport::connect(address).unwrap();
    write_message(
        &stream,
        &ClientMessage::Hook {
            event,
            entrypoint: Some("claude-vscode".into()),
            host: None,
        },
    )
    .unwrap();
    stream
}

fn snapshot(address: &str) -> Snapshot {
    match client::request(address, &ClientMessage::Status).unwrap() {
        ServerMessage::Status { snapshot } => snapshot,
        other => panic!("unexpected reply {other:?}"),
    }
}

fn wait_until(address: &str, what: &str, test: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let snap = snapshot(address);
        if test(&snap) {
            return snap;
        }
        assert!(Instant::now() < deadline, "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn answer(address: &str, request_id: i64, answer: Answer) -> ServerMessage {
    client::request(
        address,
        &ClientMessage::Answer {
            request_id,
            answer,
            channel: Channel::Cli,
        },
    )
    .unwrap()
}

fn read_reply(stream: &LocalStream) -> Option<ServerMessage> {
    read_message(BufReader::new(stream)).unwrap()
}

fn bash(command: &str) -> Value {
    json!({"tool_name": "Bash", "tool_input": {"command": command}, "permission_suggestions": [
        {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": command}], "behavior": "allow", "destination": "localSettings"}
    ]})
}

#[test]
fn ping_answers_with_the_version() {
    let server = start();
    assert!(client::is_running(&server.address));
}

#[test]
fn a_permission_waits_for_the_users_click() {
    let server = start();
    drop(send_hook(
        &server.address,
        event("UserPromptSubmit", json!({"prompt": "Lance la migration"})),
    ));
    let hook = send_hook(
        &server.address,
        event("PermissionRequest", bash("npm run migrate")),
    );
    let snap = wait_until(&server.address, "pending request", |s| s.pending.len() == 1);
    let request = &snap.pending[0];
    assert_eq!(request.text, "npm run migrate");
    assert_eq!(snap.sessions[0].state, SessionState::Waiting);
    assert_eq!(
        snap.sessions[0].title.as_deref(),
        Some("Lance la migration")
    );
    assert_eq!(
        snap.sessions[0].entrypoint.as_deref(),
        Some("claude-vscode")
    );

    // A question answer is refused for a permission; nothing reaches the hook.
    let wrong = answer(
        &server.address,
        request.id,
        Answer::Answers {
            answers: BTreeMap::new(),
        },
    );
    assert!(matches!(wrong, ServerMessage::Error { .. }));

    assert_eq!(
        answer(
            &server.address,
            request.id,
            Answer::AllowAlways { suggestion: 0 }
        ),
        ServerMessage::Ok
    );
    let Some(ServerMessage::Decision { output }) = read_reply(&hook) else {
        panic!("the hook expected a decision");
    };
    assert_eq!(
        output["hookSpecificOutput"]["hookEventName"],
        "PermissionRequest"
    );
    assert_eq!(
        output["hookSpecificOutput"]["decision"]["behavior"],
        "allow"
    );
    assert_eq!(
        output["hookSpecificOutput"]["decision"]["updatedPermissions"][0]["rules"][0]["ruleContent"],
        "npm run migrate"
    );
    let snap = wait_until(&server.address, "request answered", |s| {
        s.pending.is_empty()
    });
    assert_eq!(snap.sessions[0].state, SessionState::Running);

    // Answering twice is refused.
    assert!(matches!(
        answer(&server.address, request.id, Answer::Allow),
        ServerMessage::Error { .. }
    ));
}

#[test]
fn a_question_gets_its_answers() {
    let server = start();
    let input = json!({"questions": [{"question": "Quelle couleur ?", "header": "Couleur",
        "options": [{"label": "Orange"}, {"label": "Gris"}], "multiSelect": false}]});
    let hook = send_hook(
        &server.address,
        event(
            "PermissionRequest",
            json!({"tool_name": "AskUserQuestion", "tool_input": input}),
        ),
    );
    let snap = wait_until(&server.address, "pending question", |s| {
        s.pending.len() == 1
    });
    assert_eq!(snap.pending[0].kind, RequestKind::Question);
    let answers = BTreeMap::from([("Quelle couleur ?".to_string(), "Gris".to_string())]);
    assert_eq!(
        answer(
            &server.address,
            snap.pending[0].id,
            Answer::Answers { answers }
        ),
        ServerMessage::Ok
    );
    let Some(ServerMessage::Decision { output }) = read_reply(&hook) else {
        panic!("the hook expected a decision");
    };
    let decision = &output["hookSpecificOutput"]["decision"];
    assert_eq!(
        decision["updatedInput"]["answers"]["Quelle couleur ?"],
        "Gris"
    );
    assert_eq!(decision["updatedInput"]["questions"], input["questions"]);
}

#[test]
fn release_hands_back_to_the_editor() {
    let server = start();
    let hook = send_hook(
        &server.address,
        event("PermissionRequest", bash("rm -rf build")),
    );
    let snap = wait_until(&server.address, "pending", |s| s.pending.len() == 1);
    assert_eq!(
        answer(&server.address, snap.pending[0].id, Answer::Release),
        ServerMessage::Ok
    );
    assert_eq!(read_reply(&hook), Some(ServerMessage::Release));
}

#[test]
fn answered_in_the_editor_releases_the_hook() {
    let server = start();
    let hook = send_hook(
        &server.address,
        event("PermissionRequest", bash("cargo test")),
    );
    wait_until(&server.address, "pending", |s| s.pending.len() == 1);
    drop(send_hook(
        &server.address,
        event(
            "PostToolUse",
            json!({"tool_name": "Bash", "tool_input": {"command": "cargo test"}}),
        ),
    ));
    assert_eq!(read_reply(&hook), Some(ServerMessage::Release));
    let snap = wait_until(&server.address, "settled", |s| s.pending.is_empty());
    assert_eq!(snap.sessions[0].state, SessionState::Running);
}

/// A long command approved in the editor: the hook sees it start and says so before leaving,
/// long before the command ends (no PostToolUse yet).
#[test]
fn the_hook_tells_an_answer_given_in_the_editor() {
    let server = start();
    let hook = send_hook(
        &server.address,
        event("PermissionRequest", bash("cargo test --release")),
    );
    let snap = wait_until(&server.address, "pending", |s| s.pending.len() == 1);
    let id = snap.pending[0].id;
    write_message(&hook, &ClientMessage::AnsweredInEditor).unwrap();
    drop(hook);
    let snap = wait_until(&server.address, "settled", |s| s.pending.is_empty());
    assert_eq!(snap.sessions[0].state, SessionState::Running);
    assert!(matches!(
        answer(&server.address, id, Answer::Allow),
        ServerMessage::Error { .. }
    ));
}

/// Auto mode: the hook let the call go as if settled in the editor, then Claude Code says the
/// editor shows it. The notice carries the call, and the app is told to bring the editor up
/// only with « Ramener l'éditeur quand une autorisation l'attend » on, once per notice.
#[test]
fn a_permission_shown_in_the_editor_brings_the_editor_up_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let address = if cfg!(windows) {
        format!("mirador-bridge-editor-prompt-{}", std::process::id())
    } else {
        dir.path()
            .join("prompt.sock")
            .to_string_lossy()
            .into_owned()
    };
    let server = Server::bind(ServerConfig {
        address: address.clone(),
        db_path: dir.path().join("prompt.db"),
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

    for on in [false, true] {
        let settings = mirador_core::settings::AppSettings {
            raise_editor_for_prompts: on,
            ..handle.app_settings().unwrap()
        };
        handle.update_app_settings(settings).unwrap();
        let session = if on { "s-on" } else { "s-off" };
        let with_session = |mut raw: Value| {
            raw["session_id"] = json!(session);
            raw
        };
        let hook = send_hook(
            &address,
            with_session(event("PermissionRequest", bash("npm run migrate"))),
        );
        wait_until(&address, "pending", |s| {
            s.pending.iter().any(|r| r.session_id == session)
        });
        write_message(&hook, &ClientMessage::AnsweredInEditor).unwrap();
        drop(hook);
        wait_until(&address, "let go", |s| {
            !s.pending.iter().any(|r| r.session_id == session)
        });
        drop(send_hook(
            &address,
            with_session(event(
                "Notification",
                json!({"notification_type": "permission_prompt",
                       "message": "Claude needs your permission to use Bash"}),
            )),
        ));
        let snap = wait_until(&address, "the notice", |s| {
            s.pending.iter().any(|r| r.session_id == session)
        });
        let notice = snap
            .pending
            .iter()
            .find(|r| r.session_id == session)
            .unwrap();
        assert_eq!(notice.kind, RequestKind::Notice);
        assert!(notice.in_editor);
        assert_eq!(notice.text, "npm run migrate");
        let raises = handle.take_editor_raises();
        if on {
            assert_eq!(raises, vec![notice.id]);
        } else {
            assert!(raises.is_empty(), "off by default");
        }
        assert!(handle.take_editor_raises().is_empty(), "given once");
        // Never an answer from Mirador.
        assert!(
            handle
                .answer(notice.id, Answer::Allow, Channel::Notch)
                .is_err()
        );
    }
}

#[test]
fn a_hook_that_goes_away_takes_its_request_with_it() {
    let server = start();
    let hook = send_hook(
        &server.address,
        event("PermissionRequest", bash("make deploy")),
    );
    let snap = wait_until(&server.address, "pending", |s| s.pending.len() == 1);
    let id = snap.pending[0].id;
    drop(hook);
    wait_until(&server.address, "expired", |s| s.pending.is_empty());
    assert!(matches!(
        answer(&server.address, id, Answer::Allow),
        ServerMessage::Error { .. }
    ));
}

#[test]
fn unreadable_hook_input_is_dropped() {
    let server = start();
    let stream = send_hook(
        &server.address,
        json!({"hook_event_name": "PermissionRequest"}),
    );
    assert_eq!(
        read_reply(&stream),
        None,
        "connection closed without a decision"
    );
    assert!(snapshot(&server.address).pending.is_empty());
}

#[test]
fn the_app_answers_in_process_and_hears_every_change() {
    let dir = tempfile::tempdir().unwrap();
    let address = if cfg!(windows) {
        format!("mirador-bridge-app-{}", std::process::id())
    } else {
        dir.path().join("app.sock").to_string_lossy().into_owned()
    };
    let changes = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = std::sync::Arc::clone(&changes);
    let server = Server::bind(ServerConfig {
        address: address.clone(),
        db_path: dir.path().join("app.db"),
        detect: DetectConfig {
            home: dir.path().to_path_buf(),
            claude_home: dir.path().join(".claude"),
            claude_json: dir.path().join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: Some(std::sync::Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })),
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    let handle = server.handle();
    std::thread::spawn(move || server.run());

    let hook = send_hook(&address, event("PermissionRequest", bash("cargo publish")));
    let deadline = Instant::now() + Duration::from_secs(5);
    let id = loop {
        if let Some(request) = handle.snapshot().unwrap().pending.first() {
            break request.id;
        }
        assert!(Instant::now() < deadline, "request never recorded");
        std::thread::sleep(Duration::from_millis(20));
    };
    let before = changes.load(Ordering::SeqCst);
    assert!(before >= 1, "the hook event was announced");

    handle.answer(id, Answer::Allow, Channel::Notch).unwrap();
    let Some(ServerMessage::Decision { output }) = read_reply(&hook) else {
        panic!("the hook expected a decision");
    };
    assert_eq!(
        output["hookSpecificOutput"]["decision"]["behavior"],
        "allow"
    );
    assert!(
        changes.load(Ordering::SeqCst) > before,
        "the answer was announced"
    );
    assert!(handle.answer(id, Answer::Allow, Channel::Notch).is_err());
}

#[test]
fn the_app_lists_set_aside_workspaces_and_brings_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("registry.db");
    Store::open(&db_path)
        .unwrap()
        .upsert_candidates(
            &[Candidate {
                key: "/w/app".into(),
                name: "app".into(),
                folders: vec!["/w/app".into()],
                ..Candidate::default()
            }],
            1,
        )
        .unwrap();
    let address = if cfg!(windows) {
        format!("mirador-bridge-registry-{}", std::process::id())
    } else {
        dir.path()
            .join("registry.sock")
            .to_string_lossy()
            .into_owned()
    };
    let server = Server::bind(ServerConfig {
        address,
        db_path,
        detect: DetectConfig::default(),
        on_change: None,
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    let handle = server.handle();

    let id = handle.all_workspaces().unwrap()[0].id;
    handle
        .set_workspace_status(id, WorkspaceStatus::Ignored)
        .unwrap();
    assert!(handle.snapshot().unwrap().workspaces.is_empty());
    let all = handle.all_workspaces().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].status, WorkspaceStatus::Ignored);

    // Brought back as a suggestion: in the snapshot again.
    handle
        .set_workspace_status(id, WorkspaceStatus::Suggested)
        .unwrap();
    let shown = handle.snapshot().unwrap().workspaces;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].status, WorkspaceStatus::Suggested);

    // An unknown workspace fails before any editor starts.
    assert_eq!(
        handle.open_workspace(id + 100),
        Err(format!("Workspace n° {} introuvable.", id + 100))
    );
}

#[test]
fn the_app_renames_and_deletes_tags_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("tags.db");
    let candidate = |n: usize| Candidate {
        key: format!("/w/app{n}").into(),
        name: format!("app{n}"),
        folders: vec![format!("/w/app{n}").into()],
        ..Candidate::default()
    };
    Store::open(&db_path)
        .unwrap()
        .upsert_candidates(&[candidate(1), candidate(2)], 1)
        .unwrap();
    let changes = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = std::sync::Arc::clone(&changes);
    let server = Server::bind(ServerConfig {
        address: if cfg!(windows) {
            format!("mirador-bridge-tags-{}", std::process::id())
        } else {
            dir.path().join("tags.sock").to_string_lossy().into_owned()
        },
        db_path,
        detect: DetectConfig::default(),
        on_change: Some(std::sync::Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })),
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    let handle = server.handle();
    let ids: Vec<i64> = handle
        .all_workspaces()
        .unwrap()
        .iter()
        .map(|w| w.id)
        .collect();
    handle
        .set_workspace_tags(ids[0], vec!["Maison".into(), "Freelance".into()])
        .unwrap();
    handle
        .set_workspace_tags(ids[1], vec!["maison".into()])
        .unwrap();
    let tags_of = |id: i64| {
        handle
            .snapshot()
            .unwrap()
            .workspaces
            .into_iter()
            .find(|w| w.id == id)
            .unwrap()
            .tags
    };

    let before = changes.load(Ordering::SeqCst);
    assert_eq!(handle.rename_tag("maison", "Perso"), Ok(2));
    assert!(changes.load(Ordering::SeqCst) > before, "the apps are told");
    assert_eq!(tags_of(ids[0]), ["Perso", "Freelance"]);
    assert_eq!(tags_of(ids[1]), ["Perso"]);

    // An empty name is refused; a tag nobody carries changes nothing and tells nobody.
    assert_eq!(
        handle.rename_tag("Perso", "  "),
        Err("Le nom ne peut pas être vide.".to_string())
    );
    let before = changes.load(Ordering::SeqCst);
    assert_eq!(handle.rename_tag("Absent", "Autre"), Ok(0));
    assert_eq!(handle.delete_tag("Absent"), Ok(0));
    assert_eq!(changes.load(Ordering::SeqCst), before);

    assert_eq!(handle.delete_tag("PERSO"), Ok(2));
    assert!(changes.load(Ordering::SeqCst) > before, "the apps are told");
    assert_eq!(tags_of(ids[0]), ["Freelance"]);
    assert!(tags_of(ids[1]).is_empty());
}

#[test]
fn a_one_off_session_leaves_unsorted_and_still_asks() {
    let dir = tempfile::tempdir().unwrap();
    let address = if cfg!(windows) {
        format!("mirador-bridge-one-off-{}", std::process::id())
    } else {
        dir.path()
            .join("one-off.sock")
            .to_string_lossy()
            .into_owned()
    };
    let changes = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = std::sync::Arc::clone(&changes);
    let server = Server::bind(ServerConfig {
        address: address.clone(),
        db_path: dir.path().join("one-off.db"),
        detect: DetectConfig {
            home: dir.path().to_path_buf(),
            claude_home: dir.path().join(".claude"),
            claude_json: dir.path().join(".claude.json"),
            ..DetectConfig::default()
        },
        on_change: Some(std::sync::Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })),
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    let handle = server.handle();
    std::thread::spawn(move || server.run());

    let start = |id: &str, cwd: &str| {
        drop(send_hook(
            &address,
            json!({"session_id": id, "cwd": cwd, "hook_event_name": "SessionStart"}),
        ));
    };
    start("s1", "/elsewhere/essai");
    wait_until(&address, "the session", |s| s.session("s1").is_some());
    assert!(handle.snapshot().unwrap().one_off.is_empty());

    let before = changes.load(Ordering::SeqCst);
    handle.set_session_one_off("s1", true).unwrap();
    assert!(changes.load(Ordering::SeqCst) > before, "the apps are told");
    assert!(handle.snapshot().unwrap().one_off.contains("s1"));
    // Over the socket too (`mirador status`).
    assert!(snapshot(&address).one_off.contains("s1"));

    // Its permission requests still wait for a click.
    let hook = send_hook(
        &address,
        json!({"session_id": "s1", "cwd": "/elsewhere/essai", "hook_event_name": "PermissionRequest",
               "tool_name": "Bash", "tool_input": {"command": "rm -rf build"}}),
    );
    let shown = wait_until(&address, "the request", |s| !s.pending.is_empty());
    handle
        .answer(
            shown.pending[0].id,
            Answer::Deny { message: None },
            Channel::Notch,
        )
        .unwrap();
    assert!(matches!(
        read_reply(&hook),
        Some(ServerMessage::Decision { .. })
    ));

    // « Toujours ponctuel dans ce dossier », then a new session there.
    assert_eq!(
        handle.keep_folder_one_off("s1").unwrap(),
        std::path::PathBuf::from("/elsewhere/essai")
    );
    start("s2", "/elsewhere/essai");
    wait_until(&address, "the second session", |s| s.one_off.contains("s2"));
    assert_eq!(
        handle.one_off_settings().unwrap().folders,
        vec![std::path::PathBuf::from("/elsewhere/essai")]
    );
    handle
        .remove_one_off_folder(std::path::Path::new("/elsewhere/essai"))
        .unwrap();
    let after = handle.snapshot().unwrap();
    assert!(after.one_off.contains("s1"), "marked by hand: stays");
    assert!(!after.one_off.contains("s2"));
    assert!(
        handle
            .remove_one_off_folder(std::path::Path::new("/elsewhere/essai"))
            .is_err()
    );

    // « Sans workspace »: the scratch folder, under the home folder, made on demand.
    let scratch = handle.ready_scratch_folder().unwrap();
    assert_eq!(scratch, dir.path().join("Mirador"));
    assert!(scratch.is_dir());
    start("s3", &scratch.to_string_lossy());
    wait_until(&address, "the scratch session", |s| {
        s.one_off.contains("s3")
    });
    assert!(handle.set_scratch_folder(Some("relatif")).is_err());
}
