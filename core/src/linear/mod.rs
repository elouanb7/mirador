//! Linear integration (cahier des charges, « Intégration Linear (V1.1) »).
//!
//! Mirador reads the issues carrying the label « claude » (or a workspace's own label), sorts
//! them by workspace, and launches the session in the editor in one click. Claude, in the
//! session, reads the issue itself through the Linear MCP: Mirador only fills the prompt.
//!
//! - [`api`]: the GraphQL client (`https://api.linear.app/graphql`, personal key).
//! - [`secret`]: the key in the system's keychain.
//! - [`routing`]: which workspace an issue goes to (project, then team, then title keywords).
//! - [`board`]: the three columns, in words ready to draw.
//! - [`links`]: an issue launched from Mirador is linked to the session that starts for it.
//! - [`service`]: the last issues read, the polling, the key, « Lancer avec Claude ».
//!
//! Nothing read from Linear is stored: only what Mirador decides (the workspace an issue was
//! launched in, the session it is linked to, each workspace's team and project) goes to SQLite.

pub mod api;
pub mod board;
pub mod links;
pub mod routing;
pub mod secret;
pub mod service;

use serde::{Deserialize, Serialize};

pub use service::LinearService;

/// The label Mirador looks for when a workspace sets none.
pub const DEFAULT_LABEL: &str = "claude";

/// An issue as Mirador reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    /// Linear's id (a UUID), for mutations.
    pub id: String,
    /// « ELO-142 ».
    pub identifier: String,
    pub title: String,
    pub url: String,
    pub state: IssueState,
    pub team: Team,
    pub project: Option<Project>,
    /// The git branch Linear suggests.
    pub branch_name: Option<String>,
    pub labels: Vec<String>,
    /// Pull requests attached to the issue (GitHub, GitLab).
    pub pull_requests: Vec<PullRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueState {
    /// As the team named it: « Todo », « In Progress », « In Review ».
    pub name: String,
    /// Linear's category: `triage`, `backlog`, `unstarted`, `started`, `completed`, `canceled`.
    pub kind: String,
}

impl IssueState {
    /// Not started yet: launching it moves it to « In Progress ».
    pub fn is_not_started(&self) -> bool {
        matches!(self.kind.as_str(), "triage" | "backlog" | "unstarted")
    }

    /// A review state: Linear has no category for it, so a started state named for it
    /// (« In Review », « Code review », « En revue », « Relecture »).
    pub fn is_review(&self) -> bool {
        if self.kind != "started" {
            return false;
        }
        let name = self.name.to_lowercase();
        ["review", "revue", "relecture"]
            .iter()
            .any(|word| name.contains(word))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub id: String,
    /// « ELO ».
    pub key: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequest {
    pub url: String,
    /// « 12 » in `…/pull/12`.
    pub number: Option<u32>,
}

impl PullRequest {
    /// « PR #12 », or « PR » when the number is not in the address.
    pub fn label(&self) -> String {
        match self.number {
            Some(number) => format!("PR #{number}"),
            None => "PR".to_string(),
        }
    }
}

/// What the user set for a workspace (Réglages of its page): the Linear team and project whose
/// issues go to it, and its label. Empty fields fall back to `mirador.json`, then to
/// [`DEFAULT_LABEL`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    pub workspace_id: i64,
    /// Team key (« ELO ») or name.
    pub team: Option<String>,
    /// Project name or id.
    pub project: Option<String>,
    pub label: Option<String>,
}

/// An issue launched from Mirador: where, when, and the session that started for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub issue_id: String,
    pub identifier: String,
    pub workspace_id: Option<i64>,
    pub session_id: Option<String>,
    pub launched_at: i64,
    pub linked_at: Option<i64>,
}

/// What Mirador fills in the extension's prompt (cahier des charges, « Lancer avec Claude »):
/// the user's message to Claude, in Mirador's language, the user's.
pub fn launch_prompt(identifier: &str) -> String {
    tr!(
        "Prends l'issue {0} avec le MCP Linear. Pose-moi tes questions avant de commencer.",
        identifier
    )
}

/// The issue an address of the Linear web app shows: `https://linear.app/<workspace>/issue/
/// ELO-142/<slug>` gives « ELO-142 ». `None` for any other page.
pub fn issue_identifier_from_url(address: &str) -> Option<String> {
    let url = url::Url::parse(address.trim()).ok()?;
    let host = url.host_str()?;
    if host != "linear.app" && !host.ends_with(".linear.app") {
        return None;
    }
    let mut segments = url.path_segments()?;
    segments.next()?; // the workspace's slug
    if segments.next()? != "issue" {
        return None;
    }
    let identifier = segments.next()?;
    is_identifier(identifier).then(|| identifier.to_uppercase())
}

/// « ELO-142 »: a team key (letters, then letters or digits), a dash, a number.
pub fn is_identifier(text: &str) -> bool {
    let Some((key, number)) = text.split_once('-') else {
        return false;
    };
    let mut key_chars = key.chars();
    key_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && key_chars.all(|c| c.is_ascii_alphanumeric())
        && key.len() <= 10
        && !number.is_empty()
        && number.len() <= 9
        && number.chars().all(|c| c.is_ascii_digit())
}

/// Whether `text` names `identifier` as a word (« ELO-142 », not « ELO-1420 »).
pub fn mentions(text: &str, identifier: &str) -> bool {
    let text = text.to_uppercase();
    let identifier = identifier.to_uppercase();
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '-';
    text.match_indices(&identifier).any(|(start, found)| {
        let before = text[..start].chars().next_back();
        let after = text[start + found.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(|c| c.is_ascii_alphanumeric())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_identifier_of_an_issue_page() {
        let read = issue_identifier_from_url;
        assert_eq!(
            read("https://linear.app/elouan/issue/ELO-142/ajouter-le-scope-studio").as_deref(),
            Some("ELO-142")
        );
        assert_eq!(
            read("https://linear.app/elouan/issue/elo-7").as_deref(),
            Some("ELO-7")
        );
        assert_eq!(
            read("https://linear.app/elouan/issue/ELO-142/titre?foo=1#comment-3").as_deref(),
            Some("ELO-142")
        );
        assert_eq!(read("https://linear.app/elouan/team/ELO/active"), None);
        assert_eq!(read("https://linear.app/elouan/project/portail-12ab"), None);
        assert_eq!(read("https://linear.app/elouan/issue/not-an-id"), None);
        assert_eq!(read("https://example.com/elouan/issue/ELO-142"), None);
        assert_eq!(read("linear.app/elouan/issue/ELO-142"), None, "no scheme");
        assert_eq!(read(""), None);
    }

    #[test]
    fn recognizes_identifiers_and_mentions() {
        assert!(is_identifier("ELO-142"));
        assert!(is_identifier("A1-1"));
        assert!(!is_identifier("1A-1"));
        assert!(!is_identifier("ELO-"));
        assert!(!is_identifier("ELO142"));
        assert!(mentions(&launch_prompt("ELO-142"), "ELO-142"));
        assert!(mentions("prends elo-142.", "ELO-142"));
        assert!(!mentions("Prends ELO-1420", "ELO-142"));
        assert!(!mentions("Prends XELO-142", "ELO-142"));
    }

    #[test]
    fn the_prompt_names_the_issue_and_the_mcp() {
        assert_eq!(
            launch_prompt("ELO-142"),
            "Prends l'issue ELO-142 avec le MCP Linear. Pose-moi tes questions avant de commencer."
        );
        // The user's message, in their language.
        assert_eq!(
            crate::i18n::with_language(crate::i18n::Language::En, || launch_prompt("ELO-142")),
            "Take issue ELO-142 with the Linear MCP. Ask me your questions before you start."
        );
    }

    #[test]
    fn states_in_categories() {
        let state = |name: &str, kind: &str| IssueState {
            name: name.into(),
            kind: kind.into(),
        };
        assert!(state("Todo", "unstarted").is_not_started());
        assert!(state("Backlog", "backlog").is_not_started());
        assert!(!state("In Progress", "started").is_not_started());
        assert!(state("In Review", "started").is_review());
        assert!(state("En revue", "started").is_review());
        assert!(!state("In Progress", "started").is_review());
        assert!(!state("Review done", "completed").is_review());
    }
}
