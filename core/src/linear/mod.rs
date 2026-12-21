//! Linear integration (cahier des charges, « Intégration Linear (V1.1) »).
//!
//! Mirador shows the issues of each Linear workspace as Linear does, a column per state, read a
//! page at a time; it sorts them by Mirador workspace and makes a new task of an issue in one
//! click, on the branch Linear suggests when the task gets a copy. Claude, in the session, reads
//! the issue itself through the Linear MCP: Mirador only fills the prompt.
//!
//! A key belongs to one Linear workspace (« organization » in its API): Mirador keeps one key per
//! Linear workspace and reads them all.
//!
//! - [`api`]: the GraphQL client (`https://api.linear.app/graphql`, personal key).
//! - [`secret`]: the key in the system's keychain; [`keys`]: several of them in that one item.
//! - [`routing`]: which workspace an issue goes to (what the workspace is linked to: a project, a
//!   team, a whole Linear workspace; then the title's keywords).
//! - [`choices`]: what a workspace can be linked to, for its page.
//! - [`columns`]: the board's columns, the teams' states merged by name.
//! - [`filter`]: the page's filters and its order, as Linear is asked for them;
//!   [`search`]: what is typed in its search.
//! - [`board`]: the columns and their cards, in words ready to draw.
//! - [`detail`]: one issue in full: its description, sub-issues, comments.
//! - [`look`]: the colors and the initials Linear gives its things.
//! - [`links`]: an issue launched from Mirador is linked to the session that starts for it.
//! - [`service`]: the pages read, the polling, the keys, changing an issue and creating one,
//!   « Lancer avec Claude ».
//! - [`draft`]: the issue proposed from what a session left to check.
//! - [`agent_tools`]: whether Claude Code has Linear's own MCP server, and how to add it.
//!
//! Nothing read from Linear is stored: only what Mirador decides (the workspace an issue was
//! launched in, the session it is linked to, each workspace's team and project) goes to SQLite.

pub mod agent_tools;
pub mod api;
pub mod board;
pub mod choices;
pub mod columns;
pub mod detail;
pub mod draft;
pub mod filter;
pub mod keys;
pub mod links;
pub mod look;
pub mod routing;
pub mod search;
pub mod secret;
pub mod service;

use serde::{Deserialize, Serialize};

pub use service::LinearService;

/// A Linear workspace (« organization » in Linear's API): the one a key belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Organization {
    pub id: String,
    /// « Atelier Nord ».
    pub name: String,
    /// « atelier-nord » in `https://linear.app/atelier-nord/…`.
    pub url_key: String,
}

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
    pub labels: Vec<Label>,
    #[serde(default)]
    pub assignee: Option<User>,
    /// Pull requests attached to the issue (GitHub, GitLab).
    pub pull_requests: Vec<PullRequest>,
    /// Linear's scale: 1 urgent, 2 high, 3 medium, 4 low, 0 none.
    #[serde(default)]
    pub priority: u8,
    /// « 2026-12-12 ».
    #[serde(default)]
    pub due_date: Option<String>,
    /// ISO 8601, UTC: compared as text.
    #[serde(default)]
    pub updated_at: String,
    /// The Linear workspace it was read in; `None` while its name is not known.
    #[serde(default)]
    pub organization: Option<Organization>,
    /// Archived or deleted in Linear: read among the changes, to take it off the board.
    #[serde(default)]
    pub archived: bool,
}

/// A label, with the color it has in Linear (`#rrggbb`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub color: String,
}

/// A member of a Linear workspace ([`look::person`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub name: String,
    /// « CD ».
    pub initials: String,
    /// Behind the initials, `#rrggbb`.
    pub color: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueState {
    /// The team's workflow state; empty when not read.
    #[serde(default)]
    pub id: String,
    /// As the team named it: « Todo », « In Progress », « In Review ».
    pub name: String,
    /// Linear's category: `triage`, `backlog`, `unstarted`, `started`, `completed`, `canceled`.
    pub kind: String,
    /// `#rrggbb`.
    #[serde(default)]
    pub color: String,
}

impl IssueState {
    /// Not started yet: launching it moves it to « In Progress ».
    pub fn is_not_started(&self) -> bool {
        matches!(self.kind.as_str(), "triage" | "backlog" | "unstarted")
    }

    /// Done or canceled: nothing left to launch.
    pub fn is_closed(&self) -> bool {
        matches!(self.kind.as_str(), "completed" | "canceled")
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Team {
    pub id: String,
    /// « ELO ».
    pub key: String,
    pub name: String,
    /// `#rrggbb`; `None`: the team has none.
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    /// `#rrggbb`.
    #[serde(default)]
    pub color: Option<String>,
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

/// What the user linked a workspace to, on its page: a Linear workspace, or one of its teams,
/// narrowed to a project or not; and its label. Nothing linked falls back to `mirador.json`'s
/// team, no label to its label; without any, the workspace takes issues whatever their labels.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    pub workspace_id: i64,
    /// The Linear workspace's id; `None`: any.
    pub organization: Option<String>,
    /// Team key (« ELO ») or name; `None`: every team.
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
/// the user's message to Claude, in Mirador's language, the user's. `url` when several Linear
/// workspaces are read: two can both have an « ELO-142 », the address says which is meant.
pub fn launch_prompt(identifier: &str, url: Option<&str>) -> String {
    if let Some(url) = url {
        return tr!(
            "Prends l'issue {0} ({1}) avec le MCP Linear. Pose-moi tes questions avant de commencer.",
            identifier,
            url
        );
    }
    tr!(
        "Prends l'issue {0} avec le MCP Linear. Pose-moi tes questions avant de commencer.",
        identifier
    )
}

/// The issue a page of the Linear web app shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueAddress {
    /// The Linear workspace's [`Organization::url_key`]: two workspaces can both have an « ELO-142 ».
    pub url_key: String,
    /// « ELO-142 ».
    pub identifier: String,
}

/// The issue an address of the Linear web app shows: `https://linear.app/<workspace>/issue/
/// ELO-142/<slug>` gives « ELO-142 » in `<workspace>`. `None` for any other page.
pub fn issue_address(address: &str) -> Option<IssueAddress> {
    let url = url::Url::parse(address.trim()).ok()?;
    let host = url.host_str()?;
    if host != "linear.app" && !host.ends_with(".linear.app") {
        return None;
    }
    let mut segments = url.path_segments()?;
    let url_key = segments.next()?.to_string();
    if segments.next()? != "issue" {
        return None;
    }
    let identifier = segments.next()?;
    is_identifier(identifier).then(|| IssueAddress {
        url_key,
        identifier: identifier.to_uppercase(),
    })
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
        let read = |address: &str| issue_address(address).map(|a| a.identifier);
        assert_eq!(
            issue_address("https://linear.app/elouan/issue/ELO-142/titre")
                .unwrap()
                .url_key,
            "elouan"
        );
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
        assert!(mentions(&launch_prompt("ELO-142", None), "ELO-142"));
        assert!(mentions("prends elo-142.", "ELO-142"));
        assert!(!mentions("Prends ELO-1420", "ELO-142"));
        assert!(!mentions("Prends XELO-142", "ELO-142"));
    }

    #[test]
    fn the_prompt_names_the_issue_and_the_mcp() {
        assert_eq!(
            launch_prompt("ELO-142", None),
            "Prends l'issue ELO-142 avec le MCP Linear. Pose-moi tes questions avant de commencer."
        );
        // The user's message, in their language.
        assert_eq!(
            crate::i18n::with_language(crate::i18n::Language::En, || launch_prompt(
                "ELO-142", None
            )),
            "Take issue ELO-142 with the Linear MCP. Ask me your questions before you start."
        );
        let url = "https://linear.app/atelier/issue/ELO-142/titre";
        let prompt = launch_prompt("ELO-142", Some(url));
        assert!(prompt.contains(url));
        assert!(mentions(&prompt, "ELO-142"), "still links its session");
    }

    #[test]
    fn states_in_categories() {
        let state = |name: &str, kind: &str| IssueState {
            name: name.into(),
            kind: kind.into(),
            ..IssueState::default()
        };
        assert!(state("Todo", "unstarted").is_not_started());
        assert!(state("Backlog", "backlog").is_not_started());
        assert!(!state("In Progress", "started").is_not_started());
        assert!(state("In Review", "started").is_review());
        assert!(state("En revue", "started").is_review());
        assert!(!state("In Progress", "started").is_review());
        assert!(!state("Review done", "completed").is_review());
        assert!(state("Done", "completed").is_closed());
        assert!(state("Canceled", "canceled").is_closed());
        assert!(!state("In Review", "started").is_closed());
    }
}
