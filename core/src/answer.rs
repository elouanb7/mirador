//! The user's answer to a request, and the JSON `mirador-hook` prints for Claude Code.
//!
//! Formats checked against Claude Code 2.1.333 (docs/verifications.md, questions 2 and 3).
//! Mirador never builds an answer on its own: one of these values only exists after a click.

use crate::hook_event::{ASK_USER_QUESTION, EXIT_PLAN_MODE, PERMISSION_REQUEST};
use crate::model::{Request, RequestKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What Claude reads, and Claude Code shows, after « Refuser » without a message: in Mirador's
/// language, the user's.
pub fn default_deny_message() -> &'static str {
    tr!("Refusé depuis Mirador.")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Answer {
    Allow,
    /// Allow and add the rule Claude Code suggested (index in `permission_suggestions`).
    AllowAlways {
        suggestion: usize,
    },
    Deny {
        message: Option<String>,
    },
    /// Answers to `AskUserQuestion`: question text → chosen label (labels joined by ", " when
    /// several are chosen), or free text.
    Answers {
        answers: BTreeMap<String, String>,
    },
    /// No decision: the request goes back to the editor.
    Release,
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum AnswerError {
    #[error("{}", tr!("Cette demande est une question : elle attend un choix."))]
    NeedsAnswers,
    #[error("{}", tr!("Cette demande n'est pas une question."))]
    NotAQuestion,
    #[error("{}", tr!("Claude Code ne propose pas de règle n° {0} pour cette demande.", .0))]
    NoSuchSuggestion(usize),
    #[error("{}", tr!("Question inconnue : « {0} ».", .0))]
    UnknownQuestion(String),
    #[error("{}", tr!("Il manque la réponse à « {0} ».", .0))]
    MissingAnswer(String),
    #[error(
        "{}",
        tr!("Mirador ne peut pas répondre à cette demande : elle se traite dans l'éditeur.")
    )]
    NotAnswerable,
}

/// One question of an `AskUserQuestion` call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub question: String,
    pub header: Option<String>,
    pub options: Vec<QuestionOption>,
    pub multi_select: bool,
}

/// One possible answer: its label (what gets sent back), the sentence that explains it, and an
/// optional preview (an ASCII mockup, a code snippet…) meant for a monospaced box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionOption {
    pub label: String,
    pub description: Option<String>,
    pub preview: Option<String>,
}

impl Question {
    /// The labels of the options, in their order.
    pub fn labels(&self) -> Vec<String> {
        self.options.iter().map(|o| o.label.clone()).collect()
    }

    /// The preview of the option answered, when the answer is a single option that has one.
    fn preview_of(&self, answer: &str) -> Option<&str> {
        self.options
            .iter()
            .find(|o| o.label == answer)
            .and_then(|o| o.preview.as_deref())
    }
}

/// Reads the questions out of an `AskUserQuestion` tool input.
pub fn questions(tool_input: &Value) -> Vec<Question> {
    let Some(items) = tool_input.get("questions").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|q| {
            let question = q.get("question")?.as_str()?.to_string();
            let options = q
                .get("options")
                .and_then(Value::as_array)
                .map(|opts| opts.iter().filter_map(option).collect())
                .unwrap_or_default();
            Some(Question {
                question,
                header: q.get("header").and_then(Value::as_str).map(str::to_string),
                options,
                multi_select: q
                    .get("multiSelect")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect()
}

fn option(value: &Value) -> Option<QuestionOption> {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty())
            .map(str::to_string)
    };
    Some(QuestionOption {
        label: value.get("label")?.as_str()?.to_string(),
        description: text("description"),
        preview: text("preview"),
    })
}

/// What `mirador-hook` prints on stdout for this answer, or `None` to leave the request to the
/// editor (the hook then exits without output).
pub fn render(request: &Request, answer: &Answer) -> Result<Option<Value>, AnswerError> {
    if request.kind == RequestKind::Notice {
        return match answer {
            Answer::Release => Ok(None),
            _ => Err(AnswerError::NotAnswerable),
        };
    }
    let is_question = request.kind == RequestKind::Question;
    let decision = match answer {
        Answer::Release => return Ok(None),
        Answer::Allow | Answer::AllowAlways { .. } if is_question => {
            return Err(AnswerError::NeedsAnswers);
        }
        Answer::Allow => allow(request),
        Answer::AllowAlways { suggestion } => {
            let rule = request
                .suggestions
                .get(*suggestion)
                .ok_or(AnswerError::NoSuchSuggestion(suggestion + 1))?;
            let mut decision = allow(request);
            decision["updatedPermissions"] = json!([rule]);
            decision
        }
        Answer::Deny { message } => {
            let message = message
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or(default_deny_message());
            json!({"behavior": "deny", "message": message})
        }
        Answer::Answers { answers } => {
            if !is_question {
                return Err(AnswerError::NotAQuestion);
            }
            check_answers(&request.tool_input, answers)?;
            // updatedInput replaces the whole input: keep the questions alongside the answers.
            let mut input = match &request.tool_input {
                Value::Object(map) => Value::Object(map.clone()),
                _ => json!({}),
            };
            input["answers"] = json!(answers);
            // Like Claude Code's own dialog: the preview of the chosen option goes back too.
            let annotations: serde_json::Map<String, Value> = questions(&request.tool_input)
                .iter()
                .filter_map(|q| {
                    let preview = q.preview_of(answers.get(&q.question)?)?;
                    Some((q.question.clone(), json!({ "preview": preview })))
                })
                .collect();
            if !annotations.is_empty() {
                input["annotations"] = Value::Object(annotations);
            }
            json!({"behavior": "allow", "updatedInput": input})
        }
    };
    Ok(Some(json!({
        "hookSpecificOutput": {"hookEventName": PERMISSION_REQUEST, "decision": decision}
    })))
}

fn allow(request: &Request) -> Value {
    // ExitPlanMode needs its input echoed back to run without the editor's prompt.
    if request.tool_name.as_deref() == Some(EXIT_PLAN_MODE) {
        json!({"behavior": "allow", "updatedInput": request.tool_input})
    } else {
        json!({"behavior": "allow"})
    }
}

fn check_answers(
    tool_input: &Value,
    answers: &BTreeMap<String, String>,
) -> Result<(), AnswerError> {
    let asked = questions(tool_input);
    for key in answers.keys() {
        if !asked.iter().any(|q| &q.question == key) {
            return Err(AnswerError::UnknownQuestion(key.clone()));
        }
    }
    for q in &asked {
        match answers.get(&q.question) {
            Some(a) if !a.trim().is_empty() => {}
            _ => return Err(AnswerError::MissingAnswer(q.question.clone())),
        }
    }
    Ok(())
}

/// True for the tools whose permission request is really a question to the user.
pub fn is_question_tool(tool_name: Option<&str>) -> bool {
    tool_name == Some(ASK_USER_QUESTION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::RequestStatus;

    fn request(kind: RequestKind, tool: &str, input: Value, suggestions: Vec<Value>) -> Request {
        Request {
            id: 1,
            session_id: "s".into(),
            agent_id: None,
            kind,
            tool_name: Some(tool.into()),
            tool_input: input,
            suggestions,
            text: String::new(),
            received_at: 0,
            status: RequestStatus::Pending,
            answer: None,
            answered_at: None,
            channel: None,
            in_editor: false,
        }
    }

    fn decision(output: Option<Value>) -> Value {
        output.unwrap()["hookSpecificOutput"]["decision"].clone()
    }

    #[test]
    fn allow_and_deny_match_the_verified_format() {
        let r = request(
            RequestKind::Permission,
            "Bash",
            json!({"command": "ls"}),
            vec![],
        );
        let out = render(&r, &Answer::Allow).unwrap().unwrap();
        assert_eq!(
            out,
            json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": {"behavior": "allow"}}})
        );
        assert_eq!(
            decision(render(&r, &Answer::Deny { message: None }).unwrap()),
            json!({"behavior": "deny", "message": "Refusé depuis Mirador."})
        );
        // Claude reads it, and Claude Code shows it: in the user's language.
        assert_eq!(
            crate::i18n::with_language(crate::i18n::Language::En, || decision(
                render(&r, &Answer::Deny { message: None }).unwrap()
            )),
            json!({"behavior": "deny", "message": "Denied from Mirador."})
        );
        assert_eq!(
            decision(
                render(
                    &r,
                    &Answer::Deny {
                        message: Some("Pas en prod".into())
                    }
                )
                .unwrap()
            ),
            json!({"behavior": "deny", "message": "Pas en prod"})
        );
    }

    #[test]
    fn always_echoes_the_chosen_suggestion() {
        let rule = json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test"}],
                          "behavior": "allow", "destination": "localSettings"});
        let r = request(
            RequestKind::Permission,
            "Bash",
            json!({}),
            vec![rule.clone()],
        );
        assert_eq!(
            decision(render(&r, &Answer::AllowAlways { suggestion: 0 }).unwrap()),
            json!({"behavior": "allow", "updatedPermissions": [rule]})
        );
        assert_eq!(
            render(&r, &Answer::AllowAlways { suggestion: 1 }),
            Err(AnswerError::NoSuchSuggestion(2))
        );
    }

    #[test]
    fn exit_plan_mode_echoes_its_input() {
        let r = request(
            RequestKind::Permission,
            EXIT_PLAN_MODE,
            json!({"plan": "1. ..."}),
            vec![],
        );
        assert_eq!(
            decision(render(&r, &Answer::Allow).unwrap()),
            json!({"behavior": "allow", "updatedInput": {"plan": "1. ..."}})
        );
    }

    #[test]
    fn questions_get_answers_and_keep_their_input() {
        let input = json!({"questions": [{"question": "Quelle couleur ?", "header": "Couleur",
            "options": [{"label": "Orange", "description": ""}, {"label": "Gris", "description": ""}],
            "multiSelect": false}]});
        let r = request(
            RequestKind::Question,
            ASK_USER_QUESTION,
            input.clone(),
            vec![],
        );
        assert_eq!(render(&r, &Answer::Allow), Err(AnswerError::NeedsAnswers));
        let answers = BTreeMap::from([("Quelle couleur ?".to_string(), "Gris".to_string())]);
        let d = decision(render(&r, &Answer::Answers { answers }).unwrap());
        assert_eq!(d["behavior"], "allow");
        assert_eq!(d["updatedInput"]["questions"], input["questions"]);
        assert_eq!(
            d["updatedInput"]["answers"],
            json!({"Quelle couleur ?": "Gris"})
        );

        let wrong = BTreeMap::from([("Autre ?".to_string(), "Gris".to_string())]);
        assert!(matches!(
            render(&r, &Answer::Answers { answers: wrong }),
            Err(AnswerError::UnknownQuestion(_))
        ));
        assert_eq!(
            render(
                &r,
                &Answer::Answers {
                    answers: BTreeMap::new()
                }
            ),
            Err(AnswerError::MissingAnswer("Quelle couleur ?".into()))
        );
    }

    #[test]
    fn release_and_notices_produce_no_decision() {
        let r = request(RequestKind::Permission, "Bash", json!({}), vec![]);
        assert_eq!(render(&r, &Answer::Release), Ok(None));
        let n = request(RequestKind::Notice, "", json!({}), vec![]);
        assert_eq!(render(&n, &Answer::Release), Ok(None));
        assert_eq!(render(&n, &Answer::Allow), Err(AnswerError::NotAnswerable));
    }

    #[test]
    fn options_keep_their_description_and_preview() {
        let input = json!({"questions": [{"question": "Quelle mise en page ?", "header": "Mise en page",
            "options": [
                {"label": "Bandes", "description": "Une ligne par demande.", "preview": "+--+\n|  |\n+--+"},
                {"label": "Tuiles", "description": "  ", "preview": ""}
            ],
            "multiSelect": false}]});
        let qs = questions(&input);
        assert_eq!(
            qs[0].options[0],
            QuestionOption {
                label: "Bandes".into(),
                description: Some("Une ligne par demande.".into()),
                preview: Some("+--+\n|  |\n+--+".into()),
            }
        );
        assert_eq!(qs[0].options[1].description, None);
        assert_eq!(qs[0].options[1].preview, None);

        let r = request(RequestKind::Question, ASK_USER_QUESTION, input, vec![]);
        let chosen = |label: &str| {
            let answers =
                BTreeMap::from([("Quelle mise en page ?".to_string(), label.to_string())]);
            decision(render(&r, &Answer::Answers { answers }).unwrap())
        };
        assert_eq!(
            chosen("Bandes")["updatedInput"]["annotations"],
            json!({"Quelle mise en page ?": {"preview": "+--+\n|  |\n+--+"}})
        );
        assert!(
            chosen("Tuiles")["updatedInput"]
                .get("annotations")
                .is_none()
        );
    }

    #[test]
    fn reads_questions() {
        let qs = questions(&json!({"questions": [
            {"question": "A ?", "options": [{"label": "x"}, {"label": "y"}], "multiSelect": true}
        ]}));
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0].labels(), vec!["x", "y"]);
        assert_eq!(qs[0].options[0].description, None);
        assert!(qs[0].multi_select);
        assert!(questions(&json!(null)).is_empty());
    }
}
