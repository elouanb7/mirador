//! The changes of `hosted::live` and the messages of `hosted::send` against the `claude` of this
//! machine, to run by hand when Claude
//! Code changes: `cargo test -p mirador-core --test live_change -- --ignored`. It answers to a
//! stand-in for the API on this machine, with a false token and a folder of its own: no account, no
//! cost, and the user's settings are neither read nor written.

#![cfg(unix)]

use mirador_core::chat_tools::compose::{Cited, SessionChoice, compose};
use mirador_core::hosted::{HostedSessions, Spawn, command};
use mirador_core::model::PermissionMode;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What a request to the model asked for.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    model: String,
    effort: String,
}

/// The answers, by a word of the user's message: `LONG` talks for several seconds, `WRITE` asks to
/// write a file after a moment, anything else is answered at once.
struct Api {
    port: u16,
    asked: Arc<Mutex<Vec<Asked>>>,
    /// The user's side of the last request of the conversation, whole.
    said: Arc<Mutex<String>>,
    /// When the request to write a file left.
    wrote_at: Arc<Mutex<Option<Instant>>>,
}

/// How long `WRITE` talks before it asks.
const BEFORE_WRITE: Duration = Duration::from_millis(3_000);

impl Api {
    fn start(file: PathBuf) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = Self {
            port: listener.local_addr().unwrap().port(),
            asked: Arc::default(),
            said: Arc::default(),
            wrote_at: Arc::default(),
        };
        let seen = Seen {
            asked: Arc::clone(&api.asked),
            said: Arc::clone(&api.said),
            wrote_at: Arc::clone(&api.wrote_at),
        };
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let seen = seen.clone();
                let file = file.clone();
                // A connection the program closes early is no failure.
                std::thread::spawn(move || drop(answer(stream, &file, &seen)));
            }
        });
        api
    }

    /// The requests of the conversation itself (those with Claude Code's tools).
    fn last(&self) -> Option<Asked> {
        self.asked.lock().unwrap().last().cloned()
    }
}

/// What the stand-in notes, shared with [`Api`].
#[derive(Clone)]
struct Seen {
    asked: Arc<Mutex<Vec<Asked>>>,
    said: Arc<Mutex<String>>,
    wrote_at: Arc<Mutex<Option<Instant>>>,
}

fn answer(mut stream: TcpStream, file: &Path, seen: &Seen) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let (mut first, mut length) = (String::new(), 0);
    reader.read_line(&mut first)?;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let request: Value = serde_json::from_slice(&body).unwrap_or_default();
    if !first.contains("/v1/messages") || first.contains("count_tokens") {
        let body = json!({"input_tokens": 100, "data": [], "has_more": false}).to_string();
        return write!(
            stream,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
    }
    let messages = request["messages"].as_array().cloned().unwrap_or_default();
    let recent = Value::from(messages[messages.len().saturating_sub(3)..].to_vec()).to_string();
    let main = request["tools"].as_array().is_some_and(|t| t.len() > 3);
    let model = request["model"].as_str().unwrap_or_default().to_string();
    if main {
        *seen.said.lock().unwrap() = texts(&request["messages"]);
        seen.asked.lock().unwrap().push(Asked {
            model: model.clone(),
            effort: request["output_config"]["effort"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        });
    }
    let writes = main && recent.contains("WRITE") && !recent.contains("tool_result");
    let words = match () {
        () if writes => 10,
        () if main && recent.contains("LONG") => 40,
        () => 1,
    };
    let mut message = json!({
        "id": format!("msg_{:?}", Instant::now()), "type": "message", "role": "assistant",
        "model": model, "content": [], "stop_reason": null, "stop_sequence": null,
        "usage": {"input_tokens": 10, "output_tokens": 1},
    });
    if request["stream"] != json!(true) {
        message["content"] = json!([{"type": "text", "text": "ok"}]);
        message["stop_reason"] = json!("end_turn");
        let body = message.to_string();
        return write!(
            stream,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
    }
    write!(
        stream,
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n"
    )?;
    let mut send = |kind: &str, mut value: Value| {
        value["type"] = json!(kind);
        write!(stream, "event: {kind}\ndata: {value}\n\n")?;
        stream.flush()
    };
    send("message_start", json!({"message": message}))?;
    send(
        "content_block_start",
        json!({"index": 0, "content_block": {"type": "text", "text": ""}}),
    )?;
    for word in 0..words {
        send(
            "content_block_delta",
            json!({"index": 0, "delta": {"type": "text_delta", "text": format!("mot{word} ")}}),
        )?;
        if words > 1 {
            std::thread::sleep(BEFORE_WRITE / 10);
        }
    }
    send("content_block_stop", json!({"index": 0}))?;
    if writes {
        let input = json!({"file_path": file, "content": "bonjour\n"}).to_string();
        send(
            "content_block_start",
            json!({"index": 1, "content_block": {"type": "tool_use", "id": "toolu_1", "name": "Write", "input": {}}}),
        )?;
        send(
            "content_block_delta",
            json!({"index": 1, "delta": {"type": "input_json_delta", "partial_json": input}}),
        )?;
        send("content_block_stop", json!({"index": 1}))?;
    }
    let reason = if writes { "tool_use" } else { "end_turn" };
    send(
        "message_delta",
        json!({"delta": {"stop_reason": reason, "stop_sequence": null}, "usage": {"output_tokens": words}}),
    )?;
    send("message_stop", json!({}))?;
    if writes {
        *seen.wrote_at.lock().unwrap() = Some(Instant::now());
    }
    Ok(())
}

/// Every text of the messages, one after the other.
fn texts(messages: &Value) -> String {
    match messages {
        Value::String(text) => format!("{text}\n"),
        Value::Array(items) => items.iter().map(texts).collect(),
        Value::Object(fields) => ["content", "text"]
            .iter()
            .filter_map(|name| fields.get(*name))
            .map(texts)
            .collect(),
        _ => String::new(),
    }
}

/// A session of the real `claude` in a folder of its own.
struct Session {
    dir: tempfile::TempDir,
    hosted: HostedSessions,
    api: Api,
    id: String,
}

impl Session {
    fn start(prompt: &str, mode: PermissionMode) -> Self {
        let dir = tempfile::tempdir().unwrap();
        // As Claude Code names it.
        let root = dir.path().canonicalize().unwrap();
        let (project, config) = (root.join("projet"), root.join("config"));
        std::fs::create_dir_all(&project).unwrap();
        std::fs::create_dir_all(&config).unwrap();
        let trusted =
            json!({"hasTrustDialogAccepted": true, "hasCompletedProjectOnboarding": true});
        let known = json!({
            "hasCompletedOnboarding": true, "theme": "dark",
            "projects": {project.to_string_lossy(): trusted},
        });
        std::fs::write(config.join(".claude.json"), known.to_string()).unwrap();
        // Tells that a request was made, and answers nothing.
        let note = format!("touch '{}'", root.join("asked").display());
        let settings = json!({
            "skipDangerousModePermissionPrompt": true,
            "hooks": {"PermissionRequest": [{"hooks": [{"type": "command", "command": note}]}]},
        });
        std::fs::write(config.join("settings.json"), settings.to_string()).unwrap();
        let api = Api::start(project.join("cree.txt"));

        let path = std::env::var_os("PATH");
        let program = command::find_claude(path.as_deref(), &mirador_core::paths::home())
            .expect("Claude Code on this machine");
        let kept = ["PATH", "HOME", "USER", "TMPDIR", "LANG"];
        let mut env: Vec<(String, String)> = kept
            .iter()
            .filter_map(|name| Some((name.to_string(), std::env::var(name).ok()?)))
            .collect();
        for (name, value) in [
            ("CLAUDE_CONFIG_DIR", config.to_string_lossy().into_owned()),
            (
                "ANTHROPIC_BASE_URL",
                format!("http://127.0.0.1:{}", api.port),
            ),
            ("ANTHROPIC_AUTH_TOKEN", "false-token".into()),
            ("DISABLE_AUTOUPDATER", "1".into()),
            ("DISABLE_TELEMETRY", "1".into()),
        ] {
            env.push((name.into(), value));
        }
        let choice = SessionChoice {
            model: Some("opus".into()),
            effort: Some("high".into()),
            permission_mode: Some(mode),
            ..SessionChoice::default()
        };
        let id = command::new_session_id();
        let hosted = HostedSessions::new(None);
        hosted
            .start(Spawn {
                session_id: id.clone(),
                program,
                args: command::claude_args(&id, prompt, &choice),
                cwd: project,
                env: command::session_env(env),
                terminal: None,
            })
            .unwrap();
        let session = Self {
            dir,
            hosted,
            api,
            id,
        };
        assert!(
            eventually(20, || session.api.last().is_some()),
            "no request to the model:\n{}",
            session.screen()
        );
        session
    }

    fn mode(&self, mode: PermissionMode) {
        let began = Instant::now();
        let changed = self.hosted.change_mode(&self.id, mode);
        let took = began.elapsed().as_millis();
        println!("{mode:?} in {took} ms: {changed:?}");
        assert!(changed.is_ok(), "{changed:?}\n{}", self.screen());
    }

    fn choose(&self, choice: SessionChoice) {
        let began = Instant::now();
        let changed = self.hosted.change_choice(&self.id, &choice);
        let took = began.elapsed().as_millis();
        println!("{choice:?} in {took} ms: {changed:?}");
        assert!(changed.is_ok(), "{changed:?}\n{}", self.screen());
    }

    fn screen(&self) -> String {
        self.hosted
            .status(&self.id)
            .map(|s| s.tail.join("\n"))
            .unwrap_or_default()
    }

    fn works(&self) -> bool {
        self.screen().contains("esc to interrupt")
    }

    fn has(&self, file: &str) -> bool {
        self.dir.path().join(file).exists()
    }
}

fn eventually(seconds: u64, mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn picked(model: Option<&str>, effort: Option<&str>, ultracode: Option<bool>) -> SessionChoice {
    SessionChoice {
        model: model.map(Into::into),
        effort: effort.map(Into::into),
        ultracode,
        ..SessionChoice::default()
    }
}

#[test]
#[ignore = "starts the real Claude Code"]
fn everything_changes_while_claude_works() {
    use PermissionMode::{AcceptEdits, Auto, Supervised};
    let session = Session::start("LONG", Supervised);
    let config = session.dir.path().join("config/settings.json");
    let settings = std::fs::read_to_string(&config).unwrap();
    for mode in [AcceptEdits, Supervised, Auto, AcceptEdits] {
        session.mode(mode);
    }
    session.choose(picked(Some("sonnet"), Some("low"), None));
    session.choose(picked(None, Some("xhigh"), None));
    session.choose(picked(None, None, Some(true)));
    assert!(
        session.works(),
        "still the same turn:\n{}",
        session.screen()
    );
    assert!(eventually(20, || !session.works()), "{}", session.screen());

    // At rest too, and the message goes with what was picked.
    session.choose(picked(None, None, Some(false)));
    session.mode(Supervised);
    session.hosted.send(&session.id, "suite", &[]).unwrap();
    let next = Asked {
        model: "claude-sonnet-5-6".into(),
        effort: "xhigh".into(),
    };
    assert!(
        eventually(8, || session.api.last() == Some(next.clone())),
        "{:?}\n{}",
        session.api.last(),
        session.screen()
    );
    assert_eq!(std::fs::read_to_string(&config).unwrap(), settings);
}

#[test]
#[ignore = "starts the real Claude Code"]
fn full_access_is_left_and_found_again_while_claude_works() {
    use PermissionMode::{FullAccess, Supervised};
    let session = Session::start("LONG", FullAccess);
    session.mode(Supervised);
    assert!(session.works(), "{}", session.screen());
    // Claude Code offers it again to a session started in it, and to no other.
    session.mode(FullAccess);
    session.mode(Supervised);
}

/// Eight sessions at once, each changed or written to a little before or after its request comes: a request made
/// is never allowed. (A file written without a request is « Modifications acceptées » at work.)
#[test]
#[ignore = "starts the real Claude Code"]
fn a_request_that_comes_meanwhile_is_left_to_the_user() {
    let runs: Vec<_> = (0..8)
        .map(|run| {
            std::thread::spawn(move || {
                let session = Session::start("WRITE", PermissionMode::Supervised);
                let began = Instant::now();
                // From half a second before to just after.
                let before = Duration::from_millis(500 - run * 70);
                std::thread::sleep((BEFORE_WRITE - before).saturating_sub(began.elapsed()));
                let changed = match run % 3 {
                    0 => session
                        .hosted
                        .change_mode(&session.id, PermissionMode::AcceptEdits),
                    1 => {
                        let choice = picked(Some("sonnet"), Some("low"), None);
                        session.hosted.change_choice(&session.id, &choice)
                    }
                    _ => session.hosted.send(&session.id, "suite", &[]),
                };
                assert!(eventually(5, || session
                    .api
                    .wrote_at
                    .lock()
                    .unwrap()
                    .is_some()));
                std::thread::sleep(Duration::from_millis(1_200));
                // Claude Code takes no answer at first (« You can answer in a moment »).
                let asked = session.has("asked");
                let answerable = !asked || eventually(8, || session.screen().contains("❯ 1. Yes"));
                let written = session.has("projet/cree.txt");
                println!("{before:?} before: {changed:?}, asked {asked}, written {written}");
                assert!(asked || written, "{}", session.screen());
                assert!(
                    !(asked && written),
                    "allowed by a key:\n{}",
                    session.screen()
                );
                assert!(
                    answerable,
                    "it waits for the user, who can answer:\n{}",
                    session.screen()
                );
            })
        })
        .collect();
    for run in runs {
        run.join().unwrap();
    }
}

/// The user's words are theirs, a long text they pasted is marked as such, and a joined file is
/// there: at rest, and while Claude works.
#[test]
#[ignore = "starts the real Claude Code"]
fn a_message_arrives_as_the_user_made_it() {
    let session = Session::start("LONG", PermissionMode::Supervised);
    let project = session.dir.path().canonicalize().unwrap().join("projet");
    let joined = project.join(".mirador/attachments");
    std::fs::create_dir_all(&joined).unwrap();
    let send = |text: &str, pasted: &[String]| {
        let began = Instant::now();
        let sent = session.hosted.send(&session.id, text, pasted);
        println!("sent in {} ms: {sent:?}", began.elapsed().as_millis());
        assert!(sent.is_ok(), "{sent:?}\n{}", session.screen());
        // The latest message, once Claude Code sends it on.
        let last = text.lines().next().unwrap().to_string();
        let mut said = String::new();
        let arrived = eventually(25, || {
            said = session.api.said.lock().unwrap().clone();
            said.contains(&last)
        });
        assert!(arrived, "« {last} » never came:\n{}", session.screen());
        said
    };
    let mentioned = |name: &str| {
        std::fs::write(joined.join(name), format!("CONTENU DE {name}\n")).unwrap();
        compose(&project, "", &[], &[joined.join(name)], Cited::ByFullPath).unwrap()
    };

    // While Claude works: it waits for the end of the turn.
    let words: String = (0..60)
        .map(|n| format!("ligne {n} de mes mots\n"))
        .collect();
    let file = mentioned("été-note.md");
    let said = send(&format!("Premier\n{words}\n{file}"), &[]);
    assert!(said.contains("ligne 59 de mes mots"), "{said}");
    assert!(said.contains("CONTENU DE été-note.md"), "{said}");
    assert!(!said.contains("pasted_content"), "{said}");
    assert!(eventually(20, || !session.works()), "{}", session.screen());

    // At rest: files alone, then a mention at the very end, ten times over (a list opens under it).
    for n in 0..10 {
        let file = mentioned(&format!("note {n}.md"));
        let text = if n == 0 {
            file.clone()
        } else {
            format!("Fichier {n} {file}")
        };
        let said = send(&text, &[]);
        assert!(said.contains(&format!("CONTENU DE note {n}.md")), "{said}");
    }

    // A log pasted between two sentences: only the log is marked.
    let log: String = (0..30).map(|n| format!("erreur {n}\n")).collect();
    let said = send(
        &format!("Voici le journal :\n{log}\nCorrige-la."),
        std::slice::from_ref(&log),
    );
    let marked = said
        .split("<pasted_content")
        .nth(1)
        .expect("the log is marked");
    let (marked, after) = marked.split_once("</pasted_content").unwrap();
    assert!(marked.contains("erreur 0") && marked.contains("erreur 29"));
    assert!(!marked.contains("Voici le journal") && !marked.contains("Corrige-la"));
    assert!(after.contains("Corrige-la."), "{after}");
}
