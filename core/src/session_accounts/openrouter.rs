//! OpenRouter's models: its public list (no key, nothing about the user in the request), and
//! those the user keeps for their sessions. One key runs them all, OpenAI's, Mistral's and xAI's
//! included, which Claude Code cannot reach otherwise.

use crate::http::{HttpClient, HttpError, HttpRequest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

pub const MODELS_URL: &str = "https://openrouter.ai/api/v1/models";
const TIMEOUT: Duration = Duration::from_secs(15);
/// The most the settings keep.
pub const MAX_PICKED: usize = 12;

/// A model the user picked, as the settings keep it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenRouterModel {
    /// `mistralai/mistral-large-4-0`.
    pub id: String,
    /// « Mistral Large 4 ».
    pub name: String,
    /// Its window, in tokens.
    pub context: u64,
}

impl OpenRouterModel {
    /// An id is the maker, `/`, the model: it goes on a command line, nothing else gets through.
    pub fn is_valid(&self) -> bool {
        let part = |text: &str| {
            text.starts_with(|c: char| c.is_ascii_alphanumeric())
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._:".contains(&b))
        };
        self.id.len() <= 120
            && self
                .id
                .split_once('/')
                .is_some_and(|(maker, model)| part(maker) && part(model))
            && !self.name.trim().is_empty()
            && self.context > 0
    }
}

/// A model of the list to pick from.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedModel {
    pub model: OpenRouterModel,
    /// « OpenAI ».
    pub maker: String,
    /// US dollars per million tokens, when the list gives them.
    pub input_price: Option<f64>,
    pub output_price: Option<f64>,
}

impl ListedModel {
    /// « 2 $ / 10 $ »: a million tokens sent, then produced. Empty when unknown.
    pub fn price_label(&self) -> String {
        let amount = |price: f64| {
            let text = if price >= 10.0 {
                format!("{price:.0}")
            } else {
                format!("{price:.2}")
            };
            let text = match text.contains('.') {
                true => text.trim_end_matches('0').trim_end_matches('.').to_string(),
                false => text,
            };
            match crate::i18n::current() {
                crate::i18n::Language::En => format!("${text}"),
                _ => format!("{}\u{a0}$", text.replace('.', ",")),
            }
        };
        match (self.input_price, self.output_price) {
            (Some(input), Some(output)) => format!("{} / {}", amount(input), amount(output)),
            _ => String::new(),
        }
    }
}

/// The models that can call tools, which Claude Code cannot do without: by maker, then the
/// latest first. Waits on the network. Errors are sentences.
pub fn list(http: &dyn HttpClient) -> Result<Vec<ListedModel>, String> {
    let reply = http
        .send(&HttpRequest::get(MODELS_URL, TIMEOUT))
        .map_err(|error| match error {
            HttpError::Timeout | HttpError::Network(_) => {
                tr!("OpenRouter injoignable.").to_string()
            }
        })?;
    let listed = parse(&reply.body);
    if !(200..300).contains(&reply.status) || listed.is_empty() {
        return Err(tr!(
            "OpenRouter ne donne pas sa liste de modèles (erreur {0}).",
            reply.status
        ));
    }
    Ok(listed)
}

fn parse(body: &Value) -> Vec<ListedModel> {
    let mut found: Vec<(i64, ListedModel)> = body["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| Some((entry["created"].as_i64().unwrap_or(0), listed(entry)?)))
        .collect();
    found.sort_by(|(a_date, a), (b_date, b)| {
        let maker = |m: &ListedModel| m.maker.to_lowercase();
        maker(a)
            .cmp(&maker(b))
            .then(b_date.cmp(a_date))
            .then_with(|| a.model.id.cmp(&b.model.id))
    });
    found.into_iter().map(|(_, model)| model).collect()
}

fn listed(entry: &Value) -> Option<ListedModel> {
    let id = entry["id"].as_str()?;
    // `:batch` answers later, not in a conversation.
    if id.ends_with(":batch") {
        return None;
    }
    let tools = entry["supported_parameters"]
        .as_array()?
        .iter()
        .any(|p| p == "tools");
    if !tools {
        return None;
    }
    // « OpenAI: GPT-6.3 Astra ».
    let full = entry["name"].as_str().unwrap_or(id);
    let (maker, name) = full
        .split_once(": ")
        .unwrap_or((id.split('/').next().unwrap_or(id), full));
    let model = OpenRouterModel {
        id: id.to_string(),
        name: name.trim().to_string(),
        context: entry["context_length"].as_u64()?,
    };
    let price = |kind: &str| {
        let per_token: f64 = entry["pricing"][kind].as_str()?.parse().ok()?;
        (per_token >= 0.0).then_some(per_token * 1_000_000.0)
    };
    model.is_valid().then(|| ListedModel {
        maker: maker.trim().to_string(),
        input_price: price("prompt"),
        output_price: price("completion"),
        model,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::testing::FakeHttp;
    use serde_json::json;

    fn entry(id: &str, name: &str, created: i64, tools: bool) -> Value {
        json!({
            "id": id, "name": name, "created": created, "context_length": 262_144,
            "supported_parameters": if tools { json!(["tools", "max_tokens"]) } else { json!([]) },
            "pricing": {"prompt": "0.000002", "completion": "0.00001"},
        })
    }

    #[test]
    fn lists_what_claude_code_can_use_by_maker_the_latest_first() {
        let http = FakeHttp::default();
        http.reply(
            "openrouter.ai/api/v1/models",
            200,
            json!({"data": [
                entry("x-ai/grok-4.7", "xAI: Grok 4.7", 5, true),
                entry("openai/old", "OpenAI: Old", 1, true),
                entry("openai/new", "OpenAI: New", 9, true),
                entry("openai/new:batch", "OpenAI: New (batch)", 9, true),
                entry("openai/draws", "OpenAI: Draws", 9, false),
                entry("--model evil", "Evil: Evil", 9, true),
            ]}),
        );
        let found = list(&http).unwrap();
        let ids: Vec<&str> = found.iter().map(|m| m.model.id.as_str()).collect();
        assert_eq!(ids, ["openai/new", "openai/old", "x-ai/grok-4.7"]);
        assert_eq!(found[2].maker, "xAI");
        assert_eq!(found[2].model.name, "Grok 4.7");
        assert_eq!(found[2].input_price, Some(2.0));
        assert_eq!(found[2].output_price, Some(10.0));
        assert_eq!(found[2].price_label(), "2\u{a0}$ / 10\u{a0}$");
        assert!(http.sent()[0].headers.is_empty(), "nothing about the user");
        http.reply("openrouter.ai/api/v1/models", 503, json!(null));
        assert!(list(&http).unwrap_err().contains("503"));
    }

    /// The real list: `cargo test -p mirador-core -- --ignored live_openrouter`.
    #[test]
    #[ignore]
    fn live_openrouter_lists_openai_mistral_and_xai() {
        let found = list(&crate::http::UreqClient::default()).unwrap();
        for maker in ["openai/", "mistralai/", "x-ai/"] {
            let first = found.iter().find(|m| m.model.id.starts_with(maker));
            println!("{first:?}");
            assert!(first.is_some(), "{maker}");
        }
    }
}
