//! The user's open pull requests on GitHub, beside the work git still holds (`git_state`): what
//! is pushed but not merged, and why (checks that fail, changes asked for, a conflict).
//!
//! Read with GitHub's own `gh`, when it is installed and signed in: Mirador keeps no token. One
//! request answers for every repository; nothing is ever written.

use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

/// GitHub answers in about a second; past this, the next round asks again.
const GH_TIMEOUT: Duration = Duration::from_secs(15);

/// One request, whatever the number of projects.
pub const QUERY: &str = "query { viewer { pullRequests(first: 50, states: OPEN, \
    orderBy: {field: UPDATED_AT, direction: DESC}) { nodes { number title url isDraft \
    headRefName mergeable reviewDecision updatedAt repository { nameWithOwner } \
    commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } } } } }";

/// Where a pull request stands, what holds it back first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PullRequestState {
    ChecksFailed,
    Conflict,
    ChangesRequested,
    ChecksRunning,
    Draft,
    Approved,
    /// Nothing holds it back, and nobody has approved it.
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    /// `owner/name`, in lower case: GitHub does not tell cases apart.
    pub repository: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub branch: String,
    pub state: PullRequestState,
    /// Milliseconds.
    pub updated_at: Option<i64>,
}

/// The user's open pull requests, the last updated first; `None` without `gh`, signed out, or
/// offline. Asks GitHub, and the login shell for its `PATH` the first time: call it off the
/// interface's thread.
pub fn read() -> Option<Vec<PullRequest>> {
    let environment = crate::hosted::login_env::login_environment();
    let mut command = Command::new(find_gh(&environment)?);
    command
        .args(["api", "graphql", "-f", &format!("query={QUERY}")])
        .envs(environment)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1");
    parse(&crate::git_state::output_within(command, GH_TIMEOUT)?)
}

/// `gh` in the login environment's `PATH`: an app opened from the Dock has a bare one.
fn find_gh(environment: &[(String, String)]) -> Option<PathBuf> {
    let (_, path) = environment
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("PATH"))?;
    std::env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(if cfg!(windows) { "gh.exe" } else { "gh" }))
        .find(|candidate| candidate.is_file())
}

/// The answer to [`QUERY`]; `None` when it is not one. An entry without its number, its address
/// or its repository is left out.
pub fn parse(text: &str) -> Option<Vec<PullRequest>> {
    let answer: Value = serde_json::from_str(text).ok()?;
    let nodes = answer
        .pointer("/data/viewer/pullRequests/nodes")?
        .as_array()?;
    Some(nodes.iter().filter_map(pull_request).collect())
}

fn pull_request(node: &Value) -> Option<PullRequest> {
    let text = |key: &str| node.get(key).and_then(Value::as_str).unwrap_or_default();
    // Opened with a click: never anything but a page of GitHub's.
    let url = Some(text("url")).filter(|url| url.starts_with("https://"))?;
    Some(PullRequest {
        repository: node
            .pointer("/repository/nameWithOwner")?
            .as_str()?
            .to_lowercase(),
        number: node.get("number")?.as_u64()?,
        title: text("title").to_string(),
        url: url.to_string(),
        branch: text("headRefName").to_string(),
        state: state(node),
        updated_at: chrono::DateTime::parse_from_rfc3339(text("updatedAt"))
            .ok()
            .map(|at| at.timestamp_millis()),
    })
}

fn state(node: &Value) -> PullRequestState {
    let is = |key: &str, value: &str| node.get(key).and_then(Value::as_str) == Some(value);
    let checks = node
        .pointer("/commits/nodes/0/commit/statusCheckRollup/state")
        .and_then(Value::as_str);
    if matches!(checks, Some("FAILURE" | "ERROR")) {
        PullRequestState::ChecksFailed
    } else if is("mergeable", "CONFLICTING") {
        PullRequestState::Conflict
    } else if is("reviewDecision", "CHANGES_REQUESTED") {
        PullRequestState::ChangesRequested
    } else if matches!(checks, Some("PENDING" | "EXPECTED")) {
        PullRequestState::ChecksRunning
    } else if node.get("isDraft").and_then(Value::as_bool) == Some(true) {
        PullRequestState::Draft
    } else if is("reviewDecision", "APPROVED") {
        PullRequestState::Approved
    } else {
        PullRequestState::Open
    }
}

/// `owner/name`, in lower case, of a remote's address on GitHub; `None` anywhere else.
pub fn repository_of_remote(address: &str) -> Option<String> {
    let address = address.trim();
    let path = if let Some((host, path)) = address
        .strip_prefix("git@")
        .and_then(|rest| rest.split_once(':'))
    {
        (host.eq_ignore_ascii_case("github.com")).then_some(path)?
    } else {
        let (_, rest) = address.split_once("://")?;
        let (host, path) = rest.split_once('/')?;
        // `user@github.com:22`
        let host = host.rsplit('@').next()?.split(':').next()?;
        (host.eq_ignore_ascii_case("github.com")).then_some(path)?
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/'))
        .then(|| format!("{owner}/{name}").to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(extra: Value, checks: Option<&str>) -> Value {
        let mut node = json!({
            "number": 13, "title": "Le menu", "url": "https://github.com/Acme/App/pull/13",
            "isDraft": false, "headRefName": "menu", "mergeable": "MERGEABLE",
            "reviewDecision": null, "updatedAt": "2026-12-16T18:28:36Z",
            "repository": {"nameWithOwner": "Acme/App"},
            "commits": {"nodes": [{"commit": {
                "statusCheckRollup": checks.map(|state| json!({"state": state}))
            }}]},
        });
        for (key, value) in extra.as_object().unwrap() {
            node[key.as_str()] = value.clone();
        }
        node
    }

    #[test]
    fn reads_the_answer_and_skips_what_is_not_a_page() {
        let answer = json!({"data": {"viewer": {"pullRequests": {"nodes": [
            node(json!({}), Some("SUCCESS")),
            node(json!({"url": "file:///etc/hosts"}), None),
            node(json!({"repository": null}), None),
        ]}}}});
        let read = parse(&answer.to_string()).unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(
            (read[0].repository.as_str(), read[0].number),
            ("acme/app", 13)
        );
        assert_eq!(read[0].updated_at, Some(1_797_445_716_000));
        assert_eq!(parse("{\"message\": \"Bad credentials\"}"), None);
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn says_first_what_holds_it_back() {
        use PullRequestState::*;
        for (extra, checks, expected) in [
            (json!({}), None, Open),
            (json!({}), Some("SUCCESS"), Open),
            (
                json!({"reviewDecision": "APPROVED"}),
                Some("SUCCESS"),
                Approved,
            ),
            (json!({"isDraft": true}), Some("SUCCESS"), Draft),
            (json!({"isDraft": true}), Some("PENDING"), ChecksRunning),
            (
                json!({"reviewDecision": "CHANGES_REQUESTED"}),
                Some("PENDING"),
                ChangesRequested,
            ),
            (
                json!({"mergeable": "CONFLICTING"}),
                Some("SUCCESS"),
                Conflict,
            ),
            (
                json!({"mergeable": "CONFLICTING"}),
                Some("FAILURE"),
                ChecksFailed,
            ),
        ] {
            assert_eq!(
                state(&node(extra.clone(), checks)),
                expected,
                "{extra} {checks:?}"
            );
        }
    }

    #[test]
    fn finds_the_repository_of_a_remote() {
        for address in [
            "git@github.com:Acme/App.git",
            "https://github.com/acme/app",
            "https://user@github.com/acme/app.git\n",
            "ssh://git@github.com:22/acme/app.git",
        ] {
            assert_eq!(
                repository_of_remote(address).as_deref(),
                Some("acme/app"),
                "{address}"
            );
        }
        for address in [
            "git@gitlab.com:acme/app.git",
            "https://github.com.example.org/acme/app",
            "/srv/git/app.git",
            "https://github.com/acme",
        ] {
            assert_eq!(repository_of_remote(address), None, "{address}");
        }
    }
}
