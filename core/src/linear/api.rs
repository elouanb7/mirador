//! Linear's GraphQL API, with a personal key (`Authorization: <key>`, no OAuth: one user).
//!
//! The HTTP part sits behind [`Transport`], so tests answer with JSON fixtures and never touch
//! the network. Errors come back as short French sentences ([`ApiError`]'s `Display`).

use super::detail::{self, RawDetail};
use super::look;
use super::{Issue, IssueState, Label, Organization, Project, PullRequest, Team, User};
use serde_json::{Value, json};
use std::time::Duration;

pub const ENDPOINT: &str = "https://api.linear.app/graphql";
/// Past this, a request gives up (the last issues read stay shown).
pub const TIMEOUT: Duration = Duration::from_secs(20);
/// Issues per page of a column, Linear's own default.
pub const PAGE_SIZE: u32 = 50;
/// Linear's largest page: a column read again in one go, however far it was scrolled.
pub const MAX_PAGE_SIZE: u32 = 250;
/// Pages of changes read at most between two readings; past them, the columns are read again.
const CHANGES_PAGES: usize = 4;
/// Comments, sub-issues and attachments read with one issue.
const DETAIL_ITEMS: u32 = 50;
/// Seconds the images of a description stay readable: Linear signs the addresses of its files
/// in its replies, so they open without the key (its docs, « File storage authentication »).
const FILE_URLS_EXPIRE_IN: &str = "3600";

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
            .header("public-file-urls-expire-in", FILE_URLS_EXPIRE_IN)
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

/// What a Linear workspace has besides its issues: its teams and their workflows, its open
/// projects, its labels, its members. A Mirador workspace is linked to a team or a project; the
/// board's columns are the teams' states; the filters offer the labels and the members.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    pub teams: Vec<Team>,
    pub projects: Vec<Project>,
    /// Every team's, in the order of their workflow.
    pub states: Vec<WorkflowState>,
    /// The labels an issue can carry (not their groups), each name once.
    pub labels: Vec<Label>,
    /// Active members, by name.
    pub users: Vec<User>,
}

/// A step of a team's workflow.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkflowState {
    pub id: String,
    pub name: String,
    /// Linear's category (`started`…).
    pub kind: String,
    pub position: f64,
    /// `#rrggbb`.
    pub color: String,
    /// Its team; empty when read for one team.
    pub team_id: String,
}

impl WorkflowState {
    pub fn issue_state(&self) -> IssueState {
        IssueState {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: self.kind.clone(),
            color: self.color.clone(),
        }
    }
}

const ISSUE_FIELDS: &str = "fragment MiradorIssue on Issue {
  id identifier title url branchName priority dueDate updatedAt archivedAt
  state { id name type color }
  team { id key name color }
  project { id name color }
  assignee { id name displayName initials avatarBackgroundColor }
  labels(first: 10) { nodes { name color } }
  attachments(first: 5) { nodes { url } }
}";

/// A page of issues: those `filter` keeps (Linear's `IssueFilter`), in the order of `sort`
/// (`[IssueSortInput!]`).
pub fn issues_request(filter: &Value, sort: &Value, first: u32, after: Option<&str>) -> Value {
    json!({
        "operationName": "MiradorIssues",
        "query": format!(
            "query MiradorIssues($filter: IssueFilter, $sort: [IssueSortInput!], $first: Int, $after: String) {{
  issues(filter: $filter, sort: $sort, first: $first, after: $after) {{
    nodes {{ ...MiradorIssue }}
    pageInfo {{ hasNextPage endCursor }}
  }}
}}
{ISSUE_FIELDS}"
        ),
        "variables": {
            "filter": filter,
            "sort": sort,
            "first": first,
            "after": after,
        },
    })
}

/// The issues changed since `since` (ISO 8601), archived and deleted ones included: what moved
/// on the board since the last reading.
pub fn changes_request(since: &str, after: Option<&str>) -> Value {
    json!({
        "operationName": "MiradorChanges",
        "query": format!(
            "query MiradorChanges($filter: IssueFilter, $after: String) {{
  issues(filter: $filter, first: {PAGE_SIZE}, after: $after, orderBy: updatedAt, includeArchived: true) {{
    nodes {{ ...MiradorIssue }}
    pageInfo {{ hasNextPage endCursor }}
  }}
}}
{ISSUE_FIELDS}"
        ),
        "variables": {
            "filter": { "updatedAt": { "gt": since } },
            "after": after,
        },
    })
}

/// The issues assigned to the key's owner and still to do (Linear's « unstarted »): the number by
/// « Linear » in the sidebar, and those offered with the tasks to come.
pub fn mine_request() -> Value {
    json!({
        "operationName": "MiradorMine",
        "query": format!(
            "query MiradorMine {{
  issues(filter: {{ assignee: {{ isMe: {{ eq: true }} }}, state: {{ type: {{ eq: \"unstarted\" }} }} }}, first: 100) {{
    nodes {{ ...MiradorIssue }}
  }}
}}
{ISSUE_FIELDS}"
        ),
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

/// One issue in full, by its id or identifier: what the board shows, its description, its
/// parent and sub-issues, its last comments, what is attached.
pub fn detail_request(id: &str) -> Value {
    json!({
        "operationName": "MiradorIssueDetail",
        "query": format!(
            "query MiradorIssueDetail($id: String!) {{
  issue(id: $id) {{
    ...MiradorIssue
    description createdAt
    creator {{ id name displayName initials avatarBackgroundColor }}
    botActor {{ name userDisplayName }}
    externalUserCreator {{ id name displayName }}
    parent {{ ...MiradorRelated }}
    children(first: {DETAIL_ITEMS}) {{ nodes {{ ...MiradorRelated subIssueSortOrder }} }}
    comments(first: {DETAIL_ITEMS}) {{
      nodes {{
        id body createdAt
        user {{ id name displayName initials avatarBackgroundColor }}
        botActor {{ name userDisplayName }}
        externalUser {{ id name displayName }}
      }}
      pageInfo {{ hasNextPage }}
    }}
    files: attachments(first: {DETAIL_ITEMS}) {{ nodes {{ title subtitle url }} }}
  }}
}}
fragment MiradorRelated on Issue {{ id identifier title url state {{ id name type color }} }}
{ISSUE_FIELDS}"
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

/// Teams and their workflows, projects not done nor canceled, labels, active members (250 of
/// each at most, Linear's page; 100 teams).
pub fn catalog_request() -> Value {
    json!({
        "operationName": "MiradorCatalog",
        "query": "query MiradorCatalog {
  teams(first: 100) {
    nodes { id key name color states(first: 25) { nodes { id name type position color } } }
  }
  projects(first: 250, filter: { status: { type: { nin: [\"completed\", \"canceled\"] } } }) {
    nodes { id name color }
  }
  issueLabels(first: 250, filter: { isGroup: { eq: false } }) { nodes { name color } }
  users(first: 250, filter: { active: { eq: true } }) {
    nodes { id name displayName initials avatarBackgroundColor }
  }
}",
    })
}

/// The workflow of an issue's team.
pub fn team_states_request(team_id: &str) -> Value {
    json!({
        "operationName": "MiradorTeamStates",
        "query": "query MiradorTeamStates($id: String!) {
  team(id: $id) { states(first: 50) { nodes { id name type position color } } }
}",
        "variables": { "id": team_id },
    })
}

pub fn move_request(issue_id: &str, state_id: &str) -> Value {
    json!({
        "operationName": "MiradorMoveIssue",
        "query": "mutation MiradorMoveIssue($id: String!, $stateId: String!) {
  issueUpdate(id: $id, input: { stateId: $stateId }) { success issue { state { id name type color } } }
}",
        "variables": { "id": issue_id, "stateId": state_id },
    })
}

/// Changes an issue: `input` is Linear's `IssueUpdateInput`.
pub fn update_request(issue_id: &str, input: &Value) -> Value {
    json!({
        "operationName": "MiradorUpdateIssue",
        "query": format!(
            "mutation MiradorUpdateIssue($id: String!, $input: IssueUpdateInput!) {{
  issueUpdate(id: $id, input: $input) {{ success issue {{ ...MiradorIssue }} }}
}}
{ISSUE_FIELDS}"
        ),
        "variables": { "id": issue_id, "input": input },
    })
}

/// Creates an issue: `input` is Linear's `IssueCreateInput`.
pub fn create_request(input: &Value) -> Value {
    json!({
        "operationName": "MiradorCreateIssue",
        "query": format!(
            "mutation MiradorCreateIssue($input: IssueCreateInput!) {{
  issueCreate(input: $input) {{ success issue {{ ...MiradorIssue }} }}
}}
{ISSUE_FIELDS}"
        ),
        "variables": { "input": input },
    })
}

/// The projects an issue of a team can be in: Linear refuses the others. Done and canceled ones
/// are left out.
pub fn team_projects_request(team_id: &str) -> Value {
    json!({
        "operationName": "MiradorTeamProjects",
        "query": "query MiradorTeamProjects($id: String!) {
  team(id: $id) {
    projects(first: 100, filter: { status: { type: { nin: [\"completed\", \"canceled\"] } } }) {
      nodes { id name color }
    }
  }
}",
        "variables": { "id": team_id },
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

/// A list of the reply; empty when it is not there.
pub(super) fn nodes<'a>(data: &'a Value, pointer: &str) -> &'a [Value] {
    data.pointer(pointer)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A text of the reply, trimmed; `None` when it is empty.
pub(super) fn field<'a>(node: &'a Value, name: &str) -> Option<&'a str> {
    Some(node.get(name)?.as_str()?.trim()).filter(|v| !v.is_empty())
}

fn parse_label(node: &Value) -> Option<Label> {
    Some(Label {
        name: field(node, "name")?.into(),
        color: look::color_or_gray(field(node, "color")),
    })
}

/// A member (`id name displayName initials avatarBackgroundColor`).
pub(super) fn parse_user(node: &Value) -> Option<User> {
    let name = field(node, "name");
    let display_name = field(node, "displayName");
    name.or(display_name)?;
    Some(look::person(
        field(node, "id")?,
        name.unwrap_or_default(),
        display_name,
        field(node, "initials"),
        field(node, "avatarBackgroundColor"),
    ))
}

/// Reads an issue from the API's JSON (the fields of `MiradorIssue`).
pub fn parse_issue(node: &Value) -> Option<Issue> {
    let text = |pointer: &str| node.pointer(pointer).and_then(Value::as_str);
    let project = match (text("/project/id"), text("/project/name")) {
        (Some(id), Some(name)) => Some(Project {
            id: id.into(),
            name: name.into(),
            color: look::color(text("/project/color")),
        }),
        _ => None,
    };
    Some(Issue {
        id: text("/id")?.into(),
        identifier: text("/identifier")?.into(),
        title: text("/title")?.into(),
        url: text("/url").unwrap_or_default().into(),
        state: IssueState {
            id: text("/state/id").unwrap_or_default().into(),
            name: text("/state/name")?.into(),
            kind: text("/state/type")?.into(),
            color: look::state_color(text("/state/color"), text("/state/type")?),
        },
        team: Team {
            id: text("/team/id")?.into(),
            key: text("/team/key")?.into(),
            name: text("/team/name").unwrap_or_default().into(),
            color: look::color(text("/team/color")),
        },
        project,
        branch_name: text("/branchName")
            .filter(|b| !b.is_empty())
            .map(str::to_string),
        labels: nodes(node, "/labels/nodes")
            .iter()
            .filter_map(parse_label)
            .collect(),
        assignee: node.get("assignee").and_then(parse_user),
        pull_requests: nodes(node, "/attachments/nodes")
            .iter()
            .filter_map(|item| pull_request(item.get("url")?.as_str()?))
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
        archived: text("/archivedAt").is_some(),
    })
}

/// The teams and projects of [`catalog_request`], by name.
pub fn parse_catalog(data: &Value) -> Catalog {
    let team_nodes = nodes(data, "/teams/nodes");
    let mut teams: Vec<Team> = team_nodes
        .iter()
        .filter_map(|node| {
            Some(Team {
                id: field(node, "id")?.into(),
                key: field(node, "key")?.into(),
                name: field(node, "name").unwrap_or_default().into(),
                color: look::color(field(node, "color")),
            })
        })
        .collect();
    teams.sort_by_cached_key(|t| t.name.to_lowercase());
    let mut states: Vec<WorkflowState> = team_nodes
        .iter()
        .filter_map(|node| {
            let team_id = field(node, "id")?;
            Some(
                states_of(node.pointer("/states/nodes"))
                    .into_iter()
                    .map(move |state| WorkflowState {
                        team_id: team_id.to_string(),
                        ..state
                    }),
            )
        })
        .flatten()
        .collect();
    states.sort_by(|a, b| a.position.total_cmp(&b.position));
    let mut labels: Vec<Label> = Vec::new();
    for label in nodes(data, "/issueLabels/nodes")
        .iter()
        .filter_map(parse_label)
    {
        if !labels
            .iter()
            .any(|l| l.name.eq_ignore_ascii_case(&label.name))
        {
            labels.push(label);
        }
    }
    labels.sort_by_cached_key(|l| l.name.to_lowercase());
    let mut users: Vec<User> = nodes(data, "/users/nodes")
        .iter()
        .filter_map(parse_user)
        .collect();
    users.sort_by_cached_key(|u| u.name.to_lowercase());
    Catalog {
        teams,
        projects: parse_projects(nodes(data, "/projects/nodes")),
        states,
        labels,
        users,
    }
}

/// Projects, by name.
fn parse_projects(nodes: &[Value]) -> Vec<Project> {
    let mut projects: Vec<Project> = nodes
        .iter()
        .filter_map(|node| {
            Some(Project {
                id: field(node, "id")?.into(),
                name: field(node, "name")?.into(),
                color: look::color(field(node, "color")),
            })
        })
        .collect();
    projects.sort_by_cached_key(|p| p.name.to_lowercase());
    projects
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
    let found = data
        .pointer("/issues/nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| ApiError::Invalid("issues.nodes".into()))?;
    let issues = found.iter().filter_map(parse_issue).collect();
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
    states_of(data.pointer("/team/states/nodes"))
}

fn states_of(nodes: Option<&Value>) -> Vec<WorkflowState> {
    nodes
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
                        color: look::state_color(field(node, "color"), node.get("type")?.as_str()?),
                        team_id: String::new(),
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
                .filter(|s| !s.issue_state().is_review())
                .min_by(by_position)
        })
        .or_else(|| started().min_by(by_position))
}

/// The issue a mutation returned.
fn written(data: &Value, payload: &str) -> Result<Issue, ApiError> {
    let success = data.pointer(&format!("{payload}/success"));
    if success.and_then(Value::as_bool) != Some(true) {
        return Err(ApiError::Graphql(tr!("modification refusée").into()));
    }
    data.pointer(&format!("{payload}/issue"))
        .and_then(parse_issue)
        .ok_or_else(|| ApiError::Invalid("issue".into()))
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

    /// A page of issues: those `filter` keeps, in the order of `sort`; and the next page's
    /// cursor, if Linear has more.
    pub fn issues(
        &self,
        filter: &Value,
        sort: &Value,
        first: u32,
        after: Option<&str>,
    ) -> Result<(Vec<Issue>, Option<String>), ApiError> {
        let data = self.call(&issues_request(filter, sort, first, after))?;
        parse_issues_page(&data)
    }

    /// The issues changed since `since`, up to [`CHANGES_PAGES`] pages; `false` with them when
    /// there were more (the columns are better read again).
    pub fn changes(&self, since: &str) -> Result<(Vec<Issue>, bool), ApiError> {
        let mut issues = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..CHANGES_PAGES {
            let data = self.call(&changes_request(since, after.as_deref()))?;
            let (page, next) = parse_issues_page(&data)?;
            issues.extend(page);
            match next {
                Some(cursor) => after = Some(cursor),
                None => return Ok((issues, true)),
            }
        }
        Ok((issues, false))
    }

    /// The issues assigned to the key's owner and still to do.
    pub fn mine(&self) -> Result<Vec<Issue>, ApiError> {
        let data = self.call(&mine_request())?;
        Ok(nodes(&data, "/issues/nodes")
            .iter()
            .filter_map(parse_issue)
            .collect())
    }

    /// Changes an issue; returns it as Linear has it now.
    pub fn update(&self, issue_id: &str, input: &Value) -> Result<Issue, ApiError> {
        written(
            &self.call(&update_request(issue_id, input))?,
            "/issueUpdate",
        )
    }

    /// Creates an issue; returns it.
    pub fn create(&self, input: &Value) -> Result<Issue, ApiError> {
        written(&self.call(&create_request(input))?, "/issueCreate")
    }

    /// The projects an issue of this team can be in, by name.
    pub fn team_projects(&self, team_id: &str) -> Result<Vec<Project>, ApiError> {
        let data = self.call(&team_projects_request(team_id))?;
        Ok(parse_projects(nodes(&data, "/team/projects/nodes")))
    }

    /// Moves an issue to a state of its team; returns the state Linear set.
    pub fn move_to(&self, issue_id: &str, state: &WorkflowState) -> Result<IssueState, ApiError> {
        let data = self.call(&move_request(issue_id, &state.id))?;
        if data
            .pointer("/issueUpdate/success")
            .and_then(Value::as_bool)
            != Some(true)
        {
            return Err(ApiError::Graphql(tr!("issueUpdate refusé").into()));
        }
        let text = |pointer: &str, or: &str| {
            data.pointer(pointer)
                .and_then(Value::as_str)
                .unwrap_or(or)
                .to_string()
        };
        Ok(IssueState {
            id: text("/issueUpdate/issue/state/id", &state.id),
            name: text("/issueUpdate/issue/state/name", &state.name),
            kind: text("/issueUpdate/issue/state/type", &state.kind),
            color: look::color(
                data.pointer("/issueUpdate/issue/state/color")
                    .and_then(Value::as_str),
            )
            .unwrap_or_else(|| state.color.clone()),
        })
    }

    pub fn issue(&self, id: &str) -> Result<Issue, ApiError> {
        let data = self.call(&issue_request(id))?;
        data.get("issue")
            .and_then(parse_issue)
            .ok_or_else(|| ApiError::Invalid("issue".into()))
    }

    /// One issue in full.
    pub fn issue_detail(&self, id: &str) -> Result<RawDetail, ApiError> {
        let data = self.call(&detail_request(id))?;
        data.get("issue")
            .and_then(detail::parse)
            .ok_or_else(|| ApiError::Invalid("issue".into()))
    }

    /// Moves a not-started issue to its team's « In Progress », from `known` (the team's
    /// states already read) or from Linear. Returns the new state; `None` when the issue had
    /// started already (a review is never moved back).
    pub fn start(
        &self,
        issue: &Issue,
        known: &[WorkflowState],
    ) -> Result<Option<IssueState>, ApiError> {
        if !issue.state.is_not_started() {
            return Ok(None);
        }
        let read;
        let states = if known.is_empty() {
            read = parse_states(&self.call(&team_states_request(&issue.team.id))?);
            &read
        } else {
            known
        };
        let Some(target) = in_progress_state(states) else {
            return Err(ApiError::Graphql(tr!(
                "l'équipe {0} n'a pas d'état « In Progress »",
                issue.team.key
            )));
        };
        self.move_to(&issue.id, target).map(Some)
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
        assert_eq!(first.state.id, "state-todo");
        assert_eq!(
            first.assignee,
            Some(User {
                id: "user-1".into(),
                name: "Elouan".into(),
                initials: "EB".into(),
                color: "#26b5ce".into(),
            })
        );
        assert_eq!(first.state.color, "#e2e2e2");
        assert_eq!(first.team.color.as_deref(), Some("#5e6ad2"));
        assert_eq!(
            first.project.as_ref().unwrap().color.as_deref(),
            Some("#4cb782")
        );
        assert!(!first.archived);
        assert_eq!(issues[1].assignee, None);
        assert_eq!(first.team.key, "ELO");
        assert_eq!(first.project.as_ref().unwrap().name, "Portail client");
        assert_eq!(
            first.branch_name.as_deref(),
            Some("elouan/elo-142-ajouter-le-scope-studio")
        );
        let labels: Vec<(&str, &str)> = first
            .labels
            .iter()
            .map(|l| (l.name.as_str(), l.color.as_str()))
            .collect();
        assert_eq!(labels, [("claude", "#eb5757"), ("Feature", look::GRAY)]);
        // Linear gave no color: that of a new « started » state.
        assert_eq!(issues[2].state.color, "#f2c94c");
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
    fn asks_for_a_page_as_given() {
        let filter = json!({"state": {"id": {"in": ["state-todo"]}}});
        let sort = json!([{"updatedAt": {"order": "Descending"}}]);
        let request = issues_request(&filter, &sort, 50, Some("c1"));
        assert_eq!(request["operationName"], "MiradorIssues");
        assert_eq!(request["variables"]["filter"], filter);
        assert_eq!(request["variables"]["sort"], sort);
        assert_eq!(request["variables"]["first"], 50);
        assert_eq!(request["variables"]["after"], "c1");
        let query = request["query"].as_str().unwrap();
        assert!(query.contains("...MiradorIssue") && query.contains("fragment MiradorIssue"));
        assert!(query.contains("archivedAt") && query.contains("assignee"));
    }

    #[test]
    fn reads_a_page_then_the_changes() {
        let transport = FakeTransport::default();
        transport.reply("MiradorIssues", 200, ISSUES_PAGE);
        transport.reply("MiradorChanges", 200, ISSUES_PAGE);
        transport.reply("MiradorChanges", 200, ISSUES_LAST_PAGE);
        let client = Client {
            transport: &transport,
            key: "lin_api_test",
        };
        let (issues, next) = client.issues(&json!({}), &json!([]), 50, None).unwrap();
        assert_eq!((issues.len(), next.as_deref()), (4, Some("cursor-2")));
        let (changes, complete) = client.changes("2026-12-10T08:00:00.000Z").unwrap();
        assert_eq!((changes.len(), complete), (5, true));
        let calls = transport.calls.lock().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0].1["key"], "lin_api_test");
        let changes = &calls[1].1["body"];
        assert_eq!(
            changes["variables"]["filter"],
            json!({"updatedAt": {"gt": "2026-12-10T08:00:00.000Z"}})
        );
        assert!(
            changes["query"]
                .as_str()
                .unwrap()
                .contains("includeArchived: true")
        );
        assert_eq!(calls[2].1["body"]["variables"]["after"], "cursor-2");
    }

    #[test]
    fn too_many_changes_say_so() {
        let transport = FakeTransport::default();
        transport.reply("MiradorChanges", 200, ISSUES_PAGE);
        let client = Client {
            transport: &transport,
            key: "k",
        };
        let (_, complete) = client.changes("2026-12-01T00:00:00.000Z").unwrap();
        assert!(!complete, "always one more page");
        assert_eq!(transport.calls.lock().unwrap().len(), CHANGES_PAGES);
    }

    /// Writes every request where `MIRADOR_LINEAR_QUERIES` says, to be checked against Linear's
    /// public schema (`packages/sdk/src/schema.graphql` in their repository).
    #[test]
    #[ignore = "writes a file"]
    fn writes_every_request() {
        let Ok(path) = std::env::var("MIRADOR_LINEAR_QUERIES") else {
            return;
        };
        let any = json!({});
        let requests = [
            issues_request(&any, &any, 1, None),
            changes_request("", None),
            mine_request(),
            issue_request(""),
            detail_request(""),
            viewer_request(),
            catalog_request(),
            team_states_request(""),
            team_projects_request(""),
            move_request("", ""),
            update_request("", &any),
            create_request(&any),
        ];
        std::fs::write(path, json!(requests).to_string()).unwrap();
    }

    #[test]
    fn reads_my_issues_to_do() {
        let transport = FakeTransport::default();
        transport.reply("MiradorMine", 200, ISSUES_LAST_PAGE);
        let client = Client {
            transport: &transport,
            key: "k",
        };
        let mine = client.mine().unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].id, "issue-stu-3");
        let query = mine_request()["query"].as_str().unwrap().to_string();
        assert!(query.contains("isMe") && query.contains("unstarted"));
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
        let moved = client.start(&issues[0], &[]).unwrap().unwrap();
        assert_eq!(
            (moved.id.as_str(), moved.name.as_str(), moved.kind.as_str()),
            ("state-progress", "In Progress", "started")
        );
        let calls = transport.calls.lock().unwrap();
        assert_eq!(calls[0].1["body"]["variables"]["id"], "team-elo");
        assert_eq!(
            calls[1].1["body"]["variables"],
            json!({"id": "issue-142", "stateId": "state-progress"})
        );
        drop(calls);

        // Started already (In Review): never moved back.
        assert_eq!(client.start(&issues[2], &[]).unwrap(), None);
        assert_eq!(transport.calls.lock().unwrap().len(), 2);

        // The team's states already read: no need to ask.
        let known = parse_states(&fixture(TEAM_STATES)["data"]);
        client.start(&issues[0], &known).unwrap();
        assert_eq!(transport.operations().last().unwrap(), "MiradorMoveIssue");
        assert_eq!(transport.calls.lock().unwrap().len(), 3);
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
            ..WorkflowState::default()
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
        assert!(issue.labels.is_empty());
        *transport.offline.lock().unwrap() = true;
        assert!(matches!(client.viewer(), Err(ApiError::Network(_))));
    }

    #[test]
    fn reads_teams_projects_states_labels_and_members() {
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
        assert_eq!(catalog.states.len(), 16);
        let elo: Vec<&str> = catalog
            .states
            .iter()
            .filter(|s| s.team_id == "team-elo")
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(
            elo,
            [
                "Backlog",
                "Todo",
                "In Progress",
                "In Review",
                "Done",
                "Canceled"
            ],
            "in the order of the workflow"
        );
        let labels: Vec<(&str, &str)> = catalog
            .labels
            .iter()
            .map(|l| (l.name.as_str(), l.color.as_str()))
            .collect();
        assert_eq!(
            labels,
            [
                ("Bug", look::GRAY),
                ("claude", "#eb5757"),
                ("Feature", "#bb87fc")
            ],
            "each once"
        );
        assert_eq!(catalog.teams[0].color.as_deref(), Some("#5e6ad2"));
        assert_eq!(catalog.projects[1].color.as_deref(), Some("#4cb782"));
        assert_eq!(catalog.states[0].color, "#bec2c8");
        let users: Vec<&str> = catalog.users.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(users, ["Camille", "Elouan"]);
        assert_eq!(catalog.users[1].initials, "EB");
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
        assert_eq!(client.mine(), Err(ApiError::Unauthorized));
    }
}
