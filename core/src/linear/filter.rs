//! The Linear page's filters (Linear workspace, team, project: several of each) and its order.
//! The interface keeps what was chosen and hands it back with each reading; the options, their
//! counts and their words are worked out here.
//!
//! Within a filter the choices add up (one team or the other); filters narrow each other: a team
//! of a Linear workspace filtered out is neither offered nor applied.

use super::api::Catalog;
use super::{Issue, Organization};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// « Sans projet », among the projects.
pub const NO_PROJECT: &str = "none";

/// Linear's ids; empty: all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub organizations: Vec<String>,
    pub teams: Vec<String>,
    /// [`NO_PROJECT`] for the issues without one.
    pub projects: Vec<String>,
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
}

/// Sorts in place; equal issues stay in the order of their last change.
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub organization: Organization,
    pub catalog: Catalog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacetKind {
    Organization,
    Team,
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacetOption {
    pub id: String,
    /// « Produit », « Portail client », « Sans projet ».
    pub title: String,
    /// A team's key, « ELO ».
    pub detail: Option<String>,
    /// The Linear workspace it belongs to, when several are read.
    pub section: Option<String>,
    /// Issues it keeps, the filters before it applied.
    pub count: usize,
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filtered {
    /// In the order read.
    pub issues: Vec<Issue>,
    /// Those worth showing: two options or more, or something chosen.
    pub facets: Vec<Facet>,
}

/// An option being built: what it is, and how many issues have it.
struct Seen {
    title: String,
    detail: Option<String>,
    section: Option<String>,
    count: usize,
}

/// Keeps the issues `filter` lets through. An id that neither an issue nor `sources` knows (a
/// team deleted in Linear, a key removed) is ignored rather than hiding everything.
pub fn apply(issues: &[Issue], filter: &Filter, sources: &[Source]) -> Filtered {
    let several = sources.len() > 1;
    let section = |organization: Option<&Organization>| {
        organization.filter(|_| several).map(|o| o.name.clone())
    };
    let organization_of = |issue: &Issue| issue.organization.as_ref().map(|o| o.id.clone());

    // Linear workspaces.
    let mut options: BTreeMap<String, Seen> = BTreeMap::new();
    for source in sources {
        let organization = &source.organization;
        options.insert(
            organization.id.clone(),
            Seen {
                title: organization.name.clone(),
                detail: None,
                section: None,
                count: 0,
            },
        );
    }
    for id in issues.iter().filter_map(organization_of) {
        if let Some(seen) = options.get_mut(&id) {
            seen.count += 1;
        }
    }
    let organizations = facet(FacetKind::Organization, options, &filter.organizations);
    let chosen = selected(&organizations);
    let in_organizations =
        |id: Option<&str>| chosen.is_empty() || id.is_some_and(|id| chosen.iter().any(|c| c == id));
    let kept: Vec<&Issue> = issues
        .iter()
        .filter(|i| in_organizations(i.organization.as_ref().map(|o| o.id.as_str())))
        .collect();
    let open_sources: Vec<&Source> = sources
        .iter()
        .filter(|s| in_organizations(Some(&s.organization.id)))
        .collect();

    // Teams: those of the issues, and the ones chosen that have none left.
    let mut options: BTreeMap<String, Seen> = BTreeMap::new();
    for issue in &kept {
        options
            .entry(issue.team.id.clone())
            .or_insert_with(|| Seen {
                title: name_or(&issue.team.name, &issue.team.key),
                detail: Some(issue.team.key.clone()),
                section: section(issue.organization.as_ref()),
                count: 0,
            })
            .count += 1;
    }
    for source in &open_sources {
        for team in &source.catalog.teams {
            if filter.teams.contains(&team.id) {
                options.entry(team.id.clone()).or_insert_with(|| Seen {
                    title: name_or(&team.name, &team.key),
                    detail: Some(team.key.clone()),
                    section: section(Some(&source.organization)),
                    count: 0,
                });
            }
        }
    }
    let teams = facet(FacetKind::Team, options, &filter.teams);
    let chosen = selected(&teams);
    let kept: Vec<&Issue> = kept
        .into_iter()
        .filter(|i| chosen.is_empty() || chosen.contains(&i.team.id))
        .collect();

    // Projects, the same way; « Sans projet » when some issue has none.
    let mut options: BTreeMap<String, Seen> = BTreeMap::new();
    for issue in &kept {
        let (id, title, section) = match &issue.project {
            Some(project) => (
                project.id.clone(),
                project.name.clone(),
                section(issue.organization.as_ref()),
            ),
            None => (NO_PROJECT.to_string(), tr!("Sans projet").to_string(), None),
        };
        options
            .entry(id)
            .or_insert(Seen {
                title,
                detail: None,
                section,
                count: 0,
            })
            .count += 1;
    }
    for source in &open_sources {
        for project in &source.catalog.projects {
            if filter.projects.contains(&project.id) {
                options.entry(project.id.clone()).or_insert_with(|| Seen {
                    title: project.name.clone(),
                    detail: None,
                    section: section(Some(&source.organization)),
                    count: 0,
                });
            }
        }
    }
    let projects = facet(FacetKind::Project, options, &filter.projects);
    let chosen = selected(&projects);
    let kept: Vec<Issue> = kept
        .into_iter()
        .filter(|i| {
            let id = i.project.as_ref().map_or(NO_PROJECT, |p| p.id.as_str());
            chosen.is_empty() || chosen.iter().any(|c| c == id)
        })
        .cloned()
        .collect();

    Filtered {
        issues: kept,
        facets: [organizations, teams, projects]
            .into_iter()
            .filter(|f| f.active || f.options.len() > 1)
            .collect(),
    }
}

fn name_or(name: &str, fallback: &str) -> String {
    let name = name.trim();
    if name.is_empty() { fallback } else { name }.to_string()
}

fn selected(facet: &Facet) -> Vec<String> {
    facet
        .options
        .iter()
        .filter(|o| o.selected)
        .map(|o| o.id.clone())
        .collect()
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
            count: seen.count,
        })
        .collect();
    // By Linear workspace, then by name; « Sans projet » last.
    options.sort_by_cached_key(|o| {
        (
            o.id == NO_PROJECT,
            o.section.as_ref().map(|s| s.to_lowercase()),
            o.title.to_lowercase(),
            Reverse(o.count),
            o.id.clone(),
        )
    });
    let picked: Vec<&FacetOption> = options.iter().filter(|o| o.selected).collect();
    let label = match (picked.as_slice(), kind) {
        ([], FacetKind::Organization) => tr!("Tous les workspaces Linear").to_string(),
        ([], FacetKind::Team) => tr!("Toutes les équipes").to_string(),
        ([], FacetKind::Project) => tr!("Tous les projets").to_string(),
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
    };
    Facet {
        kind,
        title: match kind {
            FacetKind::Organization => tr!("Workspace Linear"),
            FacetKind::Team => tr!("Équipe"),
            FacetKind::Project => tr!("Projet"),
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
    use crate::linear::api::{self, tests::fixture};
    use crate::linear::routing::tests::issues;

    pub fn organization(id: &str, name: &str, url_key: &str) -> Organization {
        Organization {
            id: id.into(),
            name: name.into(),
            url_key: url_key.into(),
        }
    }

    fn atelier() -> Source {
        Source {
            organization: organization("org-atelier", "Atelier Nord", "atelier"),
            catalog: api::parse_catalog(&fixture(api::tests::CATALOG)["data"]),
        }
    }

    fn studio() -> Source {
        Source {
            organization: organization("org-studio", "Studio Bleu", "studio-bleu"),
            catalog: Catalog::default(),
        }
    }

    /// The fixtures' issues in « Atelier Nord », and one of « Studio Bleu », also « STU-3 ».
    fn two_workspaces() -> Vec<Issue> {
        let mut all = issues();
        for issue in &mut all {
            issue.organization = Some(atelier().organization);
        }
        let data = fixture(include_str!("fixtures/issues_other.json"));
        let (mut other, _) = api::parse_issues_page(&data["data"]).unwrap();
        for issue in &mut other {
            issue.organization = Some(studio().organization);
        }
        all.extend(other);
        all
    }

    fn ids(filtered: &Filtered) -> Vec<&str> {
        filtered.issues.iter().map(|i| i.id.as_str()).collect()
    }

    fn facet_of(filtered: &Filtered, kind: FacetKind) -> &Facet {
        filtered.facets.iter().find(|f| f.kind == kind).unwrap()
    }

    fn list(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn without_a_choice_everything_shows_and_the_options_count() {
        let filtered = apply(
            &two_workspaces(),
            &Filter::default(),
            &[atelier(), studio()],
        );
        assert_eq!(filtered.issues.len(), 6);
        let organizations = facet_of(&filtered, FacetKind::Organization);
        assert_eq!(organizations.label, "Tous les workspaces Linear");
        assert_eq!(
            organizations
                .options
                .iter()
                .map(|o| (o.title.as_str(), o.count))
                .collect::<Vec<_>>(),
            [("Atelier Nord", 5), ("Studio Bleu", 1)]
        );
        // Two teams « Studio », told apart by their Linear workspace.
        let teams = facet_of(&filtered, FacetKind::Team);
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
        let projects = facet_of(&filtered, FacetKind::Project);
        assert_eq!(projects.options.last().unwrap().title, "Sans projet");
        assert_eq!(projects.options.last().unwrap().count, 4);
    }

    #[test]
    fn one_linear_workspace_is_not_a_choice() {
        let filtered = apply(&issues(), &Filter::default(), &[atelier()]);
        assert!(
            filtered
                .facets
                .iter()
                .all(|f| f.kind != FacetKind::Organization)
        );
        assert!(
            filtered.facets[0]
                .options
                .iter()
                .all(|o| o.section.is_none()),
            "its name says nothing more"
        );
    }

    #[test]
    fn choices_add_up_and_filters_narrow() {
        let sources = [atelier(), studio()];
        let filter = Filter {
            teams: list(&["team-elo", "team-jal"]),
            ..Filter::default()
        };
        let filtered = apply(&two_workspaces(), &filter, &sources);
        assert_eq!(ids(&filtered), ["issue-142", "issue-143", "issue-jal-12"]);
        assert_eq!(facet_of(&filtered, FacetKind::Team).label, "2 équipes");

        let filter = Filter {
            projects: list(&[NO_PROJECT]),
            ..filter
        };
        let filtered = apply(&two_workspaces(), &filter, &sources);
        assert_eq!(ids(&filtered), ["issue-143", "issue-jal-12"]);
        assert_eq!(facet_of(&filtered, FacetKind::Project).label, "Sans projet");

        // The teams of « Atelier Nord » do not apply to « Studio Bleu ».
        let filter = Filter {
            organizations: list(&["org-studio"]),
            teams: list(&["team-elo"]),
            projects: Vec::new(),
        };
        let filtered = apply(&two_workspaces(), &filter, &sources);
        assert_eq!(ids(&filtered), ["issue-other-stu-3"]);
        assert_eq!(filtered.facets.len(), 1, "one team, one project: no choice");
    }

    #[test]
    fn a_team_without_issues_left_keeps_its_filter() {
        let mut left = issues();
        left.retain(|i| i.team.key != "STU");
        let filter = Filter {
            teams: list(&["team-stu"]),
            ..Filter::default()
        };
        let filtered = apply(&left, &filter, &[atelier()]);
        assert!(filtered.issues.is_empty());
        let teams = facet_of(&filtered, FacetKind::Team);
        assert_eq!(teams.label, "Studio");
        assert!(teams.options.iter().any(|o| o.selected && o.count == 0));
        // Unknown everywhere: ignored.
        let gone = Filter {
            teams: list(&["team-gone"]),
            ..Filter::default()
        };
        assert_eq!(apply(&left, &gone, &[atelier()]).issues.len(), left.len());
    }

    #[test]
    fn orders() {
        let sorted = |by: Sort| {
            let mut all = two_workspaces();
            sort(&mut all, by);
            all.into_iter().map(|i| i.id).collect::<Vec<_>>()
        };
        assert_eq!(
            sorted(Sort::Updated),
            [
                "issue-other-stu-3",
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
                "issue-other-stu-3",
                "issue-mir-7",
                "issue-142",
                "issue-stu-3",
                "issue-jal-12",
                "issue-143"
            ]
        );
        assert_eq!(
            sorted(Sort::DueDate)[..3],
            ["issue-jal-12", "issue-other-stu-3", "issue-142"]
        );
        assert_eq!(
            sorted(Sort::Team)[..4],
            ["issue-142", "issue-143", "issue-jal-12", "issue-mir-7"]
        );
    }
}
