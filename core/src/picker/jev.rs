//! Jev, TypeSafe's System One model (docs.typesafe.ai): one Choice question over the offered
//! workspaces' identifiers and `none`, answered with a calibrated probability for each option.
//!
//! The state holds named fields (`request`, `workspaces`, `past_choices`); the question refers
//! to them by name. Only folder names leave the machine, never their paths.

use super::{PickInput, StepError, model_id, parse_model_id};
use crate::api_keys::with_typesafe_key;
use crate::http::{HttpClient, HttpRequest};
use crate::util::truncate;
use serde_json::{Map, Value, json};
use std::time::Duration;

pub const ENDPOINT: &str = "https://api.typesafe.ai/v1/systemone";
/// TypeSafe's alias for its latest stable Jev. The thresholds below are not tuned against one
/// version (no labelled data yet): the alias is fine.
pub const MODEL: &str = "jev-latest";
/// Past this, the cascade goes on without Jev.
pub const TIMEOUT: Duration = Duration::from_secs(2);
/// The question's name (never sent to the model, it keys the answer).
pub const QUESTION: &str = "workspace";
/// The option for « none of these ».
pub const NONE: &str = "none";

/// Jev's pick is preselected on its own when the probability of the chosen workspace is at
/// least this. TypeSafe's guidance is to threshold the probability of the option acted on (it
/// is calibrated) and to scale the threshold with the cost of a mistake. A wrong preselection
/// is visible (its chip is highlighted) and cheap to undo, but ↩ launches it at once: 0.8 means
/// a wrong project at most one time in five, well above the even split (about 0.025 among 40
/// workspaces).
pub const MIN_PROBABILITY: f64 = 0.8;
/// …or at least this when the keywords or Apple's model point to the same workspace: two
/// independent signals agreeing (the « accord » rule of docs/verifications.md, question 6).
pub const MIN_PROBABILITY_WITH_AGREEMENT: f64 = 0.5;
/// Below this, a workspace of Jev's ranking is not offered as a chip.
pub const MIN_CHIP_PROBABILITY: f64 = 0.05;

const INSTRUCTIONS: &str = "Which workspace in `workspaces` should the software development request in `request` be launched in? \
Each workspace is a code project, described by its name, client, keywords, description and folder names; \
`workspaces` lists the most recently opened first. \
`past_choices` are earlier requests and the workspace the user chose for each of them.";
const NONE_CRITERION: &str = "None of the workspaces in `workspaces` fits the request.";

#[derive(Debug, Clone, PartialEq)]
pub struct JevAnswer {
    /// The workspace Jev chose; `None` when `none` came first.
    pub choice: Option<i64>,
    /// The probability of the chosen option.
    pub probability: f64,
    /// The workspaces by probability, most likely first, `none` left out.
    pub ranking: Vec<(i64, f64)>,
    /// The model version that answered (« jev-1.14.0 »).
    pub model: String,
}

/// The request body. `now_ms` dates the last openings (« opened 3 days ago »).
pub fn request(input: &PickInput, now_ms: i64) -> Value {
    let workspaces: Vec<Value> = input
        .workspaces
        .iter()
        .map(|w| {
            let mut entry = Map::new();
            entry.insert("id".into(), json!(model_id(w)));
            entry.insert("name".into(), json!(w.name));
            if let Some(client) = &w.client {
                entry.insert("client".into(), json!(client));
            }
            if !w.keywords.is_empty() {
                entry.insert("keywords".into(), json!(w.keywords));
            }
            if let Some(description) = &w.description {
                entry.insert("description".into(), json!(truncate(description, 200)));
            }
            let folders: Vec<String> = w
                .folders
                .iter()
                .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect();
            if !folders.is_empty() {
                entry.insert("folders".into(), json!(folders));
            }
            if let Some(at) = w.last_opened_at {
                entry.insert(
                    "last_opened_days_ago".into(),
                    json!(((now_ms - at).max(0)) / 86_400_000),
                );
            }
            Value::Object(entry)
        })
        .collect();
    let past_choices: Vec<Value> = input
        .examples
        .iter()
        .filter_map(|e| {
            let w = input.workspaces.iter().find(|w| w.id == e.workspace_id)?;
            Some(json!({"request": e.request, "workspace": model_id(w)}))
        })
        .collect();
    let mut criteria = Map::new();
    for w in input.workspaces {
        let label = match &w.client {
            Some(client) => format!("{} (client {client})", w.name),
            None => w.name.clone(),
        };
        criteria.insert(model_id(w), json!(label));
    }
    criteria.insert(NONE.into(), json!(NONE_CRITERION));
    json!({
        "model": MODEL,
        "state": {
            "request": input.text,
            "workspaces": workspaces,
            "past_choices": past_choices,
        },
        "questions": {
            QUESTION: {
                "type": "choice",
                "instructions": INSTRUCTIONS,
                "criteria": criteria,
            },
        },
    })
}

/// Reads the Choice answer. `ids`: the identifiers that were offered.
pub fn parse_reply(reply: &Value, ids: &[String]) -> Result<JevAnswer, StepError> {
    let answer = reply
        .get("answers")
        .and_then(|a| a.get(QUESTION))
        .ok_or(StepError::Unreadable)?;
    let probabilities = answer
        .get("probabilities")
        .and_then(Value::as_object)
        .ok_or(StepError::Unreadable)?;
    let chosen = answer
        .get("choice")
        .and_then(Value::as_str)
        .ok_or(StepError::Unreadable)?;
    let choice = match chosen {
        NONE => None,
        id if ids.iter().any(|known| known == id) => parse_model_id(id),
        _ => return Err(StepError::Unreadable),
    };
    let mut ranking: Vec<(usize, i64, f64)> = ids
        .iter()
        .enumerate()
        .filter_map(|(order, id)| {
            let p = probabilities.get(id)?.as_f64()?;
            Some((order, parse_model_id(id)?, p))
        })
        .collect();
    // Most likely first; on a tie, the most recently opened.
    ranking.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    Ok(JevAnswer {
        choice,
        probability: probabilities
            .get(chosen)
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        ranking: ranking.into_iter().map(|(_, id, p)| (id, p)).collect(),
        model: reply
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or(MODEL)
            .to_string(),
    })
}

/// Asks Jev with the user's TypeSafe key, within [`TIMEOUT`].
pub fn ask(
    http: &dyn HttpClient,
    key: &str,
    input: &PickInput,
    now_ms: i64,
) -> Result<JevAnswer, StepError> {
    let reply = post(http, key, request(input, now_ms))?;
    parse_reply(&reply, &input.ids())
}

/// Sends a System One request (`body`) with the user's TypeSafe key, within [`TIMEOUT`]; the
/// reply's body when TypeSafe answered 2xx. Shared with `reply_suggestion`.
pub fn post(http: &dyn HttpClient, key: &str, body: Value) -> Result<Value, StepError> {
    let request = with_typesafe_key(HttpRequest::post(ENDPOINT, body, TIMEOUT), key);
    let reply = http.send(&request).map_err(|error| {
        eprintln!("mirador: jev: {error:?}");
        StepError::from_http(&error)
    })?;
    if !(200..300).contains(&reply.status) {
        eprintln!("mirador: jev: status {}", reply.status);
        return Err(StepError::from_status(reply.status));
    }
    Ok(reply.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Method;
    use crate::http::testing::FakeHttp;
    use crate::picker::Example;
    use crate::picker::tests::{ids, registry};

    const DAY: i64 = 86_400_000;

    /// Jev's reply, shaped like the documented Choice response.
    fn reply(choice: &str, probabilities: &[(&str, f64)]) -> Value {
        let p: Map<String, Value> = probabilities
            .iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect();
        json!({
            "model": "jev-1.14.0",
            "answers": {
                "workspace": {
                    "type": "choice",
                    "choice": choice,
                    "confidence": 0.7,
                    "probabilities": p,
                }
            },
            "usage": {"input_tokens": 640, "output_tokens": 12},
        })
    }

    #[test]
    fn the_request_is_one_choice_over_the_workspaces_and_none() {
        let mut workspaces = registry();
        workspaces[0].last_opened_at = Some(10 * DAY - 1);
        workspaces[1].folders = vec!["/Users/someone/Code/pointage-api".into()];
        let examples = vec![
            Example {
                request: "Ajoute un créneau".into(),
                workspace_id: 2,
            },
            Example {
                request: "Ailleurs".into(),
                workspace_id: 99,
            },
        ];
        let input = PickInput {
            text: "Corrige l'export des temps",
            workspaces: &workspaces,
            examples: &examples,
        };
        let body = request(&input, 12 * DAY);
        assert_eq!(body["model"], "jev-latest");
        assert_eq!(body["state"]["request"], "Corrige l'export des temps");
        let first = &body["state"]["workspaces"][0];
        assert_eq!(first["id"], "w1");
        assert_eq!(first["name"], "Jalon — Portail");
        assert_eq!(first["client"], "Atelier Nord");
        assert_eq!(first["keywords"], json!(["portail", "oidc", "sso"]));
        assert_eq!(first["last_opened_days_ago"], 2);
        assert_eq!(
            body["state"]["workspaces"][1]["folders"],
            json!(["pointage-api"]),
            "folder names, never their paths"
        );
        assert!(
            body["state"]["workspaces"][1]
                .get("last_opened_days_ago")
                .is_none()
        );
        assert_eq!(
            body["state"]["past_choices"],
            json!([{"request": "Ajoute un créneau", "workspace": "w2"}]),
            "a correction to a workspace not offered is left out"
        );
        let question = &body["questions"]["workspace"];
        assert_eq!(question["type"], "choice");
        assert!(
            question["instructions"]
                .as_str()
                .unwrap()
                .contains("`request`")
        );
        let criteria = question["criteria"].as_object().unwrap();
        assert_eq!(
            criteria.keys().collect::<Vec<_>>(),
            ["w1", "w2", "w3", "none"]
        );
        assert_eq!(criteria["w2"], "pointage (client Atelier Nord)");
        assert!(!body.to_string().contains("/Users/"));
    }

    #[test]
    fn reads_the_choice_and_its_probabilities() {
        let answer = parse_reply(
            &reply(
                "w2",
                &[("w1", 0.1), ("w2", 0.85), ("w3", 0.03), ("none", 0.02)],
            ),
            &ids(),
        )
        .unwrap();
        assert_eq!(answer.choice, Some(2));
        assert_eq!(answer.probability, 0.85);
        assert_eq!(answer.ranking, vec![(2, 0.85), (1, 0.1), (3, 0.03)]);
        assert_eq!(answer.model, "jev-1.14.0");

        let none = parse_reply(
            &reply(
                "none",
                &[("w1", 0.2), ("w2", 0.1), ("w3", 0.1), ("none", 0.6)],
            ),
            &ids(),
        )
        .unwrap();
        assert_eq!(none.choice, None);
        assert_eq!(none.probability, 0.6);
        assert_eq!(none.ranking[0], (1, 0.2));

        assert_eq!(
            parse_reply(&reply("w9", &[("w9", 1.0)]), &ids()),
            Err(StepError::Unreadable)
        );
        assert_eq!(
            parse_reply(&json!({"detail": "x"}), &ids()),
            Err(StepError::Unreadable)
        );
    }

    #[test]
    fn asks_with_the_key_as_a_bearer_token() {
        let http = FakeHttp::default();
        http.reply(
            "/v1/systemone",
            200,
            reply("w3", &[("w3", 0.9), ("none", 0.1)]),
        );
        let workspaces = registry();
        let input = PickInput {
            text: "La borne redémarre",
            workspaces: &workspaces,
            examples: &[],
        };
        let answer = ask(&http, "ts-test", &input, 0).unwrap();
        assert_eq!(answer.choice, Some(3));
        let sent = &http.sent()[0];
        assert_eq!(sent.method, Method::Post);
        assert_eq!(sent.url, "https://api.typesafe.ai/v1/systemone");
        assert_eq!(sent.header_value("authorization"), Some("Bearer ts-test"));
        assert_eq!(sent.timeout, Duration::from_secs(2));

        http.reply("/v1/systemone", 401, json!({"detail": "Invalid API key"}));
        assert_eq!(ask(&http, "bad", &input, 0), Err(StepError::KeyRefused));
        http.reply(
            "/v1/systemone",
            422,
            json!({"detail": [{"loc": ["body"], "msg": "x", "type": "missing"}]}),
        );
        assert_eq!(ask(&http, "k", &input, 0), Err(StepError::Rejected(422)));
        http.reply("/v1/systemone", 429, json!({}));
        assert_eq!(ask(&http, "k", &input, 0), Err(StepError::Busy));
    }

    /// A real call: `TYPESAFE_API_KEY=… cargo test -p mirador-core -- --ignored live_jev`. The
    /// key is never printed.
    #[test]
    #[ignore]
    fn live_jev_picks_a_workspace() {
        let Ok(key) = std::env::var("TYPESAFE_API_KEY") else {
            eprintln!("TYPESAFE_API_KEY not set: skipped");
            return;
        };
        let http = crate::http::UreqClient::default();
        let workspaces = registry();
        let input = PickInput {
            text: "La borne de la mairie ne sort plus de veille",
            workspaces: &workspaces,
            examples: &[],
        };
        let started = std::time::Instant::now();
        let answer = ask(&http, &key, &input, crate::util::now_ms());
        eprintln!("jev: {answer:?} in {:?}", started.elapsed());
        assert_eq!(answer.unwrap().choice, Some(3));
    }
}
