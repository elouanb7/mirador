//! Linear's GraphQL API, with a personal key (`Authorization: <key>`, no OAuth: one user).
//!
//! The HTTP part sits behind [`Transport`], so tests answer with JSON fixtures and never touch
//! the network. Errors come back as short French sentences ([`ApiError`]'s `Display`).

use super::{Issue, IssueState, Organization, Project, PullRequest, Team};
use serde_json::{Value, json};
use std::time::Duration;

pub const ENDPOINT: &str = "https://api.linear.app/graphql";
/// Past this, a request gives up (the last issues read stay shown).
pub const TIMEOUT: Duration = Duration::from_secs(20);
/// Issues per page, and pages read at most: 200 issues carrying the label is plenty.
const PAGE_SIZE: u32 = 50;
const MAX_PAGES: usize = 4;

/// Sends one GraphQL request. Returns the HTTP status and the JSON body, whatever the status:
/// Linear explains its errors in the body.
pub trait Transport: Send + Sync {
    fn post(&self, key: &str, body: &Value) -> Result<(u16, Value), String>;
}

/// The real transport: HTTPS with rustls.
pub struct HttpTransport {
    agent: ureq::Agent,
}

impl Default for HttpTransport {
    fn default() -> Self {
        Self {
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(TIMEOUT))
                .http_status_as_error(false)
                .build()
                .into(),
        }
    }
}

impl Transport for HttpTransport {
    fn post(&self, key: &str, body: &Value) -> Result<(u16, Value), String> {
        let mut response = self
            .agent
            .post(ENDPOINT)
            .header("Authorization", key)
            .send_json(body)
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_json::<Value>()
            .map_err(|e| e.to_string())?;
        Ok((status, body))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    #[error(
        "{}",
        tr!("Clé Linear refusée : une autre clé s'enregistre dans Réglages › Clés API.")
    )]
    Unauthorized,
    #[error(
        "{}",
        tr!("Linear limite les requêtes : nouvel essai à la prochaine lecture.")
    )]
    RateLimited,
    #[error("{}", tr!("Linear injoignable : vérifier la connexion."))]
    Network(String),
    #[error("{}", tr!("Linear a renvoyé une erreur : {0}", .0))]
    Graphql(String),
    #[error("{}", tr!("Réponse de Linear illisible."))]
    Invalid(String),
}

/// The account a key belongs to, and its Linear workspace: a key opens that one only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewer {
    pub id: String,
    pub name: String,
    pub organization: Organization,
}

/// The teams and the open projects of a Linear workspace, by name: what a Mirador workspace can
/// be linked to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub teams: Vec<Team>,
    pub projects: Vec<Project>,
}

/// A step of a team's workflow.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkflowState {
    pub id: String,
    pub name: String,
    /// Linear's category (`started`…).
    pub kind: String,
    pub position: f64,
}

const ISSUE_FIELDS: &str = "fragment MiradorIssue on Issue {
  id identifier title url branchName priority dueDate updatedAt
  state { name type }
  team { id key name }
  project { id name }
  labels(first: 20) { nodes { name } }
  attachments(first: 10) { nodes { url } }
}";

/// Issues carrying one of `labels` (case ignored), not done nor canceled, most recently updated
/// first.
pub fn issues_request(labels: &[String], after: Option<&str>) -> Value {
    let names: Vec<Value> = labels
        .iter()
        .map(|label| json!({ "name": { "eqIgnoreCase": label } }))
        .collect();
    json!({
        "operationName": "MiradorIssues",
        "query": format!(
            "query MiradorIssues($filter: IssueFilter, $after: String) {{
  issues(filter: $filter, first: {PAGE_SIZE}, after: $after, orderBy: updatedAt) {{
    nodes {{ ...MiradorIssue }}
    pageInfo {{ hasNextPage endCursor }}
  }}
}}
{ISSUE_FIELDS}"
        ),
        "variables": {
            "filter": {
                "labels": { "some": { "or": names } },
                "state": { "type": { "nin": ["completed", "canceled"] } },
            },
            "after": after,
        },
    })
}

/// One issue, by its identifier (« ELO-142 ») or id.
pub fn issue_request(id: &str) -> Value {
    json!({
        "operationName": "MiradorIssue",
        "query": format!(
            "query MiradorIssue($id: String!) {{ issue(id: $id) {{ ...MiradorIssue }} }}\n{ISSUE_FIELDS}"
        ),
        "variables": { "id": id },
    })
}

pub fn viewer_request() -> Value {
    json!({
        "operationName": "MiradorViewer",
        "query": "query MiradorViewer { viewer { id name } organization { id name urlKey } }",
    })
}

/// Teams and projects not done nor canceled (250 of each at most, Linear's page).
pub fn catalog_request() -> Value {
    json!({
        "operationName": "MiradorCatalog",
        "query": "query MiradorCatalog {
  teams(first: 250) { nodes { id key name } }
  projects(first: 250, filter: { status: { type: { nin: [\"completed\", \"canceled\"] } } }) {
    nodes { id name }
  }
}",
    })
}

/// The workflow of an issue's team.
pub fn team_states_request(team_id: &str) -> Value {
    json!({
        "operationName": "MiradorTeamStates",
        "query": "query MiradorTeamStates($id: String!) {
  team(id: $id) { states(first: 50) { nodes { id name type position } } }
}",
        "variables": { "id": team_id },
    })
}

pub fn move_request(issue_id: &str, state_id: &str) -> Value {
    json!({
        "operationName": "MiradorMoveIssue",
        "query": "mutation MiradorMoveIssue($id: String!, $stateId: String!) {
  issueUpdate(id: $id, input: { stateId: $stateId }) { success issue { state { name type } } }
}",
        "variables": { "id": issue_id, "stateId": state_id },
    })
}

/// The `data` of a reply, or what went wrong.
pub fn check(status: u16, body: Value) -> Result<Value, ApiError> {
    let errors = body
        .get("errors")
        .and_then(Value::as_array)
        .filter(|errors| !errors.is_empty());
    if let Some(errors) = errors {
        let first = &errors[0];
        let code = first
            .pointer("/extensions/code")
            .and_then(Value::as_str)
            .unwrap_or_default();
        return Err(match code {
            "AUTHENTICATION_ERROR" | "FORBIDDEN" => ApiError::Unauthorized,
            "RATELIMITED" => ApiError::RateLimited,
            _ if status == 401 || status == 403 => ApiError::Unauthorized,
            _ if status == 429 => ApiError::RateLimited,
            _ => ApiError::Graphql(
                first
                    .pointer("/extensions/userPresentableMessage")
                    .or_else(|| first.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("erreur inconnue")
                    .to_string(),
            ),
        });
    }
    match status {
        401 | 403 => return Err(ApiError::Unauthorized),
        429 => return Err(ApiError::RateLimited),
        200..=299 => {}
        other => return Err(ApiError::Graphql(format!("HTTP {other}"))),
    }
    match body.get("data") {
        Some(data) if !data.is_null() => Ok(data.clone()),
        _ => Err(ApiError::Invalid("no data".into())),
    }
}

/// Reads an issue from the API's JSON (the fields of `MiradorIssue`).
pub fn parse_issue(node: &Value) -> Option<Issue> {
    let text = |pointer: &str| node.pointer(pointer).and_then(Value::as_str);
    let names = |pointer: &str, field: &str| -> Vec<String> {
        node.pointer(pointer)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.get(field).and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let project = match (text("/project/id"), text("/project/name")) {
        (Some(id), Some(name)) => Some(Project {
            id: id.into(),
            name: name.into(),
        }),
        _ => None,
    };
    Some(Issue {
        id: text("/id")?.into(),
        identifier: text("/identifier")?.into(),
        title: text("/title")?.into(),
        url: text("/url").unwrap_or_default().into(),
        state: IssueState {
            name: text("/state/name")?.into(),
            kind: text("/state/type")?.into(),
        },
        team: Team {
            id: text("/team/id")?.into(),
            key: text("/team/key")?.into(),
            name: text("/team/name").unwrap_or_default().into(),
        },
        project,
        branch_name: text("/branchName")
            .filter(|b| !b.is_empty())
            .map(str::to_string),
        labels: names("/labels/nodes", "name"),
        pull_requests: names("/attachments/nodes", "url")
            .iter()
            .filter_map(|url| pull_request(url))
            .collect(),
        priority: node
            .get("priority")
            .and_then(Value::as_f64)
            .filter(|p| (1.0..=4.0).contains(p))
            .map_or(0, |p| p as u8),
        due_date: text("/dueDate")
            .filter(|d| d.parse::<chrono::NaiveDate>().is_ok())
            .map(str::to_string),
        updated_at: text("/updatedAt").unwrap_or_default().into(),
        organization: None,
    })
}

/// The teams and projects of [`catalog_request`], by name.
pub fn parse_catalog(data: &Value) -> Catalog {
    let nodes = |pointer: &str| {
        data.pointer(pointer)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let field = |node: &Value, name: &str| -> Option<String> {
        Some(node.get(name)?.as_str()?.trim().to_string()).filter(|v| !v.is_empty())
    };
    let mut teams: Vec<Team> = nodes("/teams/nodes")
        .iter()
        .filter_map(|node| {
            Some(Team {
                id: field(node, "id")?,
                key: field(node, "key")?,
                name: field(node, "name").unwrap_or_default(),
            })
        })
        .collect();
    teams.sort_by_cached_key(|t| t.name.to_lowercase());
    let mut projects: Vec<Project> = nodes("/projects/nodes")
        .iter()
        .filter_map(|node| {
            Some(Project {
                id: field(node, "id")?,
                name: field(node, "name")?,
            })
        })
        .collect();
    projects.sort_by_cached_key(|p| p.name.to_lowercase());
    Catalog { teams, projects }
}

/// An attachment that is a pull request: GitHub's `/pull/12`, GitLab's `/merge_requests/12`.
pub fn pull_request(address: &str) -> Option<PullRequest> {
    let url = url::Url::parse(address).ok()?;
    let segments: Vec<&str> = url.path_segments()?.collect();
    let at = segments
        .iter()
        .position(|s| *s == "pull" || *s == "merge_requests")?;
    Some(PullRequest {
        url: address.to_string(),
        number: segments.get(at + 1).and_then(|n| n.parse().ok()),
    })
}

/// A page of `issues`: the issues and the cursor of the next page, if any.
pub fn parse_issues_page(data: &Value) -> Result<(Vec<Issue>, Option<String>), ApiError> {
    let nodes = data
        .pointer("/issues/nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| ApiError::Invalid("issues.nodes".into()))?;
    let issues = nodes.iter().filter_map(parse_issue).collect();
    let next = data
        .pointer("/issues/pageInfo/hasNextPage")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        .then(|| {
            data.pointer("/issues/pageInfo/endCursor")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .flatten();
    Ok((issues, next))
}

pub fn parse_states(data: &Value) -> Vec<WorkflowState> {
    data.pointer("/team/states/nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|node| {
                    Some(WorkflowState {
                        id: node.get("id")?.as_str()?.into(),
                        name: node.get("name")?.as_str()?.into(),
                        kind: node.get("type")?.as_str()?.into(),
                        position: node.get("position").and_then(Value::as_f64).unwrap_or(0.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The state « Lancer avec Claude » moves an issue to: the team's « In Progress », else its
/// first started state that is not a review.
pub fn in_progress_state(states: &[WorkflowState]) -> Option<&WorkflowState> {
    let started = || states.iter().filter(|s| s.kind == "started");
    let by_position = |a: &&WorkflowState, b: &&WorkflowState| a.position.total_cmp(&b.position);
    started()
        .find(|s| s.name.trim().eq_ignore_ascii_case("in progress"))
        .or_else(|| {
            started()
                .filter(|s| {
                    !IssueState {
                        name: s.name.clone(),
                        kind: s.kind.clone(),
                    }
                    .is_review()
                })
                .min_by(by_position)
        })
        .or_else(|| started().min_by(by_position))
}

/// The calls Mirador makes, with one key.
pub struct Client<'a> {
    pub transport: &'a dyn Transport,
    pub key: &'a str,
}

impl Client<'_> {
    fn call(&self, body: &Value) -> Result<Value, ApiError> {
        let (status, reply) = self
            .transport
            .post(self.key, body)
            .map_err(ApiError::Network)?;
        check(status, reply)
    }

    pub fn viewer(&self) -> Result<Viewer, ApiError> {
        let data = self.call(&viewer_request())?;
        let field = |pointer: &str| {
            data.pointer(pointer)
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        Ok(Viewer {
            id: field("/viewer/id").ok_or_else(|| ApiError::Invalid("viewer.id".into()))?,
            name: field("/viewer/name").unwrap_or_default(),
            organization: Organization {
                id: field("/organization/id")
                    .ok_or_else(|| ApiError::Invalid("organization.id".into()))?,
                name: field("/organization/name").unwrap_or_default(),
                url_key: field("/organization/urlKey").unwrap_or_default(),
            },
        })
    }

    pub fn catalog(&self) -> Result<Catalog, ApiError> {
        self.call(&catalog_request())
            .map(|data| parse_catalog(&data))
    }

    /// Every page of issues carrying one of `labels`, up to [`MAX_PAGES`].
    pub fn issues(&self, labels: &[String]) -> Result<Vec<Issue>, ApiError> {
        let mut issues = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let data = self.call(&issues_request(labels, after.as_deref()))?;
            let (page, next) = parse_issues_page(&data)?;
            issues.extend(page);
            match next {
                Some(cursor) => after = Some(cursor),
                None => break,
            }
        }
        Ok(issues)
    }

    pub fn issue(&self, id: &str) -> Result<Issue, ApiError> {
        let data = self.call(&issue_request(id))?;
        data.get("issue")
            .and_then(parse_issue)
            .ok_or_else(|| ApiError::Invalid("issue".into()))
    }

    /// Moves a not-started issue to its team's « In Progress ». Returns the new state's name;
    /// `None` when the issue had started already (a review is never moved back).
    pub fn start(&self, issue: &Issue) -> Result<Option<String>, ApiError> {
        if !issue.state.is_not_started() {
            return Ok(None);
        }
        let states = parse_states(&self.call(&team_states_request(&issue.team.id))?);
        let Some(target) = in_progress_state(&states) else {
            return Err(ApiError::Graphql(tr!(
                "l'équipe {0} n'a pas d'état « In Progress »",
                issue.team.key
            )));
        };
        let data = self.call(&move_request(&issue.id, &target.id))?;
        if data
            .pointer("/issueUpdate/success")
            .and_then(Value::as_bool)
            != Some(true)
        {
            return Err(ApiError::Graphql(tr!("issueUpdate refusé").into()));
        }
        Ok(Some(
            data.pointer("/issueUpdate/issue/state/name")
                .and_then(Value::as_str)
                .unwrap_or(&target.name)
                .to_string(),
        ))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    pub const ISSUES_PAGE: &str = include_str!("fixtures/issues_page.json");
    pub const ISSUES_LAST_PAGE: &str = include_str!("fixtures/issues_last_page.json");
    pub const AUTH_ERROR: &str = include_str!("fixtures/auth_error.json");
    pub const VIEWER: &str = include_str!("fixtures/viewer.json");
    pub const CATALOG: &str = include_str!("fixtures/catalog.json");
    pub const TEAM_STATES: &str = include_str!("fixtures/team_states.json");
    pub const ISSUE_MOVED: &str = include_str!("fixtures/issue_moved.json");
    pub const ONE_ISSUE: &str = include_str!("fixtures/issue.json");

    pub fn fixture(text: &str) -> Value {
        serde_json::from_str(text).expect("fixture is JSON")
    }

    /// Answers by operation name, and records what was asked.
    #[derive(Default)]
    pub struct FakeTransport {
        pub replies: Mutex<Vec<(String, u16, Value)>>,
        pub calls: Mutex<Vec<(String, Value)>>,
        pub offline: Mutex<bool>,
    }

    impl FakeTransport {
        /// `operation`'s next reply (replies of one operation are used in order; the last one
        /// stays).
        pub fn reply(&self, operation: &str, status: u16, body: &str) {
            self.replies
                .lock()
                .unwrap()
                .push((operation.into(), status, fixture(body)));
        }

        /// [`Self::reply`] for one key only: each opens its own Linear workspace.
        pub fn reply_to(&self, key: &str, operation: &str, status: u16, body: &str) {
            self.reply(&format!("{key}/{operation}"), status, body);
        }

        /// Drops the replies of a key's operation for this one.
        pub fn replace(&self, key: &str, operation: &str, status: u16, body: &str) {
            let name = format!("{key}/{operation}");
            self.replies.lock().unwrap().retain(|r| r.0 != name);
            self.reply(&name, status, body);
        }

        pub fn operations(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|(op, _)| op.clone())
                .collect()
        }
    }

    impl Transport for FakeTransport {
        fn post(&self, key: &str, body: &Value) -> Result<(u16, Value), String> {
            let operation = body["operationName"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            self.calls
                .lock()
                .unwrap()
                .push((operation.clone(), json!({ "key": key, "body": body })));
            if *self.offline.lock().unwrap() {
                return Err("connection refused".into());
            }
            let mut replies = self.replies.lock().unwrap();
            let own = format!("{key}/{operation}");
            let matching: Vec<usize> = replies
                .iter()
                .enumerate()
                .filter(|(_, r)| r.0 == operation || r.0 == own)
                .map(|(i, _)| i)
                .collect();
            match matching.as_slice() {
                [] => Err(format!("no reply for {operation}")),
                [only] => Ok((replies[*only].1, replies[*only].2.clone())),
                [first, ..] => {
                    let (_, status, body) = replies.remove(*first);
                    Ok((status, body))
                }
            }
        }
    }

    #[test]
    fn parses_a_page_of_issues() {
        let data = check(200, fixture(ISSUES_PAGE)).unwrap();
        let (issues, next) = parse_issues_page(&data).unwrap();
        assert_eq!(next.as_deref(), Some("cursor-2"));
        assert_eq!(issues.len(), 4, "the node without a state is skipped");
        let first = &issues[0];
        assert_eq!(first.identifier, "ELO-142");
        assert_eq!(first.title, "Ajouter le scope studio au portail");
        assert_eq!(first.state.name, "Todo");
        assert_eq!(first.state.kind, "unstarted");
        assert_eq!(first.team.key, "ELO");
        assert_eq!(first.project.as_ref().unwrap().name, "Portail client");
        assert_eq!(
            first.branch_name.as_deref(),
            Some("elouan/elo-142-ajouter-le-scope-studio")
        );
        assert_eq!(first.labels, ["claude", "Feature"]);
        assert!(first.pull_requests.is_empty());
        assert_eq!(first.priority, 2);
        assert_eq!(first.due_date.as_deref(), Some("2026-12-12"));
        assert_eq!(first.updated_at, "2026-12-10T09:00:00.000Z");
        assert_eq!(
            (issues[1].priority, issues[1].due_date.as_deref()),
            (0, None)
        );
        let review = &issues[2];
        assert_eq!(
            review.pull_requests,
            [PullRequest {
                url: "https://github.com/atelier/portail/pull/12".into(),
                number: Some(12)
            }]
        );
        assert_eq!(review.pull_requests[0].label(), "PR #12");
        assert_eq!(issues[3].project, None);
    }

    #[test]
    fn reads_errors_in_words() {
        assert_eq!(check(401, fixture(AUTH_ERROR)), Err(ApiError::Unauthorized));
        assert_eq!(
            ApiError::Unauthorized.to_string(),
            "Clé Linear refusée : une autre clé s'enregistre dans Réglages › Clés API."
        );
        let limited = json!({"errors": [{"message": "Rate limit exceeded", "extensions": {"code": "RATELIMITED"}}]});
        assert_eq!(check(400, limited), Err(ApiError::RateLimited));
        let invalid = json!({"errors": [{"message": "Entity not found: Issue", "extensions": {"code": "INVALID_INPUT", "userPresentableMessage": "Issue introuvable."}}]});
        assert_eq!(
            check(400, invalid),
            Err(ApiError::Graphql("Issue introuvable.".into()))
        );
        assert_eq!(
            check(502, json!({})),
            Err(ApiError::Graphql("HTTP 502".into()))
        );
        assert!(matches!(
            check(200, json!({"data": null})),
            Err(ApiError::Invalid(_))
        ));
    }

    #[test]
    fn asks_for_labelled_open_issues() {
        let request = issues_request(&["claude".into(), "IA".into()], Some("c1"));
        assert_eq!(request["operationName"], "MiradorIssues");
        let filter = &request["variables"]["filter"];
        assert_eq!(
            filter["labels"]["some"]["or"],
            json!([{"name": {"eqIgnoreCase": "claude"}}, {"name": {"eqIgnoreCase": "IA"}}])
        );
        assert_eq!(
            filter["state"]["type"]["nin"],
            json!(["completed", "canceled"])
        );
        assert_eq!(request["variables"]["after"], "c1");
        let query = request["query"].as_str().unwrap();
        assert!(query.contains("...MiradorIssue") && query.contains("fragment MiradorIssue"));
    }

    #[test]
    fn reads_every_page() {
        let transport = FakeTransport::default();
        transport.reply("MiradorIssues", 200, ISSUES_PAGE);
        transport.reply("MiradorIssues", 200, ISSUES_LAST_PAGE);
        let client = Client {
            transport: &transport,
            key: "lin_api_test",
        };
        let issues = client.issues(&["claude".into()]).unwrap();
        assert_eq!(issues.len(), 5);
        let calls = transport.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].1["key"], "lin_api_test");
        assert_eq!(calls[1].1["body"]["variables"]["after"], "cursor-2");
    }

    #[test]
    fn starts_an_issue_in_its_team_in_progress_state() {
        let transport = FakeTransport::default();
        transport.reply("MiradorTeamStates", 200, TEAM_STATES);
        transport.reply("MiradorMoveIssue", 200, ISSUE_MOVED);
        let client = Client {
            transport: &transport,
            key: "k",
        };
        let data = check(200, fixture(ISSUES_PAGE)).unwrap();
        let (issues, _) = parse_issues_page(&data).unwrap();
        assert_eq!(
            client.start(&issues[0]).unwrap().as_deref(),
            Some("In Progress")
        );
        let calls = transport.calls.lock().unwrap();
        assert_eq!(calls[0].1["body"]["variables"]["id"], "team-elo");
        assert_eq!(
            calls[1].1["body"]["variables"],
            json!({"id": "issue-142", "stateId": "state-progress"})
        );
        drop(calls);

        // Started already (In Review): never moved back.
        assert_eq!(client.start(&issues[2]).unwrap(), None);
        assert_eq!(transport.calls.lock().unwrap().len(), 2);
    }

    #[test]
    fn picks_in_progress_then_the_first_started_state() {
        let states = parse_states(&fixture(TEAM_STATES)["data"]);
        assert_eq!(in_progress_state(&states).unwrap().id, "state-progress");
        let state = |id: &str, name: &str, kind: &str, position: f64| WorkflowState {
            id: id.into(),
            name: name.into(),
            kind: kind.into(),
            position,
        };
        let custom = [
            state("a", "Todo", "unstarted", 0.0),
            state("b", "En revue", "started", 1.0),
            state("c", "En cours", "started", 2.0),
        ];
        assert_eq!(in_progress_state(&custom).unwrap().id, "c");
        assert_eq!(in_progress_state(&custom[..1]), None);
    }

    #[test]
    fn reads_the_viewer_and_one_issue() {
        let transport = FakeTransport::default();
        transport.reply("MiradorViewer", 200, VIEWER);
        transport.reply("MiradorIssue", 200, ONE_ISSUE);
        let client = Client {
            transport: &transport,
            key: "k",
        };
        assert_eq!(
            client.viewer().unwrap(),
            Viewer {
                id: "user-1".into(),
                name: "Elouan".into(),
                organization: Organization {
                    id: "org-atelier".into(),
                    name: "Atelier Nord".into(),
                    url_key: "atelier".into(),
                },
            }
        );
        let issue = client.issue("ELO-150").unwrap();
        assert_eq!(issue.identifier, "ELO-150");
        assert_eq!(issue.labels, Vec::<String>::new());
        *transport.offline.lock().unwrap() = true;
        assert!(matches!(client.viewer(), Err(ApiError::Network(_))));
    }

    #[test]
    fn reads_teams_and_projects_by_name() {
        let transport = FakeTransport::default();
        transport.reply("MiradorCatalog", 200, CATALOG);
        let client = Client {
            transport: &transport,
            key: "k",
        };
        let catalog = client.catalog().unwrap();
        let teams: Vec<&str> = catalog.teams.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(teams, ["ELO", "JAL", "STU"]);
        let projects: Vec<&str> = catalog.projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(projects, ["bornes", "Portail client"]);
    }

    #[test]
    fn recognizes_pull_requests() {
        assert_eq!(
            pull_request("https://gitlab.com/a/b/-/merge_requests/7").map(|p| p.label()),
            Some("PR #7".into())
        );
        assert_eq!(pull_request("https://github.com/a/b/issues/7"), None);
        assert_eq!(pull_request("https://www.figma.com/file/abc"), None);
    }

    /// The real endpoint, over the network: HTTPS (rustls) works and a wrong key comes back as
    /// `Unauthorized`. Not run by default: `cargo test -p mirador-core -- --ignored live`.
    #[test]
    #[ignore = "network"]
    fn live_endpoint_refuses_a_wrong_key() {
        let transport = HttpTransport::default();
        let client = Client {
            transport: &transport,
            key: "lin_api_mirador_wrong_key",
        };
        assert_eq!(client.viewer(), Err(ApiError::Unauthorized));
        assert_eq!(
            client.issues(&["claude".into()]),
            Err(ApiError::Unauthorized)
        );
    }
}
