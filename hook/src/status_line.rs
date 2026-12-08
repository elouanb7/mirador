//! `mirador-hook statusline`: Claude Code's status line command, as « Connecter Claude Code »
//! installs it.
//!
//! Claude Code writes the session's state as JSON on stdin and shows what the command prints.
//! Mirador only takes `rate_limits` (the plan's usage), sends it to the app without waiting
//! for a reply, and prints:
//! - the user's own status line, when there was one before (`--previous`): run with the same
//!   input, its output printed as is, so the terminal shows what it showed before;
//! - otherwise a short line, « 5 h 42 % · semaine 18 % », or nothing.
//!
//! Mirador closed, input that is not JSON, no `rate_limits`: the line is printed all the same.

use mirador_core::claude_settings;
use mirador_core::protocol::{ClientMessage, write_message};
use mirador_core::usage::{self, RateLimits};
use mirador_core::{paths, transport, util};
use serde_json::Value;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

/// Claude Code cancels a slow status line anyway; never linger longer than this.
pub const MAX_SECS: u64 = 30;
const MAX_INPUT_BYTES: u64 = 1024 * 1024;

pub fn run(socket: Option<&str>, previous: Option<&str>) {
    let mut input = Vec::new();
    let _ = std::io::stdin()
        .take(MAX_INPUT_BYTES)
        .read_to_end(&mut input);
    let rate_limits = serde_json::from_slice::<Value>(&input)
        .ok()
        .and_then(|json| json.get("rate_limits").cloned())
        .filter(Value::is_object);
    if let Some(rate_limits) = &rate_limits {
        forward(socket, rate_limits.clone());
    }
    let output = match previous.and_then(claude_settings::decode_previous) {
        Some(previous) => run_previous(&previous, &input),
        None => rate_limits
            .as_ref()
            .and_then(RateLimits::parse)
            .and_then(|limits| usage::terminal_line(&limits, util::now_ms()))
            .map(|line| format!("{line}\n").into_bytes()),
    };
    if let Some(output) = output {
        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(&output);
        let _ = stdout.flush();
    }
}

/// Hands the limits to Mirador; nothing happens when it is not running.
fn forward(socket: Option<&str>, rate_limits: Value) {
    let address = socket
        .map(str::to_string)
        .unwrap_or_else(paths::socket_address);
    if let Ok(stream) = transport::connect(&address) {
        let _ = write_message(&stream, &ClientMessage::StatusLine { rate_limits });
    }
}

/// The user's status line, run as Claude Code would: through the shell, with the same input.
fn run_previous(previous: &Value, input: &[u8]) -> Option<Vec<u8>> {
    let command = previous.get("command")?.as_str()?;
    let mut shell = if cfg!(windows) {
        let mut shell = Command::new("cmd");
        shell.arg("/C").arg(command);
        shell
    } else {
        let mut shell = Command::new("sh");
        shell.arg("-c").arg(command);
        shell
    };
    let mut child = shell
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .ok()?;
    // Written from another thread: a command that prints before reading cannot block us.
    let mut stdin = child.stdin.take()?;
    let input = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let output = child.wait_with_output().ok()?;
    let _ = writer.join();
    Some(output.stdout)
}
