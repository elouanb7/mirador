//! Changing Linear from Mirador, always on the user's click: an issue's state, its priority, who
//! it is assigned to; and a new issue, written by hand or from what a session left to check. A
//! change shows at once, then Linear is told; it is taken back when Linear refuses.

use super::*;
use crate::linear::IssueState;
use crate::linear::filter::{FacetOption, NOBODY};
use serde_json::json;

/// What an issue can be changed to: the menus of its panel and of the new issue's sheet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IssueChoices {
    /// The priorities, `0` (none) first: their ids are Linear's numbers.
    pub priorities: Vec<FacetOption>,
    /// « Sans assignation » ([`NOBODY`]), « Moi », then the members.
    pub assignees: Vec<FacetOption>,
}

/// What the sheet of a new issue offers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewIssueChoices {
    /// Every Linear workspace's, the one to create it in `selected`; none while nothing is read.
    pub teams: Vec<FacetOption>,
    /// Of the team's Linear workspace: « Moi » is `selected`.
    pub choices: IssueChoices,
}

/// An issue to create.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewIssue {
    pub team_id: String,
    pub title: String,
    /// Markdown.
    pub description: String,
    /// Linear's scale, 0 for none.
    pub priority: u8,
    pub project_id: Option<String>,
    /// A member's id; `None`, or [`NOBODY`]: no one.
    pub assignee_id: Option<String>,
}

/// The member an interface named, if it named one: [`NOBODY`] and an empty id are no one.
fn member(id: Option<&str>) -> Option<&str> {
    id.filter(|id| !id.is_empty() && *id != NOBODY)
}

fn not_found() -> String {
    tr!("Issue introuvable : une nouvelle lecture de Linear peut la ramener.").to_string()
}

fn option(id: impl Into<String>, title: impl Into<String>, selected: bool) -> FacetOption {
    FacetOption {
        id: id.into(),
        title: title.into(),
        detail: None,
        section: None,
        color: None,
        initials: None,
        selected,
    }
}

impl Connection {
    /// The menus of an issue of this Linear workspace; `assignee`: a member's id, or no one.
    fn choices(&self, priority: u8, assignee: Option<&str>) -> IssueChoices {
        let priorities = (0..=4)
            .map(|value: u8| {
                let title = board::priority_label(value).unwrap_or(tr!("Sans priorité"));
                option(value.to_string(), title, value == priority)
            })
            .collect();
        let me = self.viewer_id.as_deref();
        let mut assignees = vec![option(NOBODY, tr!("Sans assignation"), assignee.is_none())];
        let (mine, others): (Vec<_>, Vec<_>) = self
            .catalog
            .users
            .iter()
            .partition(|user| Some(user.id.as_str()) == me);
        assignees.extend(mine.into_iter().chain(others).map(|user| {
            let is_me = Some(user.id.as_str()) == me;
            let title = if is_me {
                tr!("Moi").to_string()
            } else {
                user.name.clone()
            };
            FacetOption {
                color: Some(user.color.clone()),
                initials: Some(user.initials.clone()),
                ..option(&user.id, title, assignee == Some(user.id.as_str()))
            }
        }));
        IssueChoices {
            priorities,
            assignees,
        }
    }
}

impl LinearService {
    /// An issue already read, to change or to launch.
    pub(super) fn issue_to_change(&self, issue_id: &str) -> Result<Issue, String> {
        self.known_issue(issue_id, None).ok_or_else(not_found)
    }

    /// The same, with the key of its Linear workspace.
    fn issue_and_key(&self, issue_id: &str) -> Result<(Issue, String), String> {
        let state = self.lock();
        let issue = state.issue(issue_id, None).cloned().ok_or_else(not_found)?;
        let key = state
            .connection_of(&issue)
            .map(|c| c.saved.key.clone())
            .ok_or_else(|| {
                tr!("Aucune clé pour le workspace Linear de cette issue.").to_string()
            })?;
        Ok((issue, key))
    }

    /// Changes an issue wherever it is shown.
    fn show_change(&self, issue_id: &str, change: impl Fn(&mut Issue)) {
        self.lock().change(issue_id, change);
        self.store.notify();
    }

    /// An issue dropped in another column ([`columns::key`]): it moves there at once, then
    /// Linear is told (its team's state of that name); back where it was if Linear refuses.
    /// Blocks on the network: never on the interface's thread. The error is the sentence to
    /// show.
    pub fn move_issue(&self, issue_id: &str, column: &str) -> Result<(), String> {
        let (issue, key) = self.issue_and_key(issue_id)?;
        let states = self.states_of(&issue);
        let target = columns::state_for(&states, &issue.team.id, column)
            .cloned()
            .ok_or_else(|| {
                tr!(
                    "L'équipe {0} n'a pas cet état : {1} reste en {2}.",
                    issue.team.name,
                    issue.identifier,
                    issue.state.name
                )
            })?;
        if target.id == issue.state.id || columns::key_of(&issue.state) == column {
            return Ok(());
        }
        let put_in = |state: IssueState| {
            self.show_change(&issue.id, move |issue| issue.state = state.clone());
        };
        put_in(target.issue_state());
        match self.client(&key).move_to(&issue.id, &target) {
            Ok(state) => {
                put_in(state);
                Ok(())
            }
            Err(error) => {
                put_in(issue.state.clone());
                Err(tr!(
                    "{0} reste en {1} : {2}",
                    issue.identifier,
                    issue.state.name,
                    error
                ))
            }
        }
    }

    /// Another priority (Linear's scale, 0 for none). Blocks on the network.
    pub fn set_priority(&self, issue_id: &str, priority: u8) -> Result<(), String> {
        let priority = if priority > 4 { 0 } else { priority };
        let (issue, key) = self.issue_and_key(issue_id)?;
        if issue.priority == priority {
            return Ok(());
        }
        self.show_change(&issue.id, |issue| issue.priority = priority);
        self.tell(&issue, &key, &json!({ "priority": priority }))
    }

    /// Assigns an issue to a member, or to no one (`None`, [`NOBODY`]). Blocks on the network.
    pub fn assign(&self, issue_id: &str, user_id: Option<&str>) -> Result<(), String> {
        let user_id = member(user_id);
        let (issue, key) = self.issue_and_key(issue_id)?;
        if issue.assignee.as_ref().map(|u| u.id.as_str()) == user_id {
            return Ok(());
        }
        let user = {
            let state = self.lock();
            let members = state.connection_of(&issue).map(|c| &c.catalog.users);
            user_id.and_then(|id| members?.iter().find(|u| u.id == id).cloned())
        };
        self.show_change(&issue.id, |issue| issue.assignee = user.clone());
        // `null` takes the person off.
        self.tell(&issue, &key, &json!({ "assigneeId": user_id }))
    }

    /// Tells Linear what was just shown; `issue` is as it was before, put back if Linear refuses.
    fn tell(&self, issue: &Issue, key: &str, input: &Value) -> Result<(), String> {
        match self.client(key).update(&issue.id, input) {
            Ok(mut updated) => {
                updated.organization = issue.organization.clone();
                // The filters may not keep it any more.
                self.refresh_issue(key, &updated);
                self.show_change(&issue.id, |shown| *shown = updated.clone());
                Ok(())
            }
            Err(error) => {
                self.show_change(&issue.id, |shown| *shown = issue.clone());
                Err(tr!("{0} n'a pas changé : {1}", issue.identifier, error))
            }
        }
    }

    /// The menus of an issue already read. No network.
    pub fn issue_choices(&self, issue_id: &str) -> Result<IssueChoices, String> {
        let state = self.lock();
        let issue = state.issue(issue_id, None).ok_or_else(not_found)?;
        let assignee = issue.assignee.as_ref().map(|u| u.id.as_str());
        Ok(state
            .connection_of(issue)
            .map(|c| c.choices(issue.priority, assignee))
            .unwrap_or_default())
    }

    /// What the sheet of a new issue offers, for `team_id` once picked; else the team of the
    /// Mirador workspace it is about, else the only one the page is filtered on, else the first.
    /// No network.
    pub fn new_issue_choices(
        &self,
        workspace_id: Option<i64>,
        team_id: Option<&str>,
    ) -> Result<NewIssueChoices, String> {
        let (workspaces, routes) = self.registry()?;
        let targets = routing::targets(&workspaces, &routes);
        let target = targets
            .iter()
            .find(|t| Some(t.workspace.id) == workspace_id);
        let state = self.lock();
        let several = state.connections().len() > 1;
        let all = || {
            state
                .connections()
                .iter()
                .flat_map(|c| c.catalog.teams.iter().map(move |team| (c, team)))
        };
        let of_target = || {
            let target = target?;
            all().find(|(connection, team)| {
                let named = |name: &String| {
                    team.key.eq_ignore_ascii_case(name) || team.name.eq_ignore_ascii_case(name)
                };
                let organization = target.organization.as_deref();
                (organization.is_some() || target.team.is_some())
                    && organization.is_none_or(|id| connection.id() == id)
                    && target.team.as_ref().is_none_or(named)
            })
        };
        let of_page = || match state.shown.filter.teams.as_slice() {
            [only] => all().find(|(_, team)| &team.id == only),
            _ => None,
        };
        let picked = team_id
            .and_then(|id| all().find(|(_, team)| team.id == id))
            .or_else(of_target)
            .or_else(of_page)
            .or_else(|| all().next());
        let Some((connection, picked)) = picked else {
            return Ok(NewIssueChoices::default());
        };
        Ok(NewIssueChoices {
            teams: all()
                .map(|(connection, team)| FacetOption {
                    detail: Some(team.key.clone()),
                    section: several.then(|| connection.name()),
                    color: team.color.clone(),
                    ..option(
                        &team.id,
                        if team.name.is_empty() {
                            &team.key
                        } else {
                            &team.name
                        },
                        team.id == picked.id,
                    )
                })
                .collect(),
            choices: connection.choices(0, connection.viewer_id.as_deref()),
        })
    }

    /// The projects a new issue of this team can go in, the one linked to the Mirador workspace
    /// it is about `selected`. Blocks on the network.
    pub fn new_issue_projects(
        &self,
        team_id: &str,
        workspace_id: Option<i64>,
    ) -> Result<Vec<FacetOption>, String> {
        let key = self.key_of_team(team_id)?;
        let linked = match workspace_id {
            Some(id) => self.route(id)?.project,
            None => None,
        };
        let projects = self
            .client(&key)
            .team_projects(team_id)
            .map_err(|e| e.to_string())?;
        Ok(projects
            .into_iter()
            .map(|project| FacetOption {
                color: project.color,
                ..option(
                    &project.id,
                    &project.name,
                    linked.as_ref().is_some_and(|linked| {
                        project.name.eq_ignore_ascii_case(linked.trim()) || &project.id == linked
                    }),
                )
            })
            .collect())
    }

    fn key_of_team(&self, team_id: &str) -> Result<String, String> {
        self.lock()
            .connections()
            .iter()
            .find(|c| c.catalog.teams.iter().any(|t| t.id == team_id))
            .map(|c| c.saved.key.clone())
            .ok_or_else(|| tr!("Équipe Linear introuvable.").to_string())
    }

    /// Creates an issue and shows it. Blocks on the network. The state is the team's own default.
    pub fn create_issue(&self, new: &NewIssue, now: i64) -> Result<Card, String> {
        let title = new.title.trim();
        if title.is_empty() {
            return Err(tr!("Un titre est nécessaire pour créer l'issue.").to_string());
        }
        let key = self.key_of_team(&new.team_id)?;
        let mut input = json!({ "teamId": new.team_id, "title": title });
        let description = new.description.trim();
        if !description.is_empty() {
            input["description"] = json!(description);
        }
        if (1..=4).contains(&new.priority) {
            input["priority"] = json!(new.priority);
        }
        if let Some(project) = &new.project_id {
            input["projectId"] = json!(project);
        }
        if let Some(assignee) = member(new.assignee_id.as_deref()) {
            input["assigneeId"] = json!(assignee);
        }
        let mut issue = self
            .client(&key)
            .create(&input)
            .map_err(|error| tr!("Issue non créée : {0}", error))?;
        {
            let mut guard = self.lock();
            let state = &mut *guard;
            let filter = filter::effective(&state.shown.filter, &state.sources());
            let search = Search::parse(&state.shown.search);
            if let Some(connection) = state.connection_mut(&key) {
                issue.organization = connection.saved.organization.clone();
                let is_mine =
                    issue.assignee.as_ref().map(|u| &u.id) == connection.viewer_id.as_ref();
                if is_mine && issue.assignee.is_some() {
                    connection.mine.push(issue.clone());
                }
                let kept = connection.keeps(&issue, &filter, search.as_ref());
                connection.place(issue.clone(), kept);
            }
            state.keep_extra(issue.clone());
        }
        self.store.notify();
        self.card_of(&issue, now)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::linear::api::tests::{AUTH_ERROR, FakeTransport, ISSUES_LAST_PAGE, fixture};

    /// STU-3 as Linear gives it back after `payload`'s mutation, with `changes`.
    fn written(payload: &str, changes: Value) -> String {
        let mut issue = fixture(ISSUES_LAST_PAGE)
            .pointer("/data/issues/nodes/0")
            .cloned()
            .unwrap();
        for (name, value) in changes.as_object().unwrap() {
            issue[name] = value.clone();
        }
        json!({"data": {payload: {"success": true, "issue": issue}}}).to_string()
    }

    fn last_input(transport: &FakeTransport) -> Value {
        let calls = transport.calls.lock().unwrap();
        calls.last().unwrap().1["body"]["variables"].clone()
    }

    fn selected(options: &[FacetOption]) -> Vec<&str> {
        options
            .iter()
            .filter(|o| o.selected)
            .map(|o| o.title.as_str())
            .collect()
    }

    #[test]
    fn a_priority_changes_at_once_and_back_if_linear_refuses() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let choices = service.issue_choices("issue-stu-3").unwrap();
        assert_eq!(selected(&choices.priorities), ["Moyenne"]);
        assert_eq!(choices.priorities[0].title, "Sans priorité");

        transport.reply(
            "MiradorUpdateIssue",
            200,
            &written(
                "issueUpdate",
                json!({"priority": 1, "updatedAt": "2026-12-08T10:00:00.000Z"}),
            ),
        );
        service.set_priority("issue-stu-3", 1).unwrap();
        assert_eq!(
            last_input(&transport),
            json!({"id": "issue-stu-3", "input": {"priority": 1}})
        );
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert!(column(&board, "Todo").cards[0].urgent);

        only(&transport, "MiradorUpdateIssue", 401, AUTH_ERROR);
        let error = service.set_priority("issue-stu-3", 4).unwrap_err();
        assert!(error.starts_with("STU-3 n'a pas changé : "), "{error}");
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert!(column(&board, "Todo").cards[0].urgent);
        // The same again: Linear is not asked.
        let before = asked(&transport, "MiradorUpdateIssue");
        service.set_priority("issue-stu-3", 1).unwrap();
        assert_eq!(asked(&transport, "MiradorUpdateIssue"), before);
    }

    #[test]
    fn an_issue_is_assigned_then_freed() {
        let (service, transport, _, _) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let choices = service.issue_choices("issue-stu-3").unwrap();
        let titles: Vec<&str> = choices.assignees.iter().map(|a| a.title.as_str()).collect();
        assert_eq!(titles, ["Sans assignation", "Moi", "Camille"]);
        assert_eq!(selected(&choices.assignees), ["Sans assignation"]);

        let camille = json!({"id": "user-2", "name": "Camille"});
        transport.reply(
            "MiradorUpdateIssue",
            200,
            &written("issueUpdate", json!({"assignee": camille})),
        );
        service.assign("issue-stu-3", Some("user-2")).unwrap();
        assert_eq!(
            last_input(&transport)["input"],
            json!({"assigneeId": "user-2"})
        );
        let choices = service.issue_choices("issue-stu-3").unwrap();
        assert_eq!(selected(&choices.assignees), ["Camille"]);
        assert!(
            service.assigned(NOW).unwrap().is_empty(),
            "no longer the user's to launch"
        );

        only(
            &transport,
            "MiradorUpdateIssue",
            200,
            &written("issueUpdate", json!({"assignee": null})),
        );
        service.assign("issue-stu-3", Some(NOBODY)).unwrap();
        assert_eq!(last_input(&transport)["input"], json!({"assigneeId": null}));
        let choices = service.issue_choices("issue-stu-3").unwrap();
        assert_eq!(selected(&choices.assignees), ["Sans assignation"]);
    }

    #[test]
    fn an_empty_id_is_no_member() {
        assert_eq!(member(Some("user-1")), Some("user-1"));
        for nobody in [None, Some(""), Some(NOBODY)] {
            assert_eq!(member(nobody), None);
        }
    }

    #[test]
    fn a_new_issue_goes_to_the_team_of_its_workspace() {
        let (service, transport, access, workspace) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        // Linked to a project only: the first team, by name.
        let choices = service.new_issue_choices(Some(workspace), None).unwrap();
        assert_eq!(selected(&choices.teams), ["Elouan"]);
        service
            .set_route(&Route {
                workspace_id: workspace,
                organization: Some("org-atelier".into()),
                team: Some("STU".into()),
                project: Some("Portail client".into()),
                label: None,
            })
            .unwrap();
        let choices = service.new_issue_choices(Some(workspace), None).unwrap();
        assert_eq!(selected(&choices.teams), ["Studio"]);
        assert_eq!(selected(&choices.choices.assignees), ["Moi"]);
        assert_eq!(selected(&choices.choices.priorities), ["Sans priorité"]);
        let picked = service
            .new_issue_choices(Some(workspace), Some("team-jal"))
            .unwrap();
        assert_eq!(selected(&picked.teams), ["Jalon"]);

        transport.reply(
            "MiradorTeamProjects",
            200,
            r#"{"data": {"team": {"projects": {"nodes": [{"id": "project-portail", "name": "Portail client"}, {"id": "project-app", "name": "App"}]}}}}"#,
        );
        let projects = service
            .new_issue_projects("team-stu", Some(workspace))
            .unwrap();
        assert_eq!(projects[0].title, "App");
        assert_eq!(selected(&projects), ["Portail client"]);

        transport.reply(
            "MiradorCreateIssue",
            200,
            &written(
                "issueCreate",
                json!({
                    "id": "issue-stu-4", "identifier": "STU-4", "title": "Vérifier l'export",
                    "assignee": {"id": "user-1", "name": "Elouan"}, "labels": {"nodes": []},
                }),
            ),
        );
        let notices = access.notices.load(std::sync::atomic::Ordering::SeqCst);
        let new = NewIssue {
            team_id: "team-stu".into(),
            title: "  Vérifier l'export ".into(),
            description: "Ouvrir la page.".into(),
            priority: 0,
            project_id: Some("project-portail".into()),
            assignee_id: Some("user-1".into()),
        };
        let card = service.create_issue(&new, NOW).unwrap();
        assert_eq!(card.identifier, "STU-4");
        assert_eq!(card.workspace_id, Some(workspace));
        assert_eq!(
            last_input(&transport)["input"],
            json!({
                "teamId": "team-stu", "title": "Vérifier l'export",
                "description": "Ouvrir la page.", "projectId": "project-portail",
                "assigneeId": "user-1",
            })
        );
        assert!(access.notices.load(std::sync::atomic::Ordering::SeqCst) > notices);
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert!(identifiers(&board, "Todo").contains(&"STU-4".to_string()));
        assert_eq!(service.assigned(NOW).unwrap().len(), 2);
    }

    #[test]
    fn an_issue_linear_refuses_is_not_shown() {
        let (service, transport, _, _) = setup(Some("k"));
        // Nothing read: no team to offer, and none to create in.
        assert_eq!(
            service.new_issue_choices(None, None).unwrap(),
            NewIssueChoices::default()
        );
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let new = |title: &str| NewIssue {
            team_id: "team-stu".into(),
            title: title.into(),
            ..NewIssue::default()
        };
        let before = transport.operations().len();
        assert!(service.create_issue(&new("  "), NOW).is_err());
        assert_eq!(transport.operations().len(), before);
        transport.reply(
            "MiradorCreateIssue",
            200,
            r#"{"data": {"issueCreate": {"success": false}}}"#,
        );
        let error = service.create_issue(&new("Titre"), NOW).unwrap_err();
        assert!(error.starts_with("Issue non créée : "), "{error}");
        let board = service.board(&Shown::default(), NOW).unwrap();
        assert_eq!(identifiers(&board, "Todo"), ["STU-3"]);
    }
}
