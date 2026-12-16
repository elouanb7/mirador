//! Records shaped like Codex's (0.178.0), written for the tests: no real session is quoted.

use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Wednesday 16 December 2026, 10:00:00 UTC.
pub const START: i64 = 1_797_415_200_000;

pub fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .unwrap()
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn thread(n: u32) -> String {
    format!("0199aaaa-0000-7000-8000-{n:012}")
}

pub fn record(kind: &str, at: i64, payload: Value) -> String {
    json!({"timestamp": iso(at), "type": kind, "payload": payload}).to_string()
}

pub fn event(at: i64, payload: Value) -> String {
    record("event_msg", at, payload)
}

/// A « paginated » item, done.
pub fn item(at: i64, item: Value) -> String {
    event(
        at,
        json!({"type": "item_completed", "thread_id": "t", "turn_id": "u", "item": item,
               "completed_at_ms": at}),
    )
}

/// The first line; `more` is laid over it (`source`, `history_mode`…).
pub fn meta(n: u32, cwd: &str, more: Value) -> String {
    let mut payload = json!({
        "id": thread(n), "session_id": thread(n), "timestamp": iso(START), "cwd": cwd,
        "originator": "codex_cli_rs", "cli_version": "0.178.0", "source": "cli",
        "model_provider": "openai", "history_mode": "paginated",
        "base_instructions": {"text": "You are a coding agent."}
    });
    for (key, value) in more.as_object().unwrap() {
        payload[key] = value.clone();
    }
    record("session_meta", START, payload)
}

pub fn started(at: i64) -> String {
    event(
        at,
        json!({"type": "task_started", "turn_id": "u", "model_context_window": 272_000}),
    )
}

pub fn finished(at: i64, answer: &str) -> String {
    event(
        at,
        json!({"type": "task_complete", "turn_id": "u", "last_agent_message": answer}),
    )
}

pub fn prompt(at: i64, text: &str) -> String {
    item(
        at,
        json!({"type": "UserMessage", "id": format!("p{at}"),
               "content": [{"type": "text", "text": text, "text_elements": []}]}),
    )
}

pub fn answer(at: i64, text: &str, phase: &str) -> String {
    item(
        at,
        json!({"type": "AgentMessage", "id": format!("a{at}"), "phase": phase,
               "content": [{"type": "Text", "text": text}]}),
    )
}

/// The session's total after an answer: input (cache included), read from the cache, output.
pub fn tokens(at: i64, input: u64, cached: u64, output: u64) -> String {
    event(
        at,
        json!({"type": "token_count", "info": {
            "total_token_usage": {"input_tokens": input, "cached_input_tokens": cached,
                "output_tokens": output, "reasoning_output_tokens": 0, "total_tokens": input + output},
            "last_token_usage": {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2},
            "model_context_window": 272_000
        }, "rate_limits": null}),
    )
}

/// The file of thread `n`, under Codex's folder.
pub fn path(home: &Path, n: u32) -> PathBuf {
    home.join("sessions/2026/12/16")
        .join(format!("rollout-2026-12-16T11-00-00-{}.jsonl", thread(n)))
}

/// Appends to `path`, its folders made.
pub fn append(path: &Path, lines: &[String]) {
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

/// Sets when `path` was last written.
pub fn touch(path: &Path, at: i64) {
    let file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(at as u64);
    file.set_modified(at).unwrap();
}
