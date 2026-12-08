//! ElevenLabs Scribe: the recording sent as a WAV file in a multipart form to the batch
//! speech-to-text endpoint, the text read back. The key goes in `xi-api-key`.
//!
//! Docs (December 2026): <https://elevenlabs.io/docs/api-reference/speech-to-text/convert>.

use super::DictationError;
use crate::api_keys::Provider;
use crate::http::{HttpReply, HttpRequest};
use serde_json::Value;
use std::time::Duration;

pub const URL: &str = "https://api.elevenlabs.io/v1/speech-to-text";
/// Checking a key: the list of models, nothing spent.
pub const MODELS_URL: &str = "https://api.elevenlabs.io/v1/models";
/// The newest batch model, the most accurate on recorded audio.
pub const MODEL: &str = "scribe_v3";
/// A few minutes of speech come back in a few seconds; past this, the dictation fails.
pub const TIMEOUT: Duration = Duration::from_secs(45);

/// The key's header.
pub fn with_key(request: HttpRequest, key: &str) -> HttpRequest {
    request.header("xi-api-key", key)
}

/// A key check: the models, with `key`.
pub fn key_check_request(key: &str, timeout: Duration) -> HttpRequest {
    with_key(HttpRequest::get(MODELS_URL, timeout), key)
}

/// A restricted key without the permission an endpoint needs: ElevenLabs answers 401 with
/// `{"detail": {"status": "missing_permissions", …}}`. The key itself is valid.
pub fn missing_permission(body: &Value) -> bool {
    detail_status(body) == Some("missing_permissions")
}

/// The account's credit is spent (`quota_exceeded`).
pub fn quota_exceeded(body: &Value) -> bool {
    detail_status(body) == Some("quota_exceeded")
}

fn detail_status(body: &Value) -> Option<&str> {
    body.get("detail")?.get("status")?.as_str()
}

/// The form's fields, in order: the model, the language, no audio events (« (rires) ») in a
/// dictation. The file comes last.
pub fn fields(language: &str) -> Vec<(&'static str, String)> {
    vec![
        ("model_id", MODEL.to_string()),
        ("language_code", language.to_string()),
        ("tag_audio_events", "false".to_string()),
    ]
}

/// A multipart form: each field, then the file, each part opened by `--boundary`.
pub fn multipart(boundary: &str, fields: &[(&str, String)], wav: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(wav.len() + 512);
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"dictee.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// A boundary no recording holds by chance: fixed letters, then the time in nanoseconds.
pub fn boundary() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("mirador-dictee-{nanos:x}")
}

/// The request for one recording (`wav`), in `language` (ISO 639-1, « fr »), with `key`.
pub fn request(wav: &[u8], language: &str, key: &str, boundary: &str) -> HttpRequest {
    let body = multipart(boundary, &fields(language), wav);
    with_key(
        HttpRequest::post_bytes(
            URL,
            &format!("multipart/form-data; boundary={boundary}"),
            body,
            TIMEOUT,
        ),
        key,
    )
}

/// The text of a reply (`text`), or why there is none.
pub fn parse(reply: &HttpReply) -> Result<String, DictationError> {
    const PROVIDER: Provider = Provider::ElevenLabs;
    if !(200..300).contains(&reply.status) {
        if reply.status == 401 && missing_permission(&reply.body) {
            return Err(DictationError::MissingPermission(PROVIDER));
        }
        if quota_exceeded(&reply.body) {
            return Err(DictationError::QuotaExceeded(PROVIDER));
        }
        return Err(DictationError::from_status(PROVIDER, reply.status));
    }
    reply
        .body
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or(DictationError::Unreadable(PROVIDER))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Method;
    use serde_json::json;

    /// The form's parts, as `(headers, content)`.
    fn parts(body: &[u8], boundary: &str) -> Vec<(String, Vec<u8>)> {
        let marker = format!("--{boundary}");
        let text = body;
        let mut out = Vec::new();
        let mut starts = Vec::new();
        let mut i = 0;
        while i + marker.len() <= text.len() {
            if &text[i..i + marker.len()] == marker.as_bytes() {
                starts.push(i);
                i += marker.len();
            } else {
                i += 1;
            }
        }
        for pair in starts.windows(2) {
            let part = &text[pair[0] + marker.len() + 2..pair[1] - 2];
            let split = part.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            out.push((
                String::from_utf8_lossy(&part[..split]).to_string(),
                part[split + 4..].to_vec(),
            ));
        }
        out
    }

    #[test]
    fn sends_the_recording_as_a_multipart_form() {
        let wav = super::super::audio::wav(&[1, 0, 2, 0]);
        let request = request(&wav, "fr", "el-test", "b0undary");
        assert_eq!(request.method, Method::Post);
        assert_eq!(request.url, "https://api.elevenlabs.io/v1/speech-to-text");
        assert_eq!(request.header_value("xi-api-key"), Some("el-test"));
        assert_eq!(request.timeout, TIMEOUT);
        assert_eq!(request.body, None);
        let raw = request.raw_body.as_ref().unwrap();
        assert_eq!(raw.content_type, "multipart/form-data; boundary=b0undary");
        assert!(raw.bytes.ends_with(b"\r\n--b0undary--\r\n"));
        let parts = parts(&raw.bytes, "b0undary");
        assert_eq!(parts.len(), 4);
        assert_eq!(
            parts[0],
            (
                "Content-Disposition: form-data; name=\"model_id\"".to_string(),
                b"scribe_v3".to_vec()
            )
        );
        assert_eq!(parts[1].1, b"fr");
        assert!(parts[1].0.contains("name=\"language_code\""));
        assert_eq!(parts[2].1, b"false");
        assert!(parts[2].0.contains("name=\"tag_audio_events\""));
        assert!(
            parts[3]
                .0
                .contains("name=\"file\"; filename=\"dictee.wav\"")
        );
        assert!(parts[3].0.contains("Content-Type: audio/wav"));
        assert_eq!(parts[3].1, wav);
    }

    #[test]
    fn boundaries_differ() {
        assert!(boundary().starts_with("mirador-dictee-"));
    }

    #[test]
    fn reads_the_text_and_the_errors() {
        let ok = HttpReply {
            status: 200,
            body: json!({
                "language_code": "fra",
                "language_probability": 0.98,
                "text": "La fonction parse_settings dans le cœur Rust.",
                "words": [{"text": "La", "type": "word", "start": 0.0, "end": 0.2, "logprob": -0.1}],
            }),
        };
        assert_eq!(
            parse(&ok),
            Ok("La fonction parse_settings dans le cœur Rust.".into())
        );
        let reply = |status, body| HttpReply { status, body };
        assert_eq!(
            parse(&reply(
                401,
                json!({"detail": {"status": "invalid_api_key", "message": "Invalid API key"}})
            )),
            Err(DictationError::KeyRefused(Provider::ElevenLabs))
        );
        assert_eq!(
            parse(&reply(
                401,
                json!({"detail": {"status": "missing_permissions", "message": "The API key you used is missing the permission speech_to_text to execute this operation."}})
            )),
            Err(DictationError::MissingPermission(Provider::ElevenLabs))
        );
        assert_eq!(
            parse(&reply(
                401,
                json!({"detail": {"status": "quota_exceeded", "message": "…"}})
            )),
            Err(DictationError::QuotaExceeded(Provider::ElevenLabs))
        );
        assert_eq!(
            parse(&reply(
                422,
                json!({"detail": [{"loc": ["body", "file"], "msg": "field required", "type": "value_error.missing"}]})
            )),
            Err(DictationError::Failed(Provider::ElevenLabs, 422))
        );
        assert_eq!(
            parse(&reply(429, json!({}))),
            Err(DictationError::Busy(Provider::ElevenLabs))
        );
        assert_eq!(
            parse(&reply(200, json!({"transcripts": []}))),
            Err(DictationError::Unreadable(Provider::ElevenLabs))
        );
    }
}
