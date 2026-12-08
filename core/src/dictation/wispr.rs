//! Wispr Flow: the recording as a base64 WAV (16 kHz, 16-bit, mono) in a JSON body, the text
//! read back. The organisation's key as a bearer token; Wispr hands keys out on request
//! (enterprise access), there is no self-service page.
//!
//! Docs (December 2026, schema 2.0): <https://api-docs.wisprflow.ai/rest_api_transcribe.md>.

use super::DictationError;
use crate::api_keys::Provider;
use crate::http::{HttpReply, HttpRequest};
use base64::Engine as _;
use serde_json::{Value, json};
use std::time::Duration;

pub const URL: &str = "https://platform-api.wisprflow.ai/api/v1/dash/api";
/// The documentation, which says how to get access: Wispr has no page that creates a key.
pub const DOCS_URL: &str = "https://api-docs.wisprflow.ai";
/// A few minutes of speech come back in a few seconds; past this, the dictation fails.
pub const TIMEOUT: Duration = Duration::from_secs(45);
/// Words other than the user's language: English, for the technical terms.
const SECOND_LANGUAGE: &str = "en";

/// The key as a bearer token.
pub fn with_key(request: HttpRequest, key: &str) -> HttpRequest {
    request.header("Authorization", &format!("Bearer {key}"))
}

/// The languages Wispr may hear: the user's, then English (no duplicate).
pub fn languages(language: &str) -> Vec<String> {
    let mut list = vec![language.to_string()];
    if language != SECOND_LANGUAGE {
        list.push(SECOND_LANGUAGE.to_string());
    }
    list
}

/// The body: the recording, the languages, and the context of a message to an AI assistant
/// (formatting for a prompt). Nothing else of the user's leaves: no text around the caret,
/// no dictionary, no name.
pub fn body(wav: &[u8], language: &str) -> Value {
    json!({
        "audio": base64::engine::general_purpose::STANDARD.encode(wav),
        "language": languages(language),
        "context": {
            "app": {"type": "ai"},
            "dictionary_context": [],
            "textbox_contents": {"before_text": "", "selected_text": "", "after_text": ""},
        },
    })
}

pub fn request(wav: &[u8], language: &str, key: &str) -> HttpRequest {
    with_key(HttpRequest::post(URL, body(wav, language), TIMEOUT), key)
}

/// Wispr has no endpoint to check a key: the transcription endpoint gets a third of a second
/// of silence (nothing to bill but the call). It reads the audio before the key (an empty one
/// gives 400 whatever the key, tried on 8 December 2026), so the clip must be a real WAV.
pub fn key_check_request(key: &str, timeout: Duration) -> HttpRequest {
    let silence = vec![0u8; (super::audio::SAMPLE_RATE as usize / 3) * 2];
    let mut body = body(&super::audio::wav(&silence), SECOND_LANGUAGE);
    body["language"] = json!([SECOND_LANGUAGE]);
    with_key(HttpRequest::post(URL, body, timeout), key)
}

/// The key passed the check: the clip was transcribed (2xx), or refused for itself (400, 422:
/// a valid WAV is refused only once the key is accepted).
pub fn key_check_passed(status: u16) -> bool {
    (200..300).contains(&status) || status == 400 || status == 422
}

/// The text of a reply (`text`), or why there is none.
pub fn parse(reply: &HttpReply) -> Result<String, DictationError> {
    const PROVIDER: Provider = Provider::WisprFlow;
    if !(200..300).contains(&reply.status) {
        if reply.status == 413 {
            return Err(DictationError::TooLong);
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

    #[test]
    fn sends_the_recording_in_base64_with_the_languages() {
        let wav = super::super::audio::wav(&[1, 0, 2, 0]);
        let request = request(&wav, "fr", "fl-test");
        assert_eq!(request.method, Method::Post);
        assert_eq!(
            request.url,
            "https://platform-api.wisprflow.ai/api/v1/dash/api"
        );
        assert_eq!(
            request.header_value("authorization"),
            Some("Bearer fl-test")
        );
        assert_eq!(request.timeout, TIMEOUT);
        let body = request.body.as_ref().unwrap();
        let audio = base64::engine::general_purpose::STANDARD
            .decode(body["audio"].as_str().unwrap())
            .unwrap();
        assert_eq!(audio, wav);
        assert_eq!(body["language"], json!(["fr", "en"]));
        assert_eq!(body["context"]["app"], json!({"type": "ai"}));
        assert_eq!(body["context"]["dictionary_context"], json!([]));
        assert_eq!(
            body["context"]["textbox_contents"],
            json!({"before_text": "", "selected_text": "", "after_text": ""})
        );
        assert_eq!(languages("en"), ["en"]);
    }

    #[test]
    fn reads_the_text_and_the_errors() {
        let reply = |status, body| HttpReply { status, body };
        assert_eq!(
            parse(&reply(
                200,
                json!({
                    "id": "550e8400-e29b-41d4-a716-446655440000",
                    "text": "Lance cargo test dans le cœur.",
                    "detected_language": "fr",
                    "total_time": 432,
                    "generated_tokens": 9,
                })
            )),
            Ok("Lance cargo test dans le cœur.".into())
        );
        assert_eq!(
            parse(&reply(
                401,
                json!({"detail": "Invalid token, token not found in database"})
            )),
            Err(DictationError::KeyRefused(Provider::WisprFlow))
        );
        assert_eq!(
            parse(&reply(
                413,
                json!({"detail": "Audio file size exceeds 25MB limit"})
            )),
            Err(DictationError::TooLong)
        );
        assert_eq!(
            parse(&reply(500, json!({"detail": "Error running inference"}))),
            Err(DictationError::Failed(Provider::WisprFlow, 500))
        );
        assert_eq!(
            parse(&reply(200, json!({"id": "x"}))),
            Err(DictationError::Unreadable(Provider::WisprFlow))
        );
    }

    #[test]
    fn a_key_is_checked_with_a_short_silence() {
        let request = key_check_request("fl-x", Duration::from_secs(3));
        assert_eq!(request.method, Method::Post);
        let body = request.body.as_ref().unwrap();
        let audio = base64::engine::general_purpose::STANDARD
            .decode(body["audio"].as_str().unwrap())
            .unwrap();
        assert_eq!(&audio[..4], b"RIFF");
        assert_eq!(audio.len(), 44 + 5333 * 2);
        assert_eq!(body["language"], json!(["en"]));
        assert!(key_check_passed(400));
        assert!(key_check_passed(200));
        assert!(!key_check_passed(401));
        assert!(!key_check_passed(500));
    }
}
