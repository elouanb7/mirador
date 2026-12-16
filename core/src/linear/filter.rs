//! The Linear page's filters (Linear workspace, team, project, label, assignee: several of each)
//! and its order. The interface keeps what was chosen and hands it back; the options and their
//! words are worked out here, from what Linear knows (its teams, projects, labels, members), and
//! Linear is asked for the issues they keep: a column is read a page at a time.
//!
//! Within a filter the choices add up (one team or the other); filters narrow each other: a team
//! of a Linear workspace filtered out is neither offered nor applied.

use super::api::Catalog;
use super::look;
use super::search::Search;
use super::{Issue, Organization, User};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// « Sans projet », among the projects.
pub const NO_PROJECT: &str = "none";
/// « Sans label », among the labels.
pub const NO_LABEL: &str = "none";
/// « Moi », among the assignees: the owner of each Linear workspace's key.
pub const ME: &str = "me";
/// « Sans assignation », among the assignees.
pub const NOBODY: &str = "none";

/// Linear's ids (a label by its name, case ignored); empty: all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub organizations: Vec<String>,
    pub teams: Vec<String>,
    /// [`NO_PROJECT`] for the issues without one.
    pub projects: Vec<String>,
    /// [`NO_LABEL`] for the issues without any.
    pub labels: Vec<String>,
    /// [`ME`], [`NOBODY`], members' ids.
    pub assignees: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    /// Most recently changed in Linear first.
    #[default]
    Updated,
    /// Urgent first, without priority last.
    Priority,
    /// Soonest first, without a due date last.
    DueDate,
    /// By team name.
    Team,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Updated, Sort::Priority, Sort::DueDate, Sort::Team];

    pub fn title(self) -> &'static str {
        match self {
            Self::Updated => tr!("Dernière modification"),
            Self::Priority => tr!("Priorité"),
            Self::DueDate => tr!("Échéance"),
            Self::Team => tr!("Équipe"),
        }
    }

    /// Linear's `[IssueSortInput!]`: the same order, so that the next page follows on.
    pub fn input(self) -> Value {
        let updated = json!({ "updatedAt": { "order": "Descending" } });
        match self {
            Self::Updated => json!([updated]),
            Self::Priority => json!([{ "priority": { "order": "Ascending" } }, updated]),
            Self::DueDate => {
                json!([{ "dueDate": { "order": "Ascending", "nulls": "last" } }, updated])
            }
            Self::Team => json!([{ "team": { "order": "Ascending" } }, updated]),
        }
    }
}

/// Sorts in place, as Linear does with [`Sort::input`]; equal issues stay in the order of their
/// last change.
pub fn sort(issues: &mut [Issue], by: Sort) {
    issues.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    match by {
        Sort::Updated => {}
        Sort::Priority => issues.sort_by_key(|i| if i.priority == 0 { 5 } else { i.priority }),
        Sort::DueDate => issues.sort_by_key(|i| (i.due_date.is_none(), i.due_date.clone())),
        Sort::Team => {
            issues.sort_by_cached_key(|i| (i.team.name.to_lowercase(), i.team.id.clone()))
        }
    }
}

/// What was read in a Linear workspace besides its issues.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub organization: Organization,
    pub catalog: Catalog,
    /// The key's owner, « Moi »; `None` while Linear has not said who.
    pub viewer_id: Option<String>,
}

impl Source {
    fn viewer(&self) -> Option<&User> {
        let id = self.viewer_id.as_ref()?;
        self.catalog.users.iter().find(|u| &u.id == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacetKind {
    Organization,
    Team,
    Project,
    Label,
    Assignee,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacetOption {
    pub id: String,
    /// « Produit », « Portail client », « Sans projet », « Moi ».
    pub title: String,
    /// A team's key, « ELO ».
    pub detail: Option<String>,
    /// The Linear workspace it belongs to, when several are read.
    pub section: Option<String>,
    /// A label's, a team's, a project's, a person's, `#rrggbb`.
    pub color: Option<String>,
    /// A person's, « CD ».
    pub initials: Option<String>,
    pub selected: bool,
}

/// A filter as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facet {
    pub kind: FacetKind,
    /// « Équipe ».
    pub title: String,
    /// On the button: « Toutes les équipes », « Produit », « 2 équipes ».
    pub label: String,
    /// Something is chosen.
    pub active: bool,
    pub options: Vec<FacetOption>,
}

/// An option being built.
#[derive(Default)]
struct Seen {
    title: String,
    detail: Option<String>,
    section: Option<String>,
    color: Option<String>,
    initials: Option<String>,
}

/// The filter as it applies: an id that no Linear workspace read knows any more (a team deleted,
/// a key removed) is dropped rather than hiding everything.
pub fn effective(filter: &Filter, sources: &[Source]) -> Filter {
    let catalogs = || sources.iter().map(|s| &s.catalog);
    let known_team = |id: &String| catalogs().any(|c| c.teams.iter().any(|t| &t.id == id));
    let known_project = |id: &String| {
        id == NO_PROJECT || catalogs().any(|c| c.projects.iter().any(|p| &p.id == id))
    };
    let known_label = |name: &String| {
        name == NO_LABEL
            || catalogs().any(|c| c.labels.iter().any(|l| l.name.eq_ignore_ascii_case(name)))
    };
    let known_user = |id: &String| {
        id == ME || id == NOBODY || catalogs().any(|c| c.users.iter().any(|u| &u.id == id))
    };
    let keep = |ids: &[String], known: &dyn Fn(&String) -> bool| -> Vec<String> {
        ids.iter().filter(|id| known(id)).cloned().collect()
    };
    Filter {
        organizations: keep(&filter.organizations, &|id| {
            sources.iter().any(|s| &s.organization.id == id)
        }),
        teams: keep(&filter.teams, &known_team),
        projects: keep(&filter.projects, &known_project),
        labels: keep(&filter.labels, &known_label),
        assignees: keep(&filter.assignees, &known_user),
    }
}

/// Whether the filters let a Linear workspace through.
pub fn opens(filter: &Filter, organization: &str) -> bool {
    filter.organizations.is_empty() || filter.organizations.iter().any(|o| o == organization)
}

/// Whether the board shows a team's issues (`filter` made [`effective`]).
pub fn keeps_team(filter: &Filter, organization: &str, team: &str) -> bool {
    opens(filter, organization)
        && (filter.teams.is_empty() || filter.teams.iter().any(|t| t == team))
}

/// The conditions of Linear's `IssueFilter` for a Linear workspace (`filter` made
/// [`effective`], and what is searched), without the teams and states: each column asks for its own states, those of
/// the teams kept ([`with_states`]). `None` when the filters keep none of its issues.
pub fn query(filter: &Filter, search: Option<&Search>, source: &Source) -> Option<Vec<Value>> {
    let organization = &source.organization.id;
    if !opens(filter, organization) {
        return None;
    }
    let catalog = &source.catalog;
    if !filter.teams.is_empty()
        && !catalog
            .teams
            .iter()
            .any(|t| filter.teams.iter().any(|id| id == &t.id))
    {
        return None;
    }
    let mut conditions: Vec<Vec<Value>> = Vec::new();

    if !filter.projects.is_empty() {
        let ids: Vec<&String> = filter
            .projects
            .iter()
            .filter(|id| catalog.projects.iter().any(|p| &&p.id == id))
            .collect();
        let mut alternatives = Vec::new();
        if !ids.is_empty() {
            alternatives.push(json!({ "project": { "id": { "in": ids } } }));
        }
        if filter.projects.iter().any(|id| id == NO_PROJECT) {
            alternatives.push(json!({ "project": { "null": true } }));
        }
        conditions.push(alternatives);
    }
    if !filter.labels.is_empty() {
        let names: Vec<Value> = filter
            .labels
            .iter()
            .filter(|name| *name != NO_LABEL)
            .map(|name| json!({ "name": { "eqIgnoreCase": name } }))
            .collect();
        let mut alternatives = Vec::new();
        if !names.is_empty() {
            alternatives.push(json!({ "labels": { "some": { "or": names } } }));
        }
        if filter.labels.iter().any(|name| name == NO_LABEL) {
            alternatives.push(json!({ "labels": { "length": { "eq": 0 } } }));
        }
        conditions.push(alternatives);
    }
    if !filter.assignees.is_empty() {
        let ids: Vec<&String> = filter
            .assignees
            .iter()
            .filter(|id| catalog.users.iter().any(|u| &&u.id == id))
            .collect();
        let mut alternatives = Vec::new();
        if filter.assignees.iter().any(|id| id == ME) {
            alternatives.push(json!({ "assignee": { "isMe": { "eq": true } } }));
        }
        if filter.assignees.iter().any(|id| id == NOBODY) {
            alternatives.push(json!({ "assignee": { "null": true } }));
        }
        if !ids.is_empty() {
            alternatives.push(json!({ "assignee": { "id": { "in": ids } } }));
        }
        conditions.push(alternatives);
    }

    if conditions.iter().any(Vec::is_empty) {
        return None;
    }
    Some(
        conditions
            .into_iter()
            .map(|mut alternatives| {
                if alternatives.len() == 1 {
                    alternatives.remove(0)
                } else {
                    json!({ "or": alternatives })
                }
            })
            .chain(search.into_iter().flat_map(Search::conditions))
            .collect(),
    )
}

/// A column's `IssueFilter` in a Linear workspace: [`query`]'s conditions and its states.
pub fn with_states(conditions: &[Value], state_ids: &[String]) -> Value {
    let mut all = conditions.to_vec();
    all.push(json!({ "state": { "id": { "in": state_ids } } }));
    json!({ "and": all })
}

/// Whether an issue read among the changes passes the filters (`filter` made [`effective`]),
/// as [`query`] would have it; `viewer` is the key's owner in its Linear workspace.
pub fn matches(issue: &Issue, filter: &Filter, viewer: Option<&str>) -> bool {
    let organization = issue.organization.as_ref().map_or("", |o| o.id.as_str());
    if !keeps_team(filter, organization, &issue.team.id) {
        return false;
    }
    let project = issue.project.as_ref().map_or(NO_PROJECT, |p| p.id.as_str());
    if !filter.projects.is_empty() && !filter.projects.iter().any(|id| id == project) {
        return false;
    }
    if !filter.labels.is_empty() {
        let none = issue.labels.is_empty() && filter.labels.iter().any(|l| l == NO_LABEL);
        let some = issue.labels.iter().any(|label| {
            filter
                .labels
                .iter()
                .any(|l| l != NO_LABEL && l.eq_ignore_ascii_case(&label.name))
        });
        if !none && !some {
            return false;
        }
    }
    if !filter.assignees.is_empty() {
        let assignee = issue.assignee.as_ref().map(|a| a.id.as_str());
        let kept = filter
            .assignees
            .iter()
            .any(|id| match (id.as_str(), assignee) {
                (ME, Some(a)) => viewer == Some(a),
                (NOBODY, None) => true,
                (id, Some(a)) => id == a,
                _ => false,
            });
        if !kept {
            return false;
        }
    }
    true
}

/// The filters worth showing (two options or more, or something chosen), Linear workspaces
/// first; `filter` made [`effective`].
pub fn facets(filter: &Filter, sources: &[Source]) -> Vec<Facet> {
    let several = sources.len() > 1;
    let section = |organization: &Organization| several.then(|| organization.name.clone());
    let open: Vec<&Source> = sources
        .iter()
        .filter(|s| opens(filter, &s.organization.id))
        .collect();
    let named = |title: String| Seen {
        title,
        ..Seen::default()
    };

    let mut organizations = BTreeMap::new();
    for source in sources {
        let o = &source.organization;
        organizations.insert(o.id.clone(), named(o.name.clone()));
    }

    let mut teams = BTreeMap::new();
    for source in &open {
        for team in &source.catalog.teams {
            teams.insert(
                team.id.clone(),
                Seen {
                    title: name_or(&team.name, &team.key),
                    detail: Some(team.key.clone()),
                    section: section(&source.organization),
                    color: team.color.clone(),
                    ..Seen::default()
                },
            );
        }
    }

    let mut projects = BTreeMap::new();
    for source in &open {
        for project in &source.catalog.projects {
            projects.insert(
                project.id.clone(),
                Seen {
                    title: project.name.clone(),
                    section: section(&source.organization),
                    color: project.color.clone(),
                    ..Seen::default()
                },
            );
        }
    }
    projects.insert(
        NO_PROJECT.to_string(),
        named(tr!("Sans projet").to_string()),
    );

    // Labels by name, across the Linear workspaces.
    let mut labels: BTreeMap<String, Seen> = BTreeMap::new();
    for label in open.iter().flat_map(|s| s.catalog.labels.iter()) {
        labels
            .entry(label.name.to_lowercase())
            .or_insert_with(|| Seen {
                title: label.name.clone(),
                color: Some(label.color.clone()),
                ..Seen::default()
            });
    }
    for name in filter.labels.iter().filter(|l| *l != NO_LABEL) {
        labels.entry(name.to_lowercase()).or_insert_with(|| Seen {
            title: name.clone(),
            color: Some(look::GRAY.to_string()),
            ..Seen::default()
        });
    }
    labels.insert(NO_LABEL.to_string(), named(tr!("Sans label").to_string()));

    let mut assignees = BTreeMap::new();
    for source in &open {
        for user in &source.catalog.users {
            // The key's owner is « Moi » already; under their name only while a filter kept it.
            let is_me = source.viewer().is_some_and(|me| me.id == user.id);
            if is_me && !filter.assignees.contains(&user.id) {
                continue;
            }
            assignees.insert(
                user.id.clone(),
                Seen {
                    section: section(&source.organization),
                    ..person(user)
                },
            );
        }
    }
    let me = open.iter().find_map(|s| s.viewer());
    assignees.insert(
        ME.to_string(),
        Seen {
            title: tr!("Moi").to_string(),
            ..me.map(person).unwrap_or_default()
        },
    );
    assignees.insert(
        NOBODY.to_string(),
        named(tr!("Sans assignation").to_string()),
    );

    let chosen_labels: Vec<String> = filter.labels.iter().map(|l| l.to_lowercase()).collect();
    [
        facet(
            FacetKind::Organization,
            organizations,
            &filter.organizations,
        ),
        facet(FacetKind::Team, teams, &filter.teams),
        facet(FacetKind::Project, projects, &filter.projects),
        facet(FacetKind::Label, labels, &chosen_labels),
        facet(FacetKind::Assignee, assignees, &filter.assignees),
    ]
    .into_iter()
    .filter(|f| f.active || f.options.len() > 1)
    .filter(|f| f.kind != FacetKind::Organization || several)
    .collect()
}

fn person(user: &User) -> Seen {
    Seen {
        title: user.name.clone(),
        color: Some(user.color.clone()),
        initials: Some(user.initials.clone()),
        ..Seen::default()
    }
}

fn name_or(name: &str, fallback: &str) -> String {
    let name = name.trim();
    if name.is_empty() { fallback } else { name }.to_string()
}

/// The options that come first, whatever their names.
fn first(kind: FacetKind, id: &str) -> u8 {
    match (kind, id) {
        (FacetKind::Assignee, ME) => 0,
        (FacetKind::Assignee, NOBODY) => 1,
        (FacetKind::Project, NO_PROJECT) | (FacetKind::Label, NO_LABEL) => 3,
        _ => 2,
    }
}

fn facet(kind: FacetKind, seen: BTreeMap<String, Seen>, chosen: &[String]) -> Facet {
    let mut options: Vec<FacetOption> = seen
        .into_iter()
        .map(|(id, seen)| FacetOption {
            selected: chosen.contains(&id),
            id,
            title: seen.title,
            detail: seen.detail,
            section: seen.section,
            color: seen.color,
            initials: seen.initials,
        })
        .collect();
    // « Moi » first, « Sans projet » last; by Linear workspace, then by name.
    options.sort_by_cached_key(|o| {
        (
            first(kind, &o.id),
            o.section.as_ref().map(|s| s.to_lowercase()),
            o.title.to_lowercase(),
            o.id.clone(),
        )
    });
    let picked: Vec<&FacetOption> = options.iter().filter(|o| o.selected).collect();
    let label = match (picked.as_slice(), kind) {
        ([], FacetKind::Organization) => tr!("Tous les workspaces Linear").to_string(),
        ([], FacetKind::Team) => tr!("Toutes les équipes").to_string(),
        ([], FacetKind::Project) => tr!("Tous les projets").to_string(),
        ([], FacetKind::Label) => tr!("Tous les labels").to_string(),
        ([], FacetKind::Assignee) => tr!("Toutes les assignations").to_string(),
        ([only], _) => only.title.clone(),
        (several, FacetKind::Organization) => {
            trn!(
                several.len(),
                "{0} workspace Linear",
                "{0} workspaces Linear"
            )
        }
        (several, FacetKind::Team) => trn!(several.len(), "{0} équipe", "{0} équipes"),
        (several, FacetKind::Project) => trn!(several.len(), "{0} projet", "{0} projets"),
        (several, FacetKind::Label) => trn!(several.len(), "{0} label", "{0} labels"),
        (several, FacetKind::Assignee) => {
            trn!(several.len(), "{0} personne", "{0} personnes")
        }
    };
    Facet {
        kind,
        title: match kind {
            FacetKind::Organization => tr!("Workspace Linear"),
            FacetKind::Team => tr!("Équipe"),
            FacetKind::Project => tr!("Projet"),
            FacetKind::Label => tr!("Label"),
            FacetKind::Assignee => tr!("Assignation"),
        }
        .to_string(),
        active: !picked.is_empty(),
        label,
        options,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::linear::Label;
    use crate::linear::api::{self, tests::fixture};
    use crate::linear::routing::tests::issues;

    pub fn organization(id: &str, name: &str, url_key: &str) -> Organization {
        Organization {
            id: id.into(),
            name: name.into(),
            url_key: url_key.into(),
        }
    }

    pub fn atelier() -> Source {
        Source {
            organization: organization("org-atelier", "Atelier Nord", "atelier"),
            catalog: api::parse_catalog(&fixture(api::tests::CATALOG)["data"]),
            viewer_id: Some("user-1".into()),
        }
    }

    /// A second Linear workspace: one team « Studio », a label « claude », a member.
    pub fn studio() -> Source {
        Source {
            organization: organization("org-studio", "Studio Bleu", "studio-bleu"),
            catalog: Catalog {
                teams: vec![crate::linear::Team {
                    id: "team-other-stu".into(),
                    key: "STU".into(),
                    name: "Studio".into(),
                    color: None,
                }],
                labels: ["Claude", "Design"]
                    .map(|name| Label {
                        name: name.into(),
                        color: "#f7c8c1".into(),
                    })
                    .into(),
                users: vec![look::person("user-9", "Bastien", None, None, None)],
                ..Catalog::default()
            },
            viewer_id: None,
        }
    }

    fn facet_of(facets: &[Facet], kind: FacetKind) -> &Facet {
        facets.iter().find(|f| f.kind == kind).unwrap()
    }

    fn titles(facet: &Facet) -> Vec<&str> {
        facet.options.iter().map(|o| o.title.as_str()).collect()
    }

    fn list(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn the_options_come_from_linear() {
        let facets = facets(&Filter::default(), &[atelier(), studio()]);
        let organizations = facet_of(&facets, FacetKind::Organization);
        assert_eq!(organizations.label, "Tous les workspaces Linear");
        assert_eq!(titles(organizations), ["Atelier Nord", "Studio Bleu"]);
        // Two teams « Studio », told apart by their Linear workspace.
        let teams = facet_of(&facets, FacetKind::Team);
        assert_eq!(teams.label, "Toutes les équipes");
        let studios: Vec<_> = teams
            .options
            .iter()
            .filter(|o| o.title == "Studio")
            .collect();
        assert_eq!(studios.len(), 2);
        assert_eq!(studios[0].section.as_deref(), Some("Atelier Nord"));
        assert_eq!(studios[1].section.as_deref(), Some("Studio Bleu"));
        assert_eq!(studios[0].detail.as_deref(), Some("STU"));
        let projects = facet_of(&facets, FacetKind::Project);
        assert_eq!(projects.options.last().unwrap().title, "Sans projet");
        // A label of both, once.
        let labels = facet_of(&facets, FacetKind::Label);
        assert_eq!(
            titles(labels),
            ["Bug", "claude", "Design", "Feature", "Sans label"]
        );
        let assignees = facet_of(&facets, FacetKind::Assignee);
        assert_eq!(
            titles(assignees),
            ["Moi", "Sans assignation", "Camille", "Bastien"],
            "the key's owner once, as « Moi »"
        );
        assert_eq!(assignees.label, "Toutes les assignations");
        // Kept by their name in an older filter: still there to untick.
        let older = Filter {
            assignees: list(&["user-1"]),
            ..Filter::default()
        };
        let facets = super::facets(&older, &[studio(), atelier()]);
        let assignees = facet_of(&facets, FacetKind::Assignee);
        assert!(titles(assignees).contains(&"Elouan"));
        assert_eq!(assignees.label, "Elouan");
    }

    #[test]
    fn options_carry_their_color() {
        let facets = facets(&Filter::default(), &[studio(), atelier()]);
        let option = |kind: FacetKind, title: &str| {
            let options = &facet_of(&facets, kind).options;
            options.iter().find(|o| o.title == title).unwrap().clone()
        };
        let color = |kind: FacetKind, title: &str| option(kind, title).color;
        assert_eq!(color(FacetKind::Team, "Elouan").as_deref(), Some("#5e6ad2"));
        assert_eq!(color(FacetKind::Team, "Jalon"), None);
        assert_eq!(
            color(FacetKind::Project, "Portail client").as_deref(),
            Some("#4cb782")
        );
        // The first Linear workspace's, for a label of both.
        assert_eq!(
            color(FacetKind::Label, "Claude").as_deref(),
            Some("#f7c8c1")
        );
        assert_eq!(color(FacetKind::Label, "Sans label"), None);
        let me = option(FacetKind::Assignee, "Moi");
        assert_eq!(me.initials.as_deref(), Some("EB"), "the key's owner");
        assert_eq!(me.color.as_deref(), Some("#26b5ce"));
        assert_eq!(
            option(FacetKind::Assignee, "Sans assignation").initials,
            None
        );
    }

    #[test]
    fn a_search_adds_to_the_filters() {
        let search = Search::parse("scope").unwrap();
        let sources = [atelier()];
        let filter = Filter {
            labels: list(&["claude"]),
            ..Filter::default()
        };
        let conditions = query(&filter, Some(&search), &sources[0]).unwrap();
        assert_eq!(conditions.len(), 2);
        assert_eq!(conditions[1..], search.conditions());
        assert_eq!(
            query(&Filter::default(), Some(&search), &sources[0]).unwrap(),
            search.conditions()
        );
    }

    #[test]
    fn one_linear_workspace_is_not_a_choice() {
        let facets = facets(&Filter::default(), &[atelier()]);
        assert!(facets.iter().all(|f| f.kind != FacetKind::Organization));
        assert!(
            facet_of(&facets, FacetKind::Team)
                .options
                .iter()
                .all(|o| o.section.is_none()),
            "its name says nothing more"
        );
    }

    #[test]
    fn asks_linear_for_what_the_filters_keep() {
        let sources = [atelier(), studio()];
        assert_eq!(query(&Filter::default(), None, &sources[0]), Some(vec![]));
        let filter = Filter {
            projects: list(&["project-portail", NO_PROJECT]),
            labels: list(&["claude"]),
            assignees: list(&[ME, NOBODY, "user-2"]),
            ..Filter::default()
        };
        let conditions = query(&filter, None, &sources[0]).unwrap();
        assert_eq!(
            with_states(&conditions, &["state-todo".into()]),
            json!({ "and": [
                { "or": [
                    { "project": { "id": { "in": ["project-portail"] } } },
                    { "project": { "null": true } },
                ] },
                { "labels": { "some": { "or": [{ "name": { "eqIgnoreCase": "claude" } }] } } },
                { "or": [
                    { "assignee": { "isMe": { "eq": true } } },
                    { "assignee": { "null": true } },
                    { "assignee": { "id": { "in": ["user-2"] } } },
                ] },
                { "state": { "id": { "in": ["state-todo"] } } },
            ] })
        );
        // « Studio Bleu » has none of those projects but issues without one.
        assert!(query(&filter, None, &sources[1]).is_some());
        let only_portail = Filter {
            projects: list(&["project-portail"]),
            ..Filter::default()
        };
        assert_eq!(query(&only_portail, None, &sources[1]), None);
        // A team of « Atelier Nord » keeps nothing of « Studio Bleu ».
        let elo = Filter {
            teams: list(&["team-elo"]),
            ..Filter::default()
        };
        assert_eq!(query(&elo, None, &sources[1]), None);
        assert!(query(&elo, None, &sources[0]).is_some());
        let studio_only = Filter {
            organizations: list(&["org-studio"]),
            ..Filter::default()
        };
        assert_eq!(query(&studio_only, None, &sources[0]), None);
        let no_label = Filter {
            labels: list(&[NO_LABEL]),
            ..Filter::default()
        };
        assert_eq!(
            query(&no_label, None, &sources[0]).unwrap(),
            [json!({ "labels": { "length": { "eq": 0 } } })]
        );
    }

    #[test]
    fn an_id_unknown_everywhere_is_dropped() {
        let filter = Filter {
            teams: list(&["team-gone", "team-elo"]),
            projects: list(&["project-gone"]),
            labels: list(&["Claude", "gone"]),
            assignees: list(&[ME, "user-gone"]),
            organizations: list(&["org-gone"]),
        };
        assert_eq!(
            effective(&filter, &[atelier()]),
            Filter {
                teams: list(&["team-elo"]),
                labels: list(&["Claude"]),
                assignees: list(&[ME]),
                ..Filter::default()
            }
        );
    }

    #[test]
    fn choices_show_on_the_buttons() {
        let filter = Filter {
            teams: list(&["team-elo", "team-jal"]),
            labels: list(&["CLAUDE"]),
            assignees: list(&[ME]),
            ..Filter::default()
        };
        let facets = facets(&filter, &[atelier()]);
        assert_eq!(facet_of(&facets, FacetKind::Team).label, "2 équipes");
        let labels = facet_of(&facets, FacetKind::Label);
        assert_eq!(labels.label, "claude");
        assert!(labels.active);
        assert_eq!(facet_of(&facets, FacetKind::Assignee).label, "Moi");
    }

    #[test]
    fn a_changed_issue_is_matched_as_linear_would() {
        let mut all = issues();
        for issue in &mut all {
            issue.organization = Some(atelier().organization);
        }
        let kept = |filter: &Filter| -> Vec<&str> {
            all.iter()
                .filter(|i| matches(i, filter, Some("user-1")))
                .map(|i| i.identifier.as_str())
                .collect()
        };
        assert_eq!(kept(&Filter::default()).len(), all.len());
        let mine = Filter {
            assignees: list(&[ME]),
            ..Filter::default()
        };
        assert_eq!(kept(&mine), ["ELO-142"]);
        let labelled = Filter {
            labels: list(&["feature", NO_LABEL]),
            ..Filter::default()
        };
        assert_eq!(kept(&labelled), ["ELO-142"]);
        let mut bare = all[1].clone();
        bare.labels.clear();
        assert!(matches(&bare, &labelled, None), "« Sans label »");
        let without_project = Filter {
            teams: list(&["team-elo", "team-jal"]),
            projects: list(&[NO_PROJECT]),
            ..Filter::default()
        };
        assert_eq!(kept(&without_project), ["ELO-143", "JAL-12"]);
    }

    #[test]
    fn orders_as_linear_is_asked() {
        let sorted = |by: Sort| {
            let mut all = issues();
            sort(&mut all, by);
            all.into_iter().map(|i| i.id).collect::<Vec<_>>()
        };
        assert_eq!(
            sorted(Sort::Updated),
            [
                "issue-142",
                "issue-143",
                "issue-jal-12",
                "issue-mir-7",
                "issue-stu-3"
            ]
        );
        assert_eq!(
            sorted(Sort::Priority),
            [
                "issue-mir-7",
                "issue-142",
                "issue-stu-3",
                "issue-jal-12",
                "issue-143"
            ]
        );
        assert_eq!(sorted(Sort::DueDate)[..2], ["issue-jal-12", "issue-142"]);
        assert_eq!(
            sorted(Sort::Team)[..3],
            ["issue-142", "issue-143", "issue-jal-12"]
        );
        assert_eq!(
            Sort::DueDate.input(),
            json!([
                { "dueDate": { "order": "Ascending", "nulls": "last" } },
                { "updatedAt": { "order": "Descending" } },
            ])
        );
    }
}
