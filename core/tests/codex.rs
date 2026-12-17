//! Codex's sessions through the server, beside Claude Code's. The files are synthetic, shaped
//! like Codex's (0.178.0): no real session is quoted.

use mirador_core::chat_tools::links::LinkFilter;
use mirador_core::detect::DetectConfig;
use mirador_core::model::{AgentKind, SessionState};
use mirador_core::server::{Server, ServerConfig, ServerHandle};
use mirador_core::util::now_ms;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const THREAD: &str = "0199aaaa-0000-7000-8000-000000000001";

fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn record(kind: &str, at: i64, payload: Value) -> String {
    json!({"timestamp": iso(at), "type": kind, "payload": payload}).to_string()
}

fn item(at: i64, item: Value) -> String {
    record(
        "event_msg",
        at,
        json!({"type": "item_completed", "thread_id": THREAD, "turn_id": "u", "item": item}),
    )
}

fn append(path: &Path, lines: &[String]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

/// A turn: the request, a command, the answer.
fn turn(at: i64) -> Vec<String> {
    vec![
        record(
            "event_msg",
            at,
            json!({"type": "task_started", "turn_id": "u"}),
        ),
        record(
            "turn_context",
            at,
            json!({"model": "gpt-5.5-codex", "effort": "medium"}),
        ),
        item(
            at,
            json!({"type": "UserMessage", "id": "p", "content": [{"type": "text", "text": "Ajoute l'export CSV"}]}),
        ),
        item(
            at + 1_000,
            json!({"type": "CommandExecution", "id": "c", "command": ["bash", "-lc", "npm test"],
                   "source": "agent", "status": "completed", "exit_code": 0, "aggregated_output": "ok"}),
        ),
        record(
            "event_msg",
            at + 1_500,
            json!({"type": "token_count", "info": {"total_token_usage":
                {"input_tokens": 12_000, "cached_input_tokens": 9_000, "output_tokens": 400}}}),
        ),
        item(
            at + 2_000,
            json!({"type": "AgentMessage", "id": "a", "phase": "final_answer",
                   "content": [{"type": "Text", "text": "Export ajouté : https://example.com/export"}]}),
        ),
        record(
            "event_msg",
            at + 2_000,
            json!({"type": "task_complete", "turn_id": "u", "last_agent_message": "Export ajouté."}),
        ),
    ]
}

fn meta(at: i64) -> String {
    record(
        "session_meta",
        at,
        json!({"id": THREAD, "timestamp": iso(at), "cwd": "/w/app", "source": "cli",
               "cli_version": "0.178.0", "history_mode": "paginated"}),
    )
}

static NEXT_PIPE: AtomicUsize = AtomicUsize::new(0);

fn start(dir: &Path) -> ServerHandle {
    let address = if cfg!(windows) {
        let n = NEXT_PIPE.fetch_add(1, Ordering::SeqCst);
        format!("mirador-codex-{}-{n}", std::process::id())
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
            codex_home: dir.join(".codex"),
            ..DetectConfig::default()
        },
        on_change: None,
        probe_usage: false,
        fetch_rates: false,
    })
    .unwrap();
    server.handle()
}

fn rollout(dir: &Path) -> PathBuf {
    dir.join(".codex/sessions/2026/12/16")
        .join(format!("rollout-2026-12-16T10-00-00-{THREAD}.jsonl"))
}

#[test]
fn a_codex_session_shows_with_its_conversation_and_stays_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = rollout(dir.path());
    let at = now_ms() - 60_000;
    append(&path, &[vec![meta(at)], turn(at)].concat());
    let written = std::fs::read(&path).unwrap();
    let handle = start(dir.path());
    assert!(handle.scan_transcripts());
    assert!(!handle.scan_transcripts(), "nothing new");

    let snapshot = handle.snapshot().unwrap();
    let session = snapshot.session(THREAD).expect("the session shows");
    assert_eq!(session.agent, AgentKind::Codex);
    assert_eq!(session.state, SessionState::Review);
    assert_eq!(session.title.as_deref(), Some("Ajoute l'export CSV"));
    assert_eq!(session.entrypoint.as_deref(), Some("codex-cli"));

    let conversations = handle.conversations().unwrap();
    assert_eq!(conversations.len(), 1);
    assert_eq!(conversations[0].agent, AgentKind::Codex);
    assert!(!conversations[0].in_editor, "no message can go to it");
    assert_eq!(
        conversations[0].last_message.as_deref(),
        Some("Export ajouté : https://example.com/export")
    );
    let messages = handle.conversation_messages(THREAD, 10).unwrap();
    let texts: Vec<&str> = messages.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "Ajoute l'export CSV",
            "Bash · npm test",
            "Export ajouté : https://example.com/export"
        ]
    );
    assert_eq!(
        handle.conversation_model(THREAD).unwrap().as_deref(),
        Some("gpt-5.5-codex · effort moyen")
    );
    assert_eq!(handle.tokens_of(THREAD).unwrap().used.total(), 12_400);
    let links = handle.conversation_links(THREAD, LinkFilter::All).unwrap();
    assert_eq!(links.items[0].sender_label, "Codex");
    let found = handle.search_conversations("export ajouté").unwrap();
    assert_eq!((found.len(), found[0].messages), (1, 1));

    // Nothing is written to Codex's folder.
    let refusal = handle.rename_session(THREAD, "Export").unwrap_err();
    assert_eq!(
        refusal,
        "Mirador affiche les sessions de Codex en lecture seule."
    );
    assert!(handle.continue_in_mirador(THREAD).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), written);
    // Mirador's own marks work as for any session.
    handle.set_session_pinned(THREAD, true).unwrap();
    handle.mark_session_read(THREAD).unwrap();
    assert_eq!(
        handle.snapshot().unwrap().session(THREAD).unwrap().state,
        SessionState::Idle
    );

    // The name the user gave it in Codex, then took off.
    let index = dir.path().join(".codex/session_index.jsonl");
    let name = |name: &str| json!({"id": THREAD, "thread_name": name, "updated_at": iso(at)});
    let title = || {
        let snapshot = handle.snapshot().unwrap();
        snapshot.session(THREAD).unwrap().title.clone().unwrap()
    };
    append(&index, &[name("Export des commandes").to_string()]);
    assert!(handle.scan_transcripts());
    assert_eq!(title(), "Export des commandes");
    append(&index, &[name("").to_string()]);
    assert!(handle.scan_transcripts());
    assert_eq!(title(), "Ajoute l'export CSV");

    // Archived in Codex: the conversation still reads.
    let archived = dir.path().join(".codex/archived_sessions");
    std::fs::create_dir_all(&archived).unwrap();
    std::fs::rename(&path, archived.join(path.file_name().unwrap())).unwrap();
    handle.scan_transcripts();
    assert_eq!(handle.conversation_messages(THREAD, 10).unwrap().len(), 3);
    // Deleted: the sentence names Codex.
    std::fs::remove_dir_all(&archived).unwrap();
    assert_eq!(
        handle.conversation_messages(THREAD, 10).unwrap_err(),
        "Conversation introuvable : Codex n'en a pas gardé le fil."
    );
}

#[test]
fn without_codex_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let handle = start(dir.path());
    assert!(!handle.scan_transcripts());
    assert!(handle.snapshot().unwrap().sessions.is_empty());
    assert!(!dir.path().join(".codex").exists());
}

#[test]
fn hidden_codex_sessions_leave_the_lists_and_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = rollout(dir.path());
    let at = now_ms() - 60_000;
    append(&path, &[vec![meta(at)], turn(at)].concat());
    let handle = start(dir.path());
    assert!(handle.scan_transcripts());
    assert!(handle.snapshot().unwrap().session(THREAD).is_some());

    // « Afficher les sessions Codex » off: out of every list, its folder no longer read.
    let mut settings = handle.app_settings().unwrap();
    assert!(settings.show_codex_sessions, "on by default");
    settings.show_codex_sessions = false;
    handle.update_app_settings(settings.clone()).unwrap();
    assert!(handle.snapshot().unwrap().session(THREAD).is_none());
    assert!(handle.conversations().unwrap().is_empty());
    assert!(
        handle
            .search_conversations("export ajouté")
            .unwrap()
            .is_empty()
    );
    append(&path, &turn(at + 10_000));
    assert!(!handle.scan_transcripts(), "Codex's folder is not read");

    // Back on: listed again, with what it wrote meanwhile.
    settings.show_codex_sessions = true;
    handle.update_app_settings(settings).unwrap();
    assert!(handle.scan_transcripts());
    assert!(handle.snapshot().unwrap().session(THREAD).is_some());
    assert_eq!(handle.conversations().unwrap().len(), 1);
}
