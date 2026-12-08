//! A small local model served by Ollama on this machine: free, offline, nothing leaves the
//! machine.

use super::{MODEL_INSTRUCTIONS, StepError, last_known_id};
use serde_json::{Value, json};
use std::time::Duration;

pub const CHAT_URL: &str = "http://127.0.0.1:11434/api/chat";
/// Past this, the cascade goes on without Ollama.
pub const TIMEOUT: Duration = Duration::from_secs(8);

/// The body of Ollama's `/api/chat`: the answer is constrained to `{reason, workspace}`, the
/// reason first (it makes small models right more often, docs/verifications.md, question 6),
/// the workspace one of `ids`.
pub fn request(model: &str, prompt: &str, ids: &[String]) -> Value {
    json!({
        "model": model,
        "stream": false,
        "messages": [
            {"role": "system", "content": MODEL_INSTRUCTIONS},
            {"role": "user", "content": prompt},
        ],
        "format": {
            "type": "object",
            "properties": {
                "reason": {"type": "string"},
                "workspace": {"type": "string", "enum": ids},
            },
            "required": ["reason", "workspace"],
        },
        "options": {"temperature": 0},
    })
}

/// The workspace identifier in Ollama's reply, when it is one of `ids`.
pub fn parse_reply(reply: &Value, ids: &[String]) -> Option<String> {
    let content = reply.pointer("/message/content")?.as_str()?;
    match serde_json::from_str::<Value>(content) {
        Ok(answer) => answer
            .get("workspace")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| ids.iter().any(|known| known == id))
            .map(str::to_string),
        Err(_) => last_known_id(content, ids),
    }
}

/// Ollama on this machine, within [`TIMEOUT`]. The identifier it chose.
pub fn ask(model: &str, prompt: &str, ids: &[String]) -> Result<String, StepError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        // Local: never through a proxy.
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .post(CHAT_URL)
        .send_json(request(model, prompt, ids))
        .map_err(|error| {
            eprintln!("mirador: picker: ollama: {error}");
            match error {
                ureq::Error::Timeout(_) => StepError::Timeout,
                _ => StepError::Unreachable,
            }
        })?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        // 404: the model is not pulled.
        return Err(StepError::from_status(status));
    }
    let reply = response
        .body_mut()
        .read_json::<Value>()
        .map_err(|_| StepError::Unreadable)?;
    parse_reply(&reply, ids).ok_or(StepError::Unreadable)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picker::tests::ids;

    #[test]
    fn the_request_constrains_the_answer() {
        let request = request("llama3.2:3b", "Projets : …", &ids());
        assert_eq!(request["model"], "llama3.2:3b");
        assert_eq!(request["stream"], false);
        assert_eq!(request["messages"][0]["content"], MODEL_INSTRUCTIONS);
        assert_eq!(request["messages"][1]["content"], "Projets : …");
        let format = &request["format"];
        assert_eq!(
            format["properties"]["workspace"]["enum"],
            json!(["w1", "w2", "w3"])
        );
        assert_eq!(format["required"], json!(["reason", "workspace"]));
    }

    #[test]
    fn reads_replies() {
        let reply = |content: &str| json!({"model": "m", "message": {"role": "assistant", "content": content}, "done": true});
        let ok = reply(r#"{"reason": "Le portail gère l'OIDC.", "workspace": "w1"}"#);
        assert_eq!(parse_reply(&ok, &ids()), Some("w1".into()));
        let unknown = reply(r#"{"reason": "?", "workspace": "w9"}"#);
        assert_eq!(parse_reply(&unknown, &ids()), None);
        let prose = reply("C'est la borne, donc w3.");
        assert_eq!(parse_reply(&prose, &ids()), Some("w3".into()));
        assert_eq!(
            parse_reply(&json!({"error": "model not found"}), &ids()),
            None
        );
    }
}
