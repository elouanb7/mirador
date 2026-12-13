//! Picks the workspace a new request belongs to (cahier des charges, « Barre de commande » and
//! « Choix du projet par un petit modèle »).
//!
//! Keywords first: when one workspace clearly stands out, it is preselected. Otherwise the
//! steps chosen in Réglages run in order ([`cascade`]): Apple's model (Mac, run by the app),
//! Jev ([`jev`]), Claude Haiku ([`haiku`]), Ollama ([`ollama`]). The first confident answer
//! is preselected; otherwise three choices are offered.
//!
//! A model's own word for its confidence is not trusted (docs/verifications.md, question 6),
//! except Jev's probabilities, which are calibrated: the others count as confident only when
//! they agree with the keywords or with an earlier model.

pub mod cascade;
pub mod haiku;
pub mod jev;
pub mod ollama;

use crate::model::Workspace;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Below this many characters, nothing is proposed.
pub const MIN_CHARS: usize = 4;
/// How many choices are offered when no workspace stands out.
pub const CHOICES: usize = 3;
/// Workspaces given to the models, most recently opened first (Apple's model holds about 40
/// lines in its 4,096-token context).
pub const MAX_MODEL_WORKSPACES: usize = 40;

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    /// Preselected workspace, when one clearly stands out.
    pub chosen: Option<i64>,
    /// Best candidates, most likely first (at most [`CHOICES`]).
    pub candidates: Vec<i64>,
}

/// A past correction: the user moved this request to that workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    pub request: String,
    pub workspace_id: i64,
}

/// What the models are given: the request, the workspaces offered (at most
/// [`MAX_MODEL_WORKSPACES`], most recently opened first), the last corrections.
#[derive(Debug, Clone, Copy)]
pub struct PickInput<'a> {
    pub text: &'a str,
    pub workspaces: &'a [Workspace],
    pub examples: &'a [Example],
}

impl PickInput<'_> {
    /// The identifiers a model may answer.
    pub fn ids(&self) -> Vec<String> {
        self.workspaces.iter().map(model_id).collect()
    }

    /// The prompt of Apple's model, Haiku and Ollama.
    pub fn prompt(&self) -> String {
        model_prompt(self.text, self.workspaces, self.examples)
    }
}

/// Every workspace with its keyword score, best first; on equal scores, the order of
/// `workspaces` (most recently opened first).
pub fn rank_by_keywords(text: &str, workspaces: &[Workspace]) -> Vec<(i64, u32)> {
    let words = words(text);
    let joined = format!(" {} ", words.join(" "));
    let mut scored: Vec<(i64, u32, usize)> = workspaces
        .iter()
        .enumerate()
        .map(|(rank, w)| (w.id, score(&joined, &words, w), rank))
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)));
    scored
        .into_iter()
        .map(|(id, score, _)| (id, score))
        .collect()
}

/// The workspace the keywords point to, even weakly: the best score, when it is above zero
/// and ahead of the second (a tie points nowhere).
pub fn keyword_lead(ranked: &[(i64, u32)]) -> Option<i64> {
    let (id, top) = *ranked.first()?;
    let second = ranked.get(1).map_or(0, |s| s.1);
    (top > 0 && top > second).then_some(id)
}

/// Keywords only. `workspaces` should be sorted by last opening, most recent first: on equal
/// scores, the most recent wins.
pub fn suggest_by_keywords(text: &str, workspaces: &[Workspace]) -> Suggestion {
    if text.trim().chars().count() < MIN_CHARS {
        return Suggestion {
            chosen: None,
            candidates: Vec::new(),
        };
    }
    let scored = rank_by_keywords(text, workspaces);
    let top = scored.first().map_or(0, |s| s.1);
    let second = scored.get(1).map_or(0, |s| s.1);
    let chosen = (top > 0 && top >= 2 * second.max(1) && top >= 2).then(|| scored[0].0);
    Suggestion {
        chosen,
        candidates: scored
            .iter()
            .filter(|s| s.1 > 0)
            .chain(scored.iter().filter(|s| s.1 == 0))
            .take(CHOICES)
            .map(|s| s.0)
            .collect(),
    }
}

/// Combines keywords and one model's pick: preselect only when they agree, or when keywords
/// alone are clear and the model had nothing to say. (`settle_project`, before the cascade.)
pub fn combine(keywords: &Suggestion, model_pick: Option<i64>) -> Suggestion {
    let chosen = match (keywords.chosen, model_pick) {
        (Some(k), Some(m)) if k == m => Some(k),
        (Some(k), None) => Some(k),
        _ => None,
    };
    let mut candidates: Vec<i64> = model_pick.into_iter().collect();
    for id in &keywords.candidates {
        if !candidates.contains(id) {
            candidates.push(*id);
        }
    }
    candidates.truncate(CHOICES);
    Suggestion { chosen, candidates }
}

fn score(joined: &str, words: &[String], workspace: &Workspace) -> u32 {
    let mut total = 0;
    let mut add = |term: &str, weight: u32| {
        let term = normalize(term);
        if term.chars().count() < 3 {
            return;
        }
        let found = if term.contains(' ') {
            joined.contains(&format!(" {term} "))
        } else {
            words.iter().any(|w| w == &term)
        };
        if found {
            total += weight;
        }
    };
    for keyword in &workspace.keywords {
        add(keyword, 3);
    }
    for token in tokens(&workspace.name) {
        add(&token, 2);
    }
    for folder in &workspace.folders {
        if let Some(name) = folder.file_name() {
            for token in tokens(&name.to_string_lossy()) {
                add(&token, 2);
            }
        }
    }
    if let Some(client) = &workspace.client {
        for token in tokens(client) {
            add(&token, 1);
        }
    }
    total
}

/// Instructions for the small model, in English: the request and the projects come in the
/// user's language, whatever it is, and only the identifier is read back.
pub const MODEL_INSTRUCTIONS: &str = "You choose which project a software development request should be launched in. \
Read each project's description, then answer first with a short sentence saying which project fits and why, \
then with that project's exact identifier.";

/// The prompt for the small model: the request, then one line per workspace (most recently
/// opened first), and the user's last corrections as examples. Fits the 4,096-token context of
/// Apple's model for about 40 workspaces.
pub fn model_prompt(text: &str, workspaces: &[Workspace], examples: &[Example]) -> String {
    let names: HashMap<i64, &str> = workspaces.iter().map(|w| (w.id, w.name.as_str())).collect();
    let mut prompt = String::from("Projects:\n");
    for w in workspaces {
        let mut line = format!("- {}: {}", model_id(w), w.name);
        if let Some(client) = &w.client {
            line.push_str(&format!(" (client {client})"));
        }
        if !w.keywords.is_empty() {
            line.push_str(&format!(" — keywords: {}", w.keywords.join(", ")));
        }
        if let Some(description) = &w.description {
            line.push_str(&format!(" — {}", crate::util::truncate(description, 120)));
        }
        prompt.push_str(&line);
        prompt.push('\n');
    }
    let examples: Vec<String> = examples
        .iter()
        .filter_map(|e| {
            let name = names.get(&e.workspace_id)?;
            let id = workspaces
                .iter()
                .find(|w| w.id == e.workspace_id)
                .map(model_id)?;
            Some(format!("- “{}” → {id} ({name})", e.request))
        })
        .collect();
    if !examples.is_empty() {
        prompt.push_str("\nExamples of requests already sorted:\n");
        prompt.push_str(&examples.join("\n"));
        prompt.push('\n');
    }
    prompt.push_str(&format!("\nRequest: {text}"));
    prompt
}

/// The identifier the model answers with: `w<id>`, unambiguous and short.
pub fn model_id(workspace: &Workspace) -> String {
    format!("w{}", workspace.id)
}

/// Reads the model's answer back.
pub fn parse_model_id(answer: &str) -> Option<i64> {
    answer.trim().strip_prefix('w')?.parse().ok()
}

/// Before the four switches of « Choix du projet » (Réglages): who decided when keywords were
/// not clear and Apple's model was not there. Still stored, mirroring the switches, for an
/// interface that only knows this field ([`crate::settings::AppSettings::with_legacy_picker`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FallbackPicker {
    #[default]
    #[serde(rename = "none")]
    Off,
    Ollama,
    Haiku,
}

pub const DEFAULT_OLLAMA_MODEL: &str = "llama3.2:3b";

/// Why a step of the cascade gave no answer. Shown in Réglages as « Jev indisponible : clé
/// refusée. ». Never holds a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepError {
    /// On, but no key saved: nothing was sent.
    NoKey,
    /// 401 or 403.
    KeyRefused,
    /// 429, 503 or 529: rate limit or overload.
    Busy,
    /// No answer within the step's time.
    Timeout,
    /// No connection.
    Unreachable,
    /// The provider refused the request itself (400, 404, 422…).
    Rejected(u16),
    /// An answer that is not one of the identifiers.
    Unreadable,
    /// The model declined to answer (Claude's safety refusal).
    Declined,
    /// `claude` was not found.
    ClaudeCodeMissing,
    /// `claude -p` failed.
    ClaudeCodeFailed,
}

impl std::fmt::Display for StepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StepError::NoKey => f.write_str(tr!("aucune clé enregistrée")),
            StepError::KeyRefused => f.write_str(tr!("clé refusée")),
            StepError::Busy => f.write_str(tr!("service saturé")),
            StepError::Timeout => f.write_str(tr!("pas de réponse à temps")),
            StepError::Unreachable => f.write_str(tr!("injoignable")),
            StepError::Rejected(status) => {
                f.write_str(&tr!("requête refusée (erreur {0})", status))
            }
            StepError::Unreadable => f.write_str(tr!("réponse illisible")),
            StepError::Declined => f.write_str(tr!("réponse refusée par le modèle")),
            StepError::ClaudeCodeMissing => f.write_str(tr!("Claude Code introuvable")),
            StepError::ClaudeCodeFailed => f.write_str(tr!("échec de claude -p")),
        }
    }
}

impl StepError {
    /// The error for an HTTP status other than 2xx.
    pub fn from_status(status: u16) -> Self {
        match status {
            401 | 403 => StepError::KeyRefused,
            429 | 503 | 529 => StepError::Busy,
            _ => StepError::Rejected(status),
        }
    }

    pub fn from_http(error: &crate::http::HttpError) -> Self {
        match error {
            crate::http::HttpError::Timeout => StepError::Timeout,
            crate::http::HttpError::Network(_) => StepError::Unreachable,
        }
    }
}

/// The last `w<number>` of `text` that is one of `ids` (the reason comes first, then the
/// identifier).
pub(crate) fn last_known_id(text: &str, ids: &[String]) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found = None;
    for (i, c) in chars.iter().enumerate() {
        if *c != 'w' || i > 0 && chars[i - 1].is_alphanumeric() {
            continue;
        }
        let digits: String = chars[i + 1..]
            .iter()
            .take_while(|d| d.is_ascii_digit())
            .collect();
        let end = i + 1 + digits.len();
        if digits.is_empty() || chars.get(end).is_some_and(|c| c.is_alphanumeric()) {
            continue;
        }
        let id = format!("w{digits}");
        if ids.contains(&id) {
            found = Some(id);
        }
    }
    found
}

fn tokens(text: &str) -> Vec<String> {
    words(text)
        .into_iter()
        .filter(|w| w.chars().count() >= 3)
        .collect()
}

fn words(text: &str) -> Vec<String> {
    normalize(text)
        .split(' ')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Lower case, no accents, words separated by single spaces.
pub(crate) fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ÿ' => 'y',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::WorkspaceStatus;
    use serde_json::json;
    use std::path::PathBuf;

    pub(crate) fn workspace(
        id: i64,
        name: &str,
        client: Option<&str>,
        keywords: &[&str],
    ) -> Workspace {
        Workspace {
            id,
            key: format!("/w/{id}"),
            name: name.into(),
            client: client.map(str::to_string),
            folders: vec![PathBuf::from(format!("/w/{name}"))],
            code_workspace: None,
            keywords: keywords.iter().map(|k| k.to_string()).collect(),
            description: Some(format!("Projet {name}")),
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Validated,
            sources: vec![],
            pinned: false,
            tags: Vec::new(),
        }
    }

    pub(crate) fn registry() -> Vec<Workspace> {
        vec![
            workspace(
                1,
                "Jalon — Portail",
                Some("Atelier Nord"),
                &["portail", "oidc", "sso"],
            ),
            workspace(2, "pointage", Some("Atelier Nord"), &["temps", "saisie"]),
            workspace(
                3,
                "Clarté Play — Bornes",
                Some("Atelier Nord"),
                &["borne", "kiosk"],
            ),
        ]
    }

    pub(crate) fn ids() -> Vec<String> {
        registry().iter().map(model_id).collect()
    }

    #[test]
    fn a_clear_keyword_preselects() {
        let s = suggest_by_keywords("Corrige le refresh token OIDC du portail", &registry());
        assert_eq!(s.chosen, Some(1));
        assert_eq!(s.candidates[0], 1);
    }

    #[test]
    fn accents_and_case_do_not_matter() {
        let s = suggest_by_keywords("La BORNE de Clarté redémarre en boucle", &registry());
        assert_eq!(s.chosen, Some(3));
    }

    #[test]
    fn nothing_clear_means_three_choices_and_no_pick() {
        let s = suggest_by_keywords("Corrige le bug d'export des commissions", &registry());
        assert_eq!(s.chosen, None);
        assert_eq!(
            s.candidates,
            vec![1, 2, 3],
            "registry order on equal scores"
        );
        let short = suggest_by_keywords("abc", &registry());
        assert!(short.candidates.is_empty());
    }

    #[test]
    fn the_keyword_lead_needs_a_score() {
        let tie = rank_by_keywords("Le client Atelier veut un export", &registry());
        assert_eq!(tie[0], (1, 1), "the client alone, most recent first");
        assert_eq!(keyword_lead(&tie), None, "every workspace has this client");
        let weak = "Le jeu play plante après le login oidc";
        assert_eq!(suggest_by_keywords(weak, &registry()).chosen, None);
        let ranked = rank_by_keywords(weak, &registry());
        assert_eq!(ranked[..2], [(3, 4), (1, 3)]);
        assert_eq!(keyword_lead(&ranked), Some(3));
        let nothing = rank_by_keywords("Corrige le bug d'export", &registry());
        assert_eq!(keyword_lead(&nothing), None);
    }

    #[test]
    fn keywords_and_model_must_agree() {
        let clear = Suggestion {
            chosen: Some(1),
            candidates: vec![1, 2, 3],
        };
        assert_eq!(combine(&clear, Some(1)).chosen, Some(1));
        assert_eq!(combine(&clear, None).chosen, Some(1));
        let disagree = combine(&clear, Some(2));
        assert_eq!(disagree.chosen, None);
        assert_eq!(disagree.candidates, vec![2, 1, 3]);
        let vague = Suggestion {
            chosen: None,
            candidates: vec![1, 2, 3],
        };
        assert_eq!(combine(&vague, Some(3)).candidates, vec![3, 1, 2]);
    }

    #[test]
    fn the_model_prompt_lists_workspaces_and_examples() {
        let examples = vec![Example {
            request: "Ajoute un créneau".into(),
            workspace_id: 2,
        }];
        let prompt = model_prompt("Corrige l'export", &registry(), &examples);
        assert!(prompt.starts_with(
            "Projects:\n- w1: Jalon — Portail (client Atelier Nord) — keywords: portail, oidc, sso"
        ));
        assert!(prompt.contains("- “Ajoute un créneau” → w2 (pointage)"));
        assert!(prompt.ends_with("Request: Corrige l'export"));
        assert_eq!(parse_model_id(" w12 "), Some(12));
        assert_eq!(parse_model_id("pointage"), None);
    }

    #[test]
    fn finds_the_last_known_identifier() {
        assert_eq!(
            last_known_id("Pas w1 mais w3.", &ids()).as_deref(),
            Some("w3")
        );
        assert_eq!(last_known_id("w12 ou w3x", &ids()), None);
    }

    #[test]
    fn errors_in_words() {
        assert_eq!(StepError::from_status(401).to_string(), "clé refusée");
        assert_eq!(StepError::from_status(529), StepError::Busy);
        assert_eq!(
            StepError::from_status(400).to_string(),
            "requête refusée (erreur 400)"
        );
        assert_eq!(
            StepError::from_http(&crate::http::HttpError::Timeout),
            StepError::Timeout
        );
    }

    #[test]
    fn the_fallback_setting_reads_none() {
        assert_eq!(
            serde_json::to_value(FallbackPicker::Off).unwrap(),
            json!("none")
        );
        assert_eq!(
            serde_json::from_value::<FallbackPicker>(json!("haiku")).unwrap(),
            FallbackPicker::Haiku
        );
    }
}
