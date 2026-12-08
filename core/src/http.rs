//! HTTPS to the providers of the project picker, of the dictation and of the API keys
//! (TypeSafe, Anthropic, ElevenLabs, Wispr Flow), behind [`HttpClient`] so tests answer with
//! JSON fixtures and never touch the network.
//!
//! Requests carry keys in their headers: never print a request, only its URL.

use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// `Debug` shows header names, never their values (they hold keys).
#[derive(Clone, PartialEq)]
pub struct HttpRequest {
    pub method: Method,
    pub url: String,
    /// Holds the key: never logged.
    pub headers: Vec<(String, String)>,
    /// Sent as JSON (POST).
    pub body: Option<Value>,
    /// Sent as is (POST), instead of `body`: a multipart form with a recording.
    pub raw_body: Option<RawBody>,
    /// The whole request, connection included.
    pub timeout: Duration,
}

/// A body that is not JSON, with its content type. `Debug` shows its size, not its bytes (a
/// recording of the user's voice).
#[derive(Clone, PartialEq)]
pub struct RawBody {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for RawBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawBody")
            .field("content_type", &self.content_type)
            .field("len", &self.bytes.len())
            .finish()
    }
}

impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field(
                "headers",
                &self.headers.iter().map(|(n, _)| n).collect::<Vec<_>>(),
            )
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl HttpRequest {
    pub fn get(url: &str, timeout: Duration) -> Self {
        Self {
            method: Method::Get,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            raw_body: None,
            timeout,
        }
    }

    pub fn post(url: &str, body: Value, timeout: Duration) -> Self {
        Self {
            method: Method::Post,
            url: url.into(),
            headers: Vec::new(),
            body: Some(body),
            raw_body: None,
            timeout,
        }
    }

    /// A POST whose body is `bytes`, of type `content_type` (a multipart form).
    pub fn post_bytes(url: &str, content_type: &str, bytes: Vec<u8>, timeout: Duration) -> Self {
        Self {
            method: Method::Post,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            raw_body: Some(RawBody {
                content_type: content_type.into(),
                bytes,
            }),
            timeout,
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// A header's value (tests).
    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// The status and the JSON body, whatever the status (providers explain their errors in the
/// body). A body that is not JSON reads as `null`.
#[derive(Debug, Clone, PartialEq)]
pub struct HttpReply {
    pub status: u16,
    pub body: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// No complete answer within the request's timeout.
    Timeout,
    /// No connection, DNS, TLS…
    Network(String),
}

pub trait HttpClient: Send + Sync {
    fn send(&self, request: &HttpRequest) -> Result<HttpReply, HttpError>;
}

/// The real client: HTTPS with rustls and Mozilla's roots, one agent (connections are reused
/// from one request to the next: the picker has two seconds for Jev).
pub struct UreqClient {
    agent: ureq::Agent,
}

impl Default for UreqClient {
    fn default() -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into(),
        }
    }
}

impl HttpClient for UreqClient {
    fn send(&self, request: &HttpRequest) -> Result<HttpReply, HttpError> {
        let result = match request.method {
            Method::Get => {
                let mut builder = self
                    .agent
                    .get(&request.url)
                    .config()
                    .timeout_global(Some(request.timeout))
                    .build();
                for (name, value) in &request.headers {
                    builder = builder.header(name.as_str(), value.as_str());
                }
                builder.call()
            }
            Method::Post => {
                let mut builder = self
                    .agent
                    .post(&request.url)
                    .config()
                    .timeout_global(Some(request.timeout))
                    .build();
                for (name, value) in &request.headers {
                    builder = builder.header(name.as_str(), value.as_str());
                }
                match &request.raw_body {
                    Some(raw) => builder
                        .header("Content-Type", raw.content_type.as_str())
                        .send(raw.bytes.as_slice()),
                    None => builder.send_json(request.body.clone().unwrap_or(Value::Null)),
                }
            }
        };
        match result {
            Ok(mut response) => {
                let status = response.status().as_u16();
                let body = response
                    .body_mut()
                    .read_json::<Value>()
                    .unwrap_or(Value::Null);
                Ok(HttpReply { status, body })
            }
            Err(ureq::Error::Timeout(_)) => Err(HttpError::Timeout),
            Err(error) => Err(HttpError::Network(error.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_never_prints_its_key() {
        let request = HttpRequest::get("https://example.test/v1/models", Duration::from_secs(1))
            .header("x-api-key", "sk-ant-secret");
        let printed = format!("{request:?}");
        assert!(printed.contains("x-api-key"));
        assert!(!printed.contains("sk-ant-secret"));
    }

    #[test]
    fn a_raw_body_prints_its_size_not_its_bytes() {
        let request = HttpRequest::post_bytes(
            "https://example.test/v1/speech-to-text",
            "multipart/form-data; boundary=x",
            b"secret words".to_vec(),
            Duration::from_secs(1),
        );
        assert_eq!(request.body, None);
        let raw = format!("{:?}", request.raw_body.as_ref().unwrap());
        assert!(raw.contains("len: 12"));
        assert!(!raw.contains("secret"));
    }
}

/// A client that answers from fixtures and remembers what it was sent (tests).
#[cfg(test)]
pub mod testing {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct FakeHttp {
        /// (part of the URL, answer), used once each, in order.
        replies: Mutex<Vec<(String, Result<HttpReply, HttpError>)>>,
        sent: Mutex<Vec<HttpRequest>>,
    }

    impl FakeHttp {
        pub fn reply(&self, url_part: &str, status: u16, body: Value) {
            self.replies
                .lock()
                .unwrap()
                .push((url_part.into(), Ok(HttpReply { status, body })));
        }

        pub fn fail(&self, url_part: &str, error: HttpError) {
            self.replies
                .lock()
                .unwrap()
                .push((url_part.into(), Err(error)));
        }

        pub fn sent(&self) -> Vec<HttpRequest> {
            self.sent.lock().unwrap().clone()
        }
    }

    impl HttpClient for FakeHttp {
        fn send(&self, request: &HttpRequest) -> Result<HttpReply, HttpError> {
            self.sent.lock().unwrap().push(request.clone());
            let mut replies = self.replies.lock().unwrap();
            match replies
                .iter()
                .position(|(part, _)| request.url.contains(part.as_str()))
            {
                Some(index) => replies.remove(index).1,
                None => Err(HttpError::Network(format!(
                    "no fixture for {}",
                    request.url
                ))),
            }
        }
    }
}
