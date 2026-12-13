//! Which workspace an issue goes to (cahier des charges, « Routage vers un workspace »): the one
//! linked to its Linear project, then to its team, then to its whole Linear workspace, then the
//! keywords of the title. Nothing matches: the issue stays in « À lancer » and the user picks the
//! workspace.
//!
//! What a workspace is linked to narrows: a Linear workspace, one of its teams, a project. An
//! issue must match all of it. A workspace only receives the issues carrying its label
//! (« claude » unless it sets another one); an issue without any of the labels, opened in the
//! embedded Linear, follows the links all the same. An issue launched from Mirador stays in the
//! workspace it was launched in.

use super::{DEFAULT_LABEL, Issue, Link, Route};
use crate::model::Workspace;
use crate::picker;

/// A workspace with its Linear settings resolved: what the user set on its page, else its
/// `mirador.json`, else the default label.
#[derive(Debug, Clone, PartialEq)]
pub struct Target<'a> {
    pub workspace: &'a Workspace,
    /// The Linear workspace's id; `None`: any.
    pub organization: Option<String>,
    /// Team key (« ELO ») or name.
    pub team: Option<String>,
    /// Project name or id.
    pub project: Option<String>,
    pub label: String,
}

/// The workspaces as routing sees them, in the registry's order (most recently opened first:
/// it breaks ties between keywords).
pub fn targets<'a>(workspaces: &'a [Workspace], routes: &[Route]) -> Vec<Target<'a>> {
    workspaces
        .iter()
        .map(|workspace| {
            let route = routes.iter().find(|r| r.workspace_id == workspace.id);
            let set = |value: Option<&String>| {
                value
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
            };
            let organization = set(route.and_then(|r| r.organization.as_ref()));
            let team = set(route.and_then(|r| r.team.as_ref()));
            let project = set(route.and_then(|r| r.project.as_ref()));
            // What the user linked replaces the manifest's team, whole.
            let linked = organization.is_some() || team.is_some() || project.is_some();
            Target {
                workspace,
                organization,
                team: team.or_else(|| set(workspace.linear_team.as_ref()).filter(|_| !linked)),
                project,
                label: set(route.and_then(|r| r.label.as_ref()))
                    .or_else(|| set(workspace.linear_label.as_ref()))
                    .unwrap_or_else(|| DEFAULT_LABEL.to_string()),
            }
        })
        .collect()
}

/// The labels to ask Linear for: the default one, then each workspace's, without duplicates
/// (case ignored).
pub fn labels(targets: &[Target]) -> Vec<String> {
    let mut labels = vec![DEFAULT_LABEL.to_string()];
    for target in targets {
        if !labels.iter().any(|l| l.eq_ignore_ascii_case(&target.label)) {
            labels.push(target.label.clone());
        }
    }
    labels
}

/// Why an issue went to its workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Launched from Mirador in this workspace.
    Launched,
    Project,
    Team,
    /// Linked to the whole Linear workspace.
    Organization,
    Keywords,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Routing {
    pub workspace_id: Option<i64>,
    pub reason: Option<Reason>,
    /// Without a workspace: the likeliest ones (at most three), for the user's choice.
    pub candidates: Vec<i64>,
}

impl Routing {
    fn to(workspace_id: i64, reason: Reason) -> Self {
        Self {
            workspace_id: Some(workspace_id),
            reason: Some(reason),
            candidates: Vec::new(),
        }
    }
}

/// How the interface says why: « Projet Portail client », « Équipe ELO ».
pub fn reason_label(reason: Reason, issue: &Issue) -> String {
    match reason {
        Reason::Launched => tr!("Lancée depuis Mirador").to_string(),
        Reason::Project => match &issue.project {
            Some(project) => tr!("Projet {0}", project.name),
            None => tr!("Projet Linear").to_string(),
        },
        Reason::Team => tr!("Équipe {0}", issue.team.key),
        Reason::Organization => match &issue.organization {
            Some(organization) => tr!("Workspace Linear {0}", organization.name),
            None => tr!("Workspace Linear").to_string(),
        },
        Reason::Keywords => tr!("Mots-clés du titre").to_string(),
    }
}

pub fn route(issue: &Issue, targets: &[Target], link: Option<&Link>) -> Routing {
    let launched_in = link
        .and_then(|l| l.workspace_id)
        .filter(|id| targets.iter().any(|t| t.workspace.id == *id));
    if let Some(id) = launched_in {
        return Routing::to(id, Reason::Launched);
    }
    // A workspace linked to another Linear workspace takes nothing from this one, not even by
    // keywords.
    let open: Vec<&Target> = targets
        .iter()
        .filter(|t| in_organization(issue, t.organization.as_deref()))
        .collect();
    let mut pool: Vec<&Target> = open
        .iter()
        .copied()
        .filter(|t| has_label(issue, &t.label))
        .collect();
    if !targets.iter().any(|t| has_label(issue, &t.label)) {
        pool = open;
    }

    for reason in [Reason::Project, Reason::Team, Reason::Organization] {
        let linked: Vec<&Target> = pool
            .iter()
            .copied()
            .filter(|t| t.link() == Some(reason) && t.takes(issue))
            .collect();
        if linked.is_empty() {
            continue;
        }
        if let Some(id) = single(issue, &linked) {
            return Routing::to(id, reason);
        }
        // Several workspaces share the link: the keywords decide among them only.
        pool = linked;
        break;
    }
    let workspaces: Vec<Workspace> = pool.iter().map(|t| t.workspace.clone()).collect();
    let suggestion = picker::suggest_by_keywords(&issue.title, &workspaces);
    match suggestion.chosen {
        Some(id) => Routing::to(id, Reason::Keywords),
        None => Routing {
            workspace_id: None,
            reason: None,
            candidates: suggestion
                .candidates
                .into_iter()
                .take(picker::CHOICES)
                .collect(),
        },
    }
}

/// One workspace, or the keywords' clear pick among several; `None` when it stays ambiguous.
fn single(issue: &Issue, pool: &[&Target]) -> Option<i64> {
    match pool {
        [] => None,
        [only] => Some(only.workspace.id),
        several => {
            let workspaces: Vec<Workspace> = several.iter().map(|t| t.workspace.clone()).collect();
            picker::suggest_by_keywords(&issue.title, &workspaces).chosen
        }
    }
}

pub fn has_label(issue: &Issue, label: &str) -> bool {
    issue
        .labels
        .iter()
        .any(|l| l.trim().eq_ignore_ascii_case(label.trim()))
}

impl Target<'_> {
    /// The narrowest thing the workspace is linked to.
    fn link(&self) -> Option<Reason> {
        if self.project.is_some() {
            Some(Reason::Project)
        } else if self.team.is_some() {
            Some(Reason::Team)
        } else if self.organization.is_some() {
            Some(Reason::Organization)
        } else {
            None
        }
    }

    /// The issue matches everything the workspace is linked to.
    fn takes(&self, issue: &Issue) -> bool {
        in_organization(issue, self.organization.as_deref())
            && self.team.as_deref().is_none_or(|t| team_matches(issue, t))
            && self
                .project
                .as_deref()
                .is_none_or(|p| project_matches(issue, p))
    }
}

/// Not refused: the target is open to any Linear workspace, or to the issue's (an issue whose
/// Linear workspace is not known yet passes).
fn in_organization(issue: &Issue, organization: Option<&str>) -> bool {
    match (organization, &issue.organization) {
        (Some(wanted), Some(read)) => read.id == wanted,
        _ => true,
    }
}

fn project_matches(issue: &Issue, project: &str) -> bool {
    issue.project.as_ref().is_some_and(|p| {
        p.name.trim().eq_ignore_ascii_case(project.trim()) || p.id == project.trim()
    })
}

fn team_matches(issue: &Issue, team: &str) -> bool {
    let team = team.trim();
    issue.team.key.eq_ignore_ascii_case(team)
        || issue.team.name.trim().eq_ignore_ascii_case(team)
        || issue.team.id == team
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::linear::api::{self, tests::fixture};
    use crate::model::WorkspaceStatus;
    use std::path::PathBuf;

    pub fn workspace(id: i64, name: &str, keywords: &[&str], team: Option<&str>) -> Workspace {
        Workspace {
            id,
            key: format!("/code/{id}"),
            name: name.into(),
            client: None,
            folders: vec![PathBuf::from(format!("/code/{id}"))],
            code_workspace: None,
            keywords: keywords.iter().map(|k| k.to_string()).collect(),
            description: None,
            linear_team: team.map(str::to_string),
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Validated,
            sources: vec![],
            pinned: false,
            tags: Vec::new(),
        }
    }

    /// ELO-142 (project Portail client), ELO-143 (« borne »), JAL-12 (label « Claude »),
    /// MIR-7, STU-3 (project Portail client, team STU).
    pub fn issues() -> Vec<Issue> {
        let mut all = Vec::new();
        for page in [api::tests::ISSUES_PAGE, api::tests::ISSUES_LAST_PAGE] {
            let data = api::check(200, fixture(page)).unwrap();
            all.extend(api::parse_issues_page(&data).unwrap().0);
        }
        all
    }

    pub fn registry() -> Vec<Workspace> {
        vec![
            workspace(1, "Portail client", &["portail", "oidc"], None),
            workspace(2, "Bornes interactives", &["borne", "kiosk"], None),
            workspace(3, "Mirador", &["mirador"], Some("MIR")),
            workspace(4, "Jalon", &["jalon"], None),
        ]
    }

    fn routes() -> Vec<Route> {
        vec![
            Route {
                workspace_id: 1,
                project: Some("portail client".into()),
                ..Route::default()
            },
            Route {
                workspace_id: 4,
                team: Some(" jal ".into()),
                ..Route::default()
            },
        ]
    }

    fn find<'a>(issues: &'a [Issue], identifier: &str) -> &'a Issue {
        issues.iter().find(|i| i.identifier == identifier).unwrap()
    }

    #[test]
    fn project_then_team_then_keywords() {
        let workspaces = registry();
        let targets = targets(&workspaces, &routes());
        let issues = issues();
        let routed = |identifier: &str| route(find(&issues, identifier), &targets, None);

        assert_eq!(routed("ELO-142"), Routing::to(1, Reason::Project));
        assert_eq!(routed("STU-3"), Routing::to(1, Reason::Project));
        // Team set on the page (case and spaces ignored), and team from mirador.json.
        assert_eq!(routed("JAL-12"), Routing::to(4, Reason::Team));
        assert_eq!(routed("MIR-7"), Routing::to(3, Reason::Team));
        assert_eq!(routed("ELO-143"), Routing::to(2, Reason::Keywords));
        assert_eq!(
            reason_label(Reason::Project, find(&issues, "ELO-142")),
            "Projet Portail client"
        );
        assert_eq!(
            reason_label(Reason::Team, find(&issues, "JAL-12")),
            "Équipe JAL"
        );
    }

    #[test]
    fn nothing_matches_leaves_a_choice() {
        let workspaces = registry();
        let targets = targets(&workspaces, &[]);
        let issues = issues();
        let routing = route(find(&issues, "ELO-142"), &targets, None);
        // « portail » is a keyword of workspace 1: the title alone routes it.
        assert_eq!(routing, Routing::to(1, Reason::Keywords));
        let mut vague = find(&issues, "ELO-142").clone();
        vague.title = "Mettre à jour les dépendances".into();
        let routing = route(&vague, &targets, None);
        assert_eq!(routing.workspace_id, None);
        assert_eq!(routing.candidates.len(), 3);
    }

    #[test]
    fn a_launched_issue_stays_where_it_was_launched() {
        let workspaces = registry();
        let targets = targets(&workspaces, &routes());
        let issues = issues();
        let link = Link {
            issue_id: "issue-142".into(),
            identifier: "ELO-142".into(),
            workspace_id: Some(2),
            session_id: None,
            launched_at: 0,
            linked_at: None,
        };
        assert_eq!(
            route(find(&issues, "ELO-142"), &targets, Some(&link)),
            Routing::to(2, Reason::Launched)
        );
        // The workspace is gone (set aside): routing as usual.
        let gone = Link {
            workspace_id: Some(42),
            ..link
        };
        assert_eq!(
            route(find(&issues, "ELO-142"), &targets, Some(&gone)),
            Routing::to(1, Reason::Project)
        );
    }

    #[test]
    fn a_workspace_only_takes_issues_with_its_label() {
        let workspaces = registry();
        let mut own = routes();
        own.push(Route {
            workspace_id: 3,
            label: Some("ia".into()),
            ..Route::default()
        });
        let targets = targets(&workspaces, &own);
        assert_eq!(labels(&targets), ["claude", "ia"]);
        let issues = issues();
        // MIR-7 carries « claude », not « ia »: workspace 3 does not take it.
        let routing = route(find(&issues, "MIR-7"), &targets, None);
        assert_ne!(routing.workspace_id, Some(3));
    }

    #[test]
    fn a_project_narrows_a_team_and_replaces_the_manifest() {
        let workspaces = vec![
            workspace(1, "Portail", &[], Some("ELO")),
            workspace(2, "Reste", &[], Some("ELO")),
        ];
        let routes = vec![Route {
            workspace_id: 1,
            project: Some("Portail client".into()),
            ..Route::default()
        }];
        let targets = targets(&workspaces, &routes);
        assert_eq!(targets[0].team, None, "the user's link replaces it");
        let issues = issues();
        let routed = |identifier: &str| route(find(&issues, identifier), &targets, None);
        // Both could take it: the narrower link wins.
        assert_eq!(routed("ELO-142"), Routing::to(1, Reason::Project));
        assert_eq!(routed("ELO-143"), Routing::to(2, Reason::Team));
    }

    #[test]
    fn an_issue_without_the_label_follows_the_links() {
        let workspaces = registry();
        let targets = targets(&workspaces, &routes());
        let mut issue = find(&issues(), "JAL-12").clone();
        issue.labels.clear();
        assert_eq!(route(&issue, &targets, None), Routing::to(4, Reason::Team));
    }

    #[test]
    fn several_workspaces_on_one_team_let_the_keywords_decide() {
        let workspaces = vec![
            workspace(1, "Portail client", &["portail"], Some("ELO")),
            workspace(2, "Bornes interactives", &["borne"], Some("ELO")),
        ];
        let targets = targets(&workspaces, &[]);
        let issues = issues();
        assert_eq!(
            route(find(&issues, "ELO-143"), &targets, None),
            Routing::to(2, Reason::Team)
        );
        let mut vague = find(&issues, "ELO-143").clone();
        vague.title = "Mettre à jour les dépendances".into();
        let routing = route(&vague, &targets, None);
        assert_eq!(routing.workspace_id, None);
        assert_eq!(routing.candidates, [1, 2]);
    }
}
