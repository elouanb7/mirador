//! The user's open pull requests on GitHub, beside the work git still holds (`git_state`): what
//! is pushed but not merged, and why (checks that fail, changes asked for, a conflict).
//!
//! Read with GitHub's own `gh`, when it is installed and signed in: Mirador keeps no token. One
//! request answers for every repository. Only « Fusionner », on the user's click, writes
//! ([`merge`]).

use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

/// GitHub answers in about a second; past this, the next round asks again.
const GH_TIMEOUT: Duration = Duration::from_secs(15);

/// One request, whatever the number of projects.
pub const QUERY: &str = "query { viewer { pullRequests(first: 50, states: OPEN, \
    orderBy: {field: UPDATED_AT, direction: DESC}) { nodes { number title url isDraft \
    headRefName headRefOid baseRefName mergeable reviewDecision updatedAt \
    repository { nameWithOwner viewerDefaultMergeMethod } \
    commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } } } } }";

/// The last pull request of one branch, whatever became of it.
const BRANCH_QUERY: &str = "query($owner: String!, $name: String!, $branch: String!) { \
    repository(owner: $owner, name: $name) { pullRequests(first: 10, headRefName: $branch, \
    orderBy: {field: CREATED_AT, direction: DESC}) { nodes { number title url isDraft \
    headRefName headRefOid baseRefName mergeable reviewDecision updatedAt state \
    isCrossRepository repository { nameWithOwner viewerDefaultMergeMethod } \
    commits(last: 1) { nodes { commit { statusCheckRollup { state } } } } } } } }";

/// Where a pull request stands, what holds it back first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PullRequestState {
    ChecksFailed,
    Conflict,
    ChangesRequested,
    ChecksRunning,
    Draft,
    /// Its repository wants someone's approval first.
    ReviewRequired,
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
    /// The branch it goes into.
    pub base: String,
    /// Its last commit: what a merge asked here is about, and nothing pushed since.
    pub head: String,
    pub state: PullRequestState,
    /// How its repository merges, as its page would offer first.
    pub merge_method: MergeMethod,
    /// Milliseconds.
    pub updated_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MergeMethod {
    Merge,
    Squash,
    Rebase,
}

/// What became of a pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    Open,
    Merged,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchPullRequest {
    pub pull_request: PullRequest,
    pub stage: Stage,
}

impl PullRequestState {
    /// « Fusionner » can be asked: nothing known holds it back.
    pub fn can_merge(self) -> bool {
        matches!(self, Self::Approved | Self::Open)
    }
}

/// The user's open pull requests, the last updated first; `None` without `gh`, signed out, or
/// offline. Asks GitHub, and the login shell for its `PATH` the first time: call it off the
/// interface's thread.
pub fn read() -> Option<Vec<PullRequest>> {
    let command = gh(&["api", "graphql", "-f", &format!("query={QUERY}")])?;
    parse(&crate::git_state::output_within(command, GH_TIMEOUT)?)
}

/// The last pull request of `branch` in `repository` (`owner/name`); `None` when it has none.
/// Asks GitHub.
pub fn of_branch(repository: &str, branch: &str) -> Result<Option<BranchPullRequest>, String> {
    let (owner, name) = repository.split_once('/').unwrap_or_default();
    let command = gh(&[
        "api",
        "graphql",
        "-f",
        &format!("query={BRANCH_QUERY}"),
        "-f",
        &format!("owner={owner}"),
        "-f",
        &format!("name={name}"),
        "-f",
        &format!("branch={branch}"),
    ])
    .ok_or_else(no_gh)?;
    crate::git_state::output_within(command, GH_TIMEOUT)
        .and_then(|answer| parse_branch(&answer))
        .ok_or_else(no_gh)
}

fn no_gh() -> String {
    tr!("GitHub ne répond pas : l’outil gh est à installer et à connecter avec « gh auth login ».")
        .to_string()
}

/// `None` when the answer is not one; `Some(None)` when the branch has no pull request.
fn parse_branch(text: &str) -> Option<Option<BranchPullRequest>> {
    let answer: Value = serde_json::from_str(text).ok()?;
    let nodes = answer
        .pointer("/data/repository/pullRequests/nodes")?
        .as_array()?;
    let read = |node: &Value| {
        // A branch of the same name in someone's fork is another one.
        if node.get("isCrossRepository")?.as_bool()? {
            return None;
        }
        Some(BranchPullRequest {
            stage: match node.get("state")?.as_str()? {
                "MERGED" => Stage::Merged,
                "CLOSED" => Stage::Closed,
                _ => Stage::Open,
            },
            pull_request: pull_request(node)?,
        })
    };
    let found: Vec<BranchPullRequest> = nodes.iter().filter_map(read).collect();
    let open = found.iter().position(|p| p.stage == Stage::Open);
    Some(found.into_iter().nth(open.unwrap_or(0)))
}

/// « Fusionner », on the user's click: merges the pull request as it was shown, refused by
/// GitHub if anything was pushed since. Its branch is left where it is. Asks GitHub.
pub fn merge(repository: &str, number: u64, head: &str, method: MergeMethod) -> Result<(), String> {
    let method = match method {
        MergeMethod::Merge => "--merge",
        MergeMethod::Squash => "--squash",
        MergeMethod::Rebase => "--rebase",
    };
    let mut command = gh(&[
        "pr",
        "merge",
        &number.to_string(),
        "--repo",
        repository,
        method,
        "--match-head-commit",
        head,
    ])
    .ok_or_else(no_gh)?;
    let output = command
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let line = said.lines().map(str::trim).find(|line| !line.is_empty());
    Err(tr!(
        "GitHub a refusé la fusion : {0}",
        crate::util::truncate(line.unwrap_or("?"), 200)
    ))
}

/// GitHub's `gh`, where the user's terminal finds it.
pub fn program() -> Option<PathBuf> {
    find_gh(&crate::hosted::login_env::login_environment())
}

/// `gh` with these arguments, asking nothing; `None` when it is not installed.
fn gh(args: &[&str]) -> Option<Command> {
    let environment = crate::hosted::login_env::login_environment();
    let mut command = crate::util::command(find_gh(&environment)?);
    command
        .args(args)
        .envs(environment)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1");
    Some(command)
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
        base: text("baseRefName").to_string(),
        head: text("headRefOid").to_string(),
        merge_method: match node
            .pointer("/repository/viewerDefaultMergeMethod")
            .and_then(Value::as_str)
        {
            Some("SQUASH") => MergeMethod::Squash,
            Some("REBASE") => MergeMethod::Rebase,
            _ => MergeMethod::Merge,
        },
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
    } else if is("reviewDecision", "REVIEW_REQUIRED") {
        PullRequestState::ReviewRequired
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
            (
                json!({"reviewDecision": "REVIEW_REQUIRED"}),
                Some("SUCCESS"),
                ReviewRequired,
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
            assert_eq!(expected.can_merge(), matches!(expected, Open | Approved));
        }
    }

    #[test]
    fn a_branch_s_pull_request_is_its_open_one_else_the_last() {
        let answer = |nodes: Vec<Value>| {
            json!({"data": {"repository": {"pullRequests": {"nodes": nodes}}}}).to_string()
        };
        let one = |number: u64, state: &str, fork: bool| {
            node(
                json!({"number": number, "state": state, "isCrossRepository": fork,
                       "headRefOid": "abc", "baseRefName": "main",
                       "repository": {"nameWithOwner": "Acme/App", "viewerDefaultMergeMethod": "SQUASH"}}),
                None,
            )
        };
        let found = |nodes| parse_branch(&answer(nodes)).unwrap();
        assert_eq!(found(vec![]), None);
        assert_eq!(found(vec![one(3, "OPEN", true)]), None);
        let merged = found(vec![one(5, "MERGED", false), one(4, "CLOSED", false)]).unwrap();
        assert_eq!(
            (merged.pull_request.number, merged.stage),
            (5, Stage::Merged)
        );
        assert_eq!(merged.pull_request.merge_method, MergeMethod::Squash);
        assert_eq!(
            (
                merged.pull_request.head.as_str(),
                merged.pull_request.base.as_str()
            ),
            ("abc", "main")
        );
        let open = found(vec![one(5, "CLOSED", false), one(4, "OPEN", false)]).unwrap();
        assert_eq!((open.pull_request.number, open.stage), (4, Stage::Open));
        assert_eq!(parse_branch("{\"data\": {\"repository\": null}}"), None);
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
