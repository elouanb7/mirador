//! `mirador-hook`: called by Claude Code for each hook event.
//!
//! Forwards the event to Mirador over the local socket and, for a permission request, waits
//! for the user's decision and prints it for Claude Code.
//!
//! It never gets in the way: Mirador closed, unreadable input, unexpected reply or no decision
//! in time all end the same way — exit 0 with nothing on stdout, and Claude Code asks in the
//! editor as if Mirador did not exist.
//!
//!     mirador-hook [--socket <address>] [--wait <seconds>]
//!
//! `mirador-hook statusline [--previous <hex>]` is Claude Code's status line command instead:
//! see [`status_line`].
//!
//! `mirador-hook keeper --dir <dir>` is not called by Claude Code: Mirador starts it to hold a
//! hosted session's terminal, so the session goes on when Mirador quits or updates (see
//! `mirador_core::hosted::keeper`). It lives as long as that session.

use mirador_core::hook_event::is_blocking_event;
use mirador_core::protocol::{ClientMessage, ServerMessage, read_message, write_message};
use mirador_core::{paths, transport};
use serde_json::Value;
use std::io::{BufReader, Read, Write};
use std::sync::Arc;
use std::time::Duration;

mod editor_answer;
mod status_line;

/// Just under Claude Code's default hook timeout (600 s): leave on our own, without a decision.
const DEFAULT_WAIT_SECS: u64 = 590;
const MAX_INPUT_BYTES: u64 = 8 * 1024 * 1024;

struct Args {
    socket: Option<String>,
    wait: Option<Duration>,
    /// Run as the status line command.
    status_line: bool,
    /// The user's own status line, encoded (`claude_settings::encode_previous`).
    previous: Option<String>,
}

fn parse_args() -> Args {
    let mut args = Args {
        socket: None,
        wait: None,
        status_line: false,
        previous: None,
    };
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--socket" => args.socket = iter.next(),
            "--wait" => {
                if let Some(secs) = iter.next().and_then(|s| s.parse().ok()) {
                    args.wait = Some(Duration::from_secs(secs));
                }
            }
            "statusline" => args.status_line = true,
            "--previous" => args.previous = iter.next(),
            _ => {}
        }
    }
    args
}

fn main() {
    #[cfg(unix)]
    if std::env::args().nth(1).as_deref() == Some(mirador_core::hosted::keeper::SUBCOMMAND) {
        let dir = std::env::args()
            .skip_while(|arg| arg != "--dir")
            .nth(1)
            .map_or_else(paths::kept_dir, std::path::PathBuf::from);
        std::process::exit(mirador_core::hosted::keeper::run(&dir));
    }
    let args = parse_args();
    let default_wait = if args.status_line {
        status_line::MAX_SECS
    } else {
        DEFAULT_WAIT_SECS
    };
    let wait = args.wait.unwrap_or(Duration::from_secs(default_wait));
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        std::process::exit(0);
    });
    if args.status_line {
        status_line::run(args.socket.as_deref(), args.previous.as_deref());
        return;
    }
    if let Some(output) = run(&args) {
        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(output.as_bytes());
        let _ = stdout.flush();
    }
}

fn run(args: &Args) -> Option<String> {
    let mut input = String::new();
    std::io::stdin()
        .take(MAX_INPUT_BYTES)
        .read_to_string(&mut input)
        .ok()?;
    let event: Value = serde_json::from_str(&input).ok()?;
    let name = event.get("hook_event_name")?.as_str()?.to_string();

    let address = args.socket.clone().unwrap_or_else(paths::socket_address);
    let stream = Arc::new(transport::connect(&address).ok()?);
    let watched = editor_answer::bash_command(&event);
    let entrypoint = std::env::var("CLAUDE_CODE_ENTRYPOINT")
        .ok()
        .filter(|e| !e.is_empty());
    let host = Some(mirador_core::editors::HostEnv::from_environment()).filter(|h| !h.is_empty());
    write_message(
        &*stream,
        &ClientMessage::Hook {
            event,
            entrypoint,
            host,
        },
    )
    .ok()?;
    if !is_blocking_event(&name) {
        return None;
    }
    if let Some(command) = watched {
        watch_for_editor_answer(Arc::clone(&stream), &command);
    }

    match read_message::<ServerMessage, _>(BufReader::new(&*stream)).ok()?? {
        ServerMessage::Decision { output } if is_decision_for(&output, &name) => {
            serde_json::to_string(&output).ok()
        }
        _ => None,
    }
}

/// A Bash request answered in the editor: the approved command starts under Claude Code. Then
/// tell Mirador and leave without a decision (Claude Code has moved on).
fn watch_for_editor_answer(stream: Arc<transport::LocalStream>, command: &str) {
    let Some(claude) = editor_answer::claude_pid() else {
        return;
    };
    let needle = editor_answer::needle(command);
    let since = std::time::Instant::now();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(editor_answer::POLL);
            if editor_answer::started(claude, &needle, since.elapsed().as_secs()) {
                let _ = write_message(&*stream, &ClientMessage::AnsweredInEditor);
                std::process::exit(0);
            }
        }
    });
}

/// Only prints a decision shaped for this very event.
fn is_decision_for(output: &Value, event_name: &str) -> bool {
    output
        .get("hookSpecificOutput")
        .and_then(|o| o.get("hookEventName"))
        .and_then(Value::as_str)
        == Some(event_name)
}
