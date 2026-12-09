//! The plan's usage limits asked of Claude Code itself, as `/usage` shows them: the status line
//! only runs in the terminal, and the editor extension never starts it.
//!
//! Mirador starts Claude Code without a prompt, sends one control request (`get_usage`), reads
//! the answer and lets it stop. No message goes to Claude and no token is spent. Mirador never
//! reads the account's credentials: Claude Code asks Anthropic with its own. Hooks are off for
//! that run (Mirador's own would see a session), as are MCP servers; nothing is saved.
//!
//! Claude Code calls this request experimental: an answer Mirador cannot read is dropped, and
//! the status line stays the other source.

use crate::picker::haiku::claude_path;
use crate::usage::RateLimits;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// Claude Code starts in about 2 s; past this, the run is stopped.
pub const TIMEOUT: Duration = Duration::from_secs(20);
const REQUEST_ID: &str = "mirador-usage";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProbeError {
    #[error("{}", tr!("Claude Code introuvable sur ce Mac."))]
    ClaudeCodeMissing,
    #[error("{}", tr!("Claude Code n'a pas répondu en {0}s.", TIMEOUT.as_secs()))]
    Timeout,
    #[error("{}", tr!("Claude Code n'a pas donné les quotas : {0}", .0))]
    Failed(String),
    /// An API key account, or a plan without usage limits.
    #[error("{}", tr!("Ce compte Claude n'a pas de quotas de forfait."))]
    NoLimits,
}

/// `claude` arguments: no prompt, control requests on standard input, nothing saved, no hook,
/// no MCP server.
pub fn args() -> Vec<String> {
    [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--safe-mode",
        "--strict-mcp-config",
        "--settings",
        r#"{"disableAllHooks":true}"#,
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect()
}

/// The one line written to Claude Code.
pub fn request_line() -> String {
    json!({
        "type": "control_request",
        "request_id": REQUEST_ID,
        "request": {"subtype": "get_usage"},
    })
    .to_string()
}

/// `None` when `line` is not the answer to [`request_line`]; the limits, or why none, when it
/// is.
pub fn parse_reply(line: &str) -> Option<Result<RateLimits, ProbeError>> {
    let value: Value = serde_json::from_str(line.trim()).ok()?;
    if value.get("type").and_then(Value::as_str) != Some("control_response") {
        return None;
    }
    let response = value.get("response")?;
    if response.get("request_id").and_then(Value::as_str) != Some(REQUEST_ID) {
        return None;
    }
    if response.get("subtype").and_then(Value::as_str) != Some("success") {
        let error = response
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or(tr!("réponse inattendue"));
        return Some(Err(ProbeError::Failed(error.chars().take(160).collect())));
    }
    let usage = response.get("response")?;
    if usage.get("rate_limits_available").and_then(Value::as_bool) == Some(false) {
        return Some(Err(ProbeError::NoLimits));
    }
    Some(
        usage
            .get("rate_limits")
            .and_then(RateLimits::parse_usage_reply)
            .ok_or(ProbeError::NoLimits),
    )
}

/// Asks Claude Code, run in the temporary folder, within [`TIMEOUT`]. Blocks: call it off the
/// interface's thread.
pub fn ask() -> Result<RateLimits, ProbeError> {
    let claude = claude_path().ok_or(ProbeError::ClaudeCodeMissing)?;
    let mut child = Command::new(claude)
        .args(args())
        .current_dir(std::env::temp_dir())
        // Started from a Claude Code session (the CLI), `claude` would refuse to nest.
        .env_remove("CLAUDECODE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| ProbeError::Failed(error.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        // Closed right after: Claude Code answers, then stops on its own.
        let _ = writeln!(stdin, "{}", request_line());
    }
    let stdout = child.stdout.take();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let Some(stdout) = stdout else { return };
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(reply) = parse_reply(&line) {
                let _ = sender.send(reply);
                return;
            }
        }
        let _ = sender.send(Err(ProbeError::Failed(tr!("aucune réponse").into())));
    });
    let reply = receiver
        .recv_timeout(TIMEOUT)
        .unwrap_or(Err(ProbeError::Timeout));
    let _ = child.kill();
    let _ = child.wait();
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_limits_from_the_answer() {
        let line = json!({
            "type": "control_response",
            "response": {"subtype": "success", "request_id": REQUEST_ID, "response": {
                "rate_limits_available": true,
                "rate_limits": {
                    "five_hour": {"utilization": 42, "utilization_precise": 41.6,
                                  "resets_at": "2026-12-07T15:00:00.5+00:00"},
                    "seven_day": {"utilization": 9, "resets_at": "2026-12-09T20:00:00+00:00"},
                    "seven_day_opus": null
                }
            }}
        })
        .to_string();
        let limits = parse_reply(&line).unwrap().unwrap();
        let five = limits.five_hour.unwrap();
        assert_eq!(five.used_percentage, Some(41.6));
        assert_eq!(five.resets_at, Some(1_796_655_600));
        assert_eq!(limits.seven_day.unwrap().used_percentage, Some(9.0));
    }

    #[test]
    fn other_lines_and_failures() {
        assert_eq!(parse_reply(r#"{"type":"system","subtype":"init"}"#), None);
        assert_eq!(parse_reply("not json"), None);
        let other_id = json!({"type": "control_response",
            "response": {"subtype": "success", "request_id": "x", "response": {}}});
        assert_eq!(parse_reply(&other_id.to_string()), None);
        let failed = json!({"type": "control_response",
            "response": {"subtype": "error", "request_id": REQUEST_ID, "error": "Unknown subtype"}});
        assert_eq!(
            parse_reply(&failed.to_string()),
            Some(Err(ProbeError::Failed("Unknown subtype".into())))
        );
        let api_key = json!({"type": "control_response",
            "response": {"subtype": "success", "request_id": REQUEST_ID,
                         "response": {"rate_limits_available": false, "rate_limits": null}}});
        assert_eq!(
            parse_reply(&api_key.to_string()),
            Some(Err(ProbeError::NoLimits))
        );
    }

    #[test]
    fn the_run_saves_nothing_and_skips_hooks() {
        let args = args();
        assert!(args.contains(&"--no-session-persistence".to_string()));
        assert!(args.contains(&r#"{"disableAllHooks":true}"#.to_string()));
        assert!(!args.iter().any(|a| a == "--model"), "no prompt, no model");
    }

    /// The real Claude Code of this machine: `cargo test -p mirador-core -- --ignored usage_probe`.
    #[test]
    #[ignore]
    fn live_claude_code_gives_the_limits() {
        let limits = ask().expect("limits");
        assert!(limits.five_hour.is_some() || limits.seven_day.is_some());
    }
}
