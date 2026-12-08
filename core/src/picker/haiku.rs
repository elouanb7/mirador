//! Claude Haiku, two ways:
//!
//! - with an Anthropic key saved (« Clés API »): the Messages API, the answer constrained by a
//!   JSON schema to one of the identifiers or `none`;
//! - without: `claude -p --model haiku` through the user's Claude Code, a few hundred tokens on
//!   the subscription's programmatic credit (the one exception to « Mirador ne fait jamais
//!   travailler Claude », cahier des charges).
//!
//! Either way only the project picker's prompt is sent: the request, the workspaces' names,
//! clients, keywords and descriptions, the last corrections.

use super::{MODEL_INSTRUCTIONS, StepError, last_known_id};
use crate::api_keys::with_anthropic_key;
use crate::http::{HttpClient, HttpRequest};
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const MESSAGES_URL: &str = "https://api.anthropic.com/v1/messages";
/// The current Haiku.
pub const MODEL: &str = "claude-haiku-5-5";
/// Room for a little thinking and the short JSON answer.
pub const MAX_TOKENS: u32 = 1024;
/// The answer that says no workspace fits.
pub const NONE: &str = "none";
/// Past this, the cascade goes on without Haiku (API).
pub const API_TIMEOUT: Duration = Duration::from_secs(6);
/// `claude -p` starts Claude Code first: a few seconds more than the API.
pub const CLI_TIMEOUT: Duration = Duration::from_secs(12);

/// The system prompt of the API call: the shared instructions, and the way out.
pub fn api_system_prompt() -> String {
    format!("{MODEL_INSTRUCTIONS} Si aucun projet ne correspond, l'identifiant est {NONE}.")
}

/// The Messages API body: the prompt of [`super::model_prompt`] as the user's message, the
/// answer constrained to `{reason, workspace}` (the reason first, docs/verifications.md,
/// question 6), `workspace` one of `ids` or [`NONE`]. Low effort: a quick classification. No
/// sampling parameter (refused by API version 2026-10-21).
pub fn api_request(prompt: &str, ids: &[String]) -> Value {
    let mut options: Vec<&str> = ids.iter().map(String::as_str).collect();
    options.push(NONE);
    json!({
        "model": MODEL,
        "max_tokens": MAX_TOKENS,
        "system": api_system_prompt(),
        "messages": [{"role": "user", "content": prompt}],
        "output_config": {
            "effort": "low",
            "format": {
                "type": "json_schema",
                "schema": {
                    "type": "object",
                    "properties": {
                        "reason": {"type": "string"},
                        "workspace": {"type": "string", "enum": options},
                    },
                    "required": ["reason", "workspace"],
                    "additionalProperties": false,
                },
            },
        },
    })
}

/// The identifier in a Messages API reply (`None` for [`NONE`]). Content blocks are read by
/// type: thinking blocks may come first.
pub fn parse_api_reply(reply: &Value, ids: &[String]) -> Result<Option<String>, StepError> {
    let answer = json_answer(reply)?;
    match answer
        .get("workspace")
        .and_then(Value::as_str)
        .map(str::trim)
    {
        Some(NONE) => Ok(None),
        Some(id) if ids.iter().any(|known| known == id) => Ok(Some(id.to_string())),
        _ => Err(StepError::Unreadable),
    }
}

/// The JSON object a Messages API reply constrained by a JSON schema holds in its text block.
/// Content blocks are read by type: thinking blocks may come first. A refusal is
/// [`StepError::Declined`]; an answer cut by `max_tokens` does not parse.
pub fn json_answer(reply: &Value) -> Result<Value, StepError> {
    if reply.get("stop_reason").and_then(Value::as_str) == Some("refusal") {
        return Err(StepError::Declined);
    }
    let text = reply
        .get("content")
        .and_then(Value::as_array)
        .and_then(|blocks| {
            blocks
                .iter()
                .find(|b| b.get("type").and_then(Value::as_str) == Some("text"))
        })
        .and_then(|b| b.get("text"))
        .and_then(Value::as_str)
        .ok_or(StepError::Unreadable)?;
    serde_json::from_str(text).map_err(|_| StepError::Unreadable)
}

/// Claude Haiku through the Messages API with the user's key, within [`API_TIMEOUT`].
pub fn ask_api(
    http: &dyn HttpClient,
    key: &str,
    prompt: &str,
    ids: &[String],
) -> Result<Option<String>, StepError> {
    let reply = post_api(http, key, api_request(prompt, ids), API_TIMEOUT)?;
    parse_api_reply(&reply, ids)
}

/// Sends a Messages API request (`body`) with the user's Anthropic key, within `timeout`; the
/// reply's body when Anthropic answered 2xx. Shared with `reply_suggestion`.
pub fn post_api(
    http: &dyn HttpClient,
    key: &str,
    body: Value,
    timeout: Duration,
) -> Result<Value, StepError> {
    let request = with_anthropic_key(HttpRequest::post(MESSAGES_URL, body, timeout), key);
    let reply = http.send(&request).map_err(|error| {
        eprintln!("mirador: haiku: {error:?}");
        StepError::from_http(&error)
    })?;
    if !(200..300).contains(&reply.status) {
        eprintln!("mirador: haiku: status {}", reply.status);
        return Err(StepError::from_status(reply.status));
    }
    Ok(reply.body)
}

/// Haiku's instructions for `claude -p`: Claude Code's own system prompt is replaced by these
/// few lines.
pub fn cli_system_prompt() -> String {
    format!(
        "{MODEL_INSTRUCTIONS} Écris l'identifiant seul sur la dernière ligne (par exemple w3), \
         sans rien après."
    )
}

/// `claude` arguments for one answer from Haiku, the prompt going through standard input. No
/// tools, no hooks (Mirador's own would record the request as a session), no MCP server, no
/// CLAUDE.md, nothing saved.
pub fn cli_args() -> Vec<String> {
    [
        "-p",
        "--model",
        "haiku",
        "--output-format",
        "json",
        "--no-session-persistence",
        "--safe-mode",
        "--strict-mcp-config",
        "--settings",
        r#"{"disableAllHooks":true}"#,
        "--system-prompt",
        &cli_system_prompt(),
        // Last: it takes a list.
        "--tools",
        "",
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect()
}

/// The identifier in `claude -p --output-format json`'s output, when it is one of `ids`.
pub fn parse_cli_output(stdout: &str, ids: &[String]) -> Result<String, StepError> {
    let output: Value =
        serde_json::from_str(stdout.trim()).map_err(|_| StepError::ClaudeCodeFailed)?;
    if output.get("is_error").and_then(Value::as_bool) == Some(true) {
        return Err(StepError::ClaudeCodeFailed);
    }
    let result = output
        .get("result")
        .and_then(Value::as_str)
        .ok_or(StepError::ClaudeCodeFailed)?;
    last_known_id(result, ids).ok_or(StepError::Unreadable)
}

/// Where `claude` may be: a Mac app started from the Dock does not get the shell's `PATH`, so
/// the usual install folders come after it.
pub fn claude_candidates(home: &Path, path_var: Option<&OsStr>) -> Vec<PathBuf> {
    let name = format!("claude{}", std::env::consts::EXE_SUFFIX);
    let mut candidates: Vec<PathBuf> = path_var
        .map(|path| {
            std::env::split_paths(path)
                .map(|dir| dir.join(&name))
                .collect()
        })
        .unwrap_or_default();
    for dir in [".local/bin", ".claude/local", ".npm-global/bin", ".bun/bin"] {
        candidates.push(home.join(dir).join(&name));
    }
    for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
        candidates.push(Path::new(dir).join(&name));
    }
    candidates
}

/// The `claude` found on this machine, if any (a few `stat` calls).
pub fn claude_path() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH");
    claude_candidates(&crate::paths::home(), path_var.as_deref())
        .into_iter()
        .find(|candidate| candidate.is_file())
}

/// Claude Haiku through Claude Code, run in the temporary folder, within [`CLI_TIMEOUT`].
pub fn ask_cli(prompt: &str, ids: &[String]) -> Result<String, StepError> {
    let claude = claude_path().ok_or(StepError::ClaudeCodeMissing)?;
    let stdout = run_with_timeout(
        Command::new(claude)
            .args(cli_args())
            .current_dir(std::env::temp_dir())
            // Started from a Claude Code session (the CLI), `claude` would refuse to nest.
            .env_remove("CLAUDECODE"),
        prompt,
        CLI_TIMEOUT,
    )?;
    parse_cli_output(&stdout, ids)
}

/// Runs `command` with `input` on its standard input; its standard output when it succeeds
/// within `timeout` (it is killed when too slow).
fn run_with_timeout(
    command: &mut Command,
    input: &str,
    timeout: Duration,
) -> Result<String, StepError> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            eprintln!("mirador: picker: claude: {error}");
            StepError::ClaudeCodeFailed
        })?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let mut stdout = child.stdout.take().ok_or(StepError::ClaudeCodeFailed)?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                eprintln!(
                    "mirador: picker: claude: no answer within {}s",
                    timeout.as_secs()
                );
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let text = reader.join().map_err(|_| StepError::ClaudeCodeFailed)?;
    match status {
        None => Err(StepError::Timeout),
        Some(status) if status.success() => Ok(text),
        Some(_) => Err(StepError::ClaudeCodeFailed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::HttpError;
    use crate::http::Method;
    use crate::http::testing::FakeHttp;
    use crate::picker::tests::ids;

    /// A Messages API reply, as documented: content blocks, `stop_reason`, `usage`.
    fn reply(text: &str) -> Value {
        json!({
            "id": "msg_01",
            "type": "message",
            "role": "assistant",
            "model": "claude-haiku-5-5",
            "content": [
                {"type": "thinking", "thinking": "", "signature": "sig"},
                {"type": "text", "text": text},
            ],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 812, "output_tokens": 41},
        })
    }

    #[test]
    fn the_api_request_constrains_the_answer() {
        let body = api_request("Projets : …\n\nDemande : export", &ids());
        assert_eq!(body["model"], "claude-haiku-5-5");
        assert_eq!(body["max_tokens"], 1024);
        assert!(
            body["system"]
                .as_str()
                .unwrap()
                .starts_with(MODEL_INSTRUCTIONS)
        );
        assert!(
            body["system"]
                .as_str()
                .unwrap()
                .ends_with("l'identifiant est none.")
        );
        assert_eq!(
            body["messages"],
            json!([{"role": "user", "content": "Projets : …\n\nDemande : export"}])
        );
        assert_eq!(body["output_config"]["effort"], "low");
        let format = &body["output_config"]["format"];
        assert_eq!(format["type"], "json_schema");
        assert_eq!(
            format["schema"]["properties"]["workspace"]["enum"],
            json!(["w1", "w2", "w3", "none"])
        );
        assert_eq!(format["schema"]["required"], json!(["reason", "workspace"]));
        assert_eq!(format["schema"]["additionalProperties"], false);
        for field in ["temperature", "top_p", "top_k", "thinking"] {
            assert!(body.get(field).is_none(), "{field} is not sent");
        }
    }

    #[test]
    fn reads_api_replies() {
        assert_eq!(
            parse_api_reply(
                &reply(r#"{"reason": "La saisie des temps, c'est pointage.", "workspace": "w2"}"#),
                &ids()
            ),
            Ok(Some("w2".into()))
        );
        assert_eq!(
            parse_api_reply(
                &reply(r#"{"reason": "Rien.", "workspace": "none"}"#),
                &ids()
            ),
            Ok(None)
        );
        assert_eq!(
            parse_api_reply(&reply(r#"{"reason": "?", "workspace": "w9"}"#), &ids()),
            Err(StepError::Unreadable)
        );
        assert_eq!(
            parse_api_reply(&reply("w2"), &ids()),
            Err(StepError::Unreadable)
        );
        let refused = json!({"type": "message", "content": [], "stop_reason": "refusal",
            "stop_details": {"type": "refusal", "category": null}});
        assert_eq!(parse_api_reply(&refused, &ids()), Err(StepError::Declined));
    }

    #[test]
    fn asks_the_messages_api_with_the_key() {
        let http = FakeHttp::default();
        http.reply(
            "/v1/messages",
            200,
            reply(r#"{"reason": "Bornes.", "workspace": "w3"}"#),
        );
        assert_eq!(
            ask_api(&http, "sk-ant-test", "Demande : borne", &ids()),
            Ok(Some("w3".into()))
        );
        let sent = &http.sent()[0];
        assert_eq!(sent.method, Method::Post);
        assert_eq!(sent.url, "https://api.anthropic.com/v1/messages");
        assert_eq!(sent.header_value("x-api-key"), Some("sk-ant-test"));
        assert_eq!(sent.header_value("anthropic-version"), Some("2026-10-21"));
        assert_eq!(sent.timeout, API_TIMEOUT);

        http.reply(
            "/v1/messages",
            401,
            json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}}),
        );
        assert_eq!(
            ask_api(&http, "bad", "x", &ids()),
            Err(StepError::KeyRefused)
        );
        http.reply("/v1/messages", 529, json!({"type": "error"}));
        assert_eq!(ask_api(&http, "k", "x", &ids()), Err(StepError::Busy));
        http.fail("/v1/messages", HttpError::Timeout);
        assert_eq!(ask_api(&http, "k", "x", &ids()), Err(StepError::Timeout));
    }

    #[test]
    fn reads_cli_output() {
        let output = |result: &str, is_error: bool| {
            json!({"type": "result", "subtype": "success", "is_error": is_error, "result": result})
                .to_string()
        };
        assert_eq!(
            parse_cli_output(
                &output("La demande parle de saisie des temps (pas w1).\nw2", false),
                &ids()
            ),
            Ok("w2".into())
        );
        assert_eq!(
            parse_cli_output(&output("w2", true), &ids()),
            Err(StepError::ClaudeCodeFailed),
            "an error is no answer"
        );
        assert_eq!(
            parse_cli_output(&output("w12 ou w3x", false), &ids()),
            Err(StepError::Unreadable)
        );
        assert_eq!(
            parse_cli_output("not json", &ids()),
            Err(StepError::ClaudeCodeFailed)
        );
    }

    #[test]
    fn the_cli_runs_without_tools_or_hooks() {
        let args = cli_args();
        let after = |flag: &str| {
            args.iter()
                .position(|a| a == flag)
                .map(|i| args[i + 1].as_str())
        };
        assert_eq!(args[0], "-p");
        assert_eq!(after("--model"), Some("haiku"));
        assert_eq!(after("--output-format"), Some("json"));
        assert_eq!(after("--settings"), Some(r#"{"disableAllHooks":true}"#));
        assert!(
            after("--system-prompt")
                .unwrap()
                .starts_with(MODEL_INSTRUCTIONS)
        );
        assert_eq!(args[args.len() - 2..], ["--tools", ""]);
    }

    #[test]
    fn looks_for_claude_on_the_path_then_in_install_folders() {
        let home = Path::new("/home/u");
        let path = std::env::join_paths(["/bin", "/opt/tools"]).unwrap();
        let candidates = claude_candidates(home, Some(&path));
        let name = format!("claude{}", std::env::consts::EXE_SUFFIX);
        assert_eq!(candidates[0], Path::new("/bin").join(&name));
        assert_eq!(candidates[1], Path::new("/opt/tools").join(&name));
        assert!(candidates.contains(&home.join(".local/bin").join(&name)));
    }

    /// A real call: `ANTHROPIC_API_KEY=… cargo test -p mirador-core -- --ignored live_haiku`.
    /// Spends a few hundred tokens. The key is never printed.
    #[test]
    #[ignore]
    fn live_haiku_picks_a_workspace() {
        let Ok(key) = std::env::var("ANTHROPIC_API_KEY") else {
            eprintln!("ANTHROPIC_API_KEY not set: skipped");
            return;
        };
        let http = crate::http::UreqClient::default();
        let workspaces = crate::picker::tests::registry();
        let prompt = crate::picker::model_prompt(
            "La borne de la mairie ne sort plus de veille",
            &workspaces,
            &[],
        );
        let started = Instant::now();
        let answer = ask_api(&http, &key, &prompt, &ids());
        eprintln!("haiku: {answer:?} in {:?}", started.elapsed());
        assert_eq!(answer, Ok(Some("w3".into())));
    }
}
