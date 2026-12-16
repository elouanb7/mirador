//! What a workspace can be linked to in Linear, in words for its page: a whole Linear workspace
//! or one of its teams, then one of its projects. Read with the keys, so nothing has to be typed.

use super::Route;
use super::filter::Source;
use crate::model::Workspace;

/// A choice of « Relié à ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkOption {
    /// The Linear workspace's id.
    pub organization: String,
    /// The Linear workspace's name: the title of its choices.
    pub section: String,
    /// The team's key; `None`: every team.
    pub team: Option<String>,
    /// « Toutes les équipes », « Produit (ELO) ».
    pub title: String,
    pub selected: bool,
}

/// A choice of « Projet ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectOption {
    pub organization: String,
    pub section: String,
    pub name: String,
    pub selected: bool,
}

/// « Linear » on a workspace's page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSettings {
    pub route: Route,
    /// « Atelier Nord, toutes les équipes », « Atelier Nord, Produit (ELO) », « ELO
    /// (mirador.json) », « Rien ».
    pub link_label: String,
    /// The user linked it: « Délier » is offered.
    pub linked: bool,
    pub links: Vec<LinkOption>,
    /// « Portail client », « Tous les projets ».
    pub project_label: String,
    /// Of the Linear workspace linked, else of all.
    pub projects: Vec<ProjectOption>,
    /// What applies while the field is empty: `mirador.json`'s label, else « Aucun » (every
    /// issue).
    pub label_placeholder: String,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// A value set and not blank.
fn set(value: Option<&String>) -> Option<&str> {
    value.map(|v| v.trim()).filter(|v| !v.is_empty())
}

pub fn team_title(name: &str, key: &str) -> String {
    if name.trim().is_empty() || same(name, key) {
        key.to_string()
    } else {
        format!("{} ({key})", name.trim())
    }
}

pub fn settings(route: Route, workspace: Option<&Workspace>, sources: &[Source]) -> LinkSettings {
    let organization = set(route.organization.as_ref());
    let team = set(route.team.as_ref());
    let project = set(route.project.as_ref());
    let linked = organization.is_some() || team.is_some() || project.is_some();

    let mut links = Vec::new();
    for source in sources {
        let chosen = organization == Some(source.organization.id.as_str());
        let option = |team: Option<String>, title: String, selected: bool| LinkOption {
            organization: source.organization.id.clone(),
            section: source.organization.name.clone(),
            team,
            title,
            selected,
        };
        links.push(option(
            None,
            tr!("Toutes les équipes").to_string(),
            chosen && team.is_none(),
        ));
        links.extend(source.catalog.teams.iter().map(|t| {
            let selected = chosen && team.is_some_and(|key| same(key, &t.key));
            option(Some(t.key.clone()), team_title(&t.name, &t.key), selected)
        }));
    }
    let projects = sources
        .iter()
        .filter(|s| organization.is_none_or(|id| id == s.organization.id))
        .flat_map(|source| {
            source.catalog.projects.iter().map(|p| ProjectOption {
                organization: source.organization.id.clone(),
                section: source.organization.name.clone(),
                name: p.name.clone(),
                selected: project.is_some_and(|name| same(name, &p.name) || name == p.id),
            })
        })
        .collect();

    let link_label = link_label(organization, team, linked, workspace, sources);
    LinkSettings {
        link_label,
        linked,
        links,
        project_label: project
            .map(str::to_string)
            .unwrap_or_else(|| tr!("Tous les projets").to_string()),
        projects,
        label_placeholder: set(workspace.and_then(|w| w.linear_label.as_ref()))
            .map(from_manifest)
            .unwrap_or_else(|| tr!("Aucun").to_string()),
        route,
    }
}

fn from_manifest(value: &str) -> String {
    format!("{value} (mirador.json)")
}

fn link_label(
    organization: Option<&str>,
    team: Option<&str>,
    linked: bool,
    workspace: Option<&Workspace>,
    sources: &[Source],
) -> String {
    let source = organization.and_then(|id| sources.iter().find(|s| s.organization.id == id));
    // Its key was removed: the link stays, for when a key comes back.
    let name = organization.map(|_| {
        source.map_or_else(
            || tr!("Workspace Linear sans clé").to_string(),
            |s| s.organization.name.clone(),
        )
    });
    let team = team.map(|key| {
        source
            .into_iter()
            .chain(sources.iter().filter(|_| organization.is_none()))
            .flat_map(|s| &s.catalog.teams)
            .find(|t| same(&t.key, key) || same(&t.name, key))
            .map_or_else(|| key.to_string(), |t| team_title(&t.name, &t.key))
    });
    match (name, team) {
        (Some(name), Some(team)) => format!("{name}, {team}"),
        (Some(name), None) => tr!("{0}, toutes les équipes", name),
        (None, Some(team)) => team,
        (None, None) if linked => tr!("Tous les workspaces Linear").to_string(),
        (None, None) => set(workspace.and_then(|w| w.linear_team.as_ref()))
            .map(from_manifest)
            .unwrap_or_else(|| tr!("Rien").to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linear::api::{self, Catalog, tests::fixture};
    use crate::linear::filter::tests::organization;
    use crate::linear::routing::tests::workspace;

    fn sources() -> Vec<Source> {
        vec![
            Source {
                organization: organization("org-atelier", "Atelier Nord", "atelier"),
                catalog: api::parse_catalog(&fixture(api::tests::CATALOG)["data"]),
                viewer_id: None,
            },
            Source {
                organization: organization("org-studio", "Studio Bleu", "studio-bleu"),
                catalog: Catalog::default(),
                viewer_id: None,
            },
        ]
    }

    fn view(organization: Option<&str>, team: Option<&str>, project: Option<&str>) -> LinkSettings {
        let some = |v: Option<&str>| v.map(str::to_string);
        settings(
            Route {
                workspace_id: 1,
                organization: some(organization),
                team: some(team),
                project: some(project),
                label: None,
            },
            Some(&workspace(1, "Portail", &[], Some("JAL"))),
            &sources(),
        )
    }

    #[test]
    fn offers_each_linear_workspace_then_its_teams() {
        let view = view(None, None, None);
        assert_eq!(view.link_label, "JAL (mirador.json)");
        assert!(!view.linked);
        let titles: Vec<_> = view
            .links
            .iter()
            .map(|l| (l.section.as_str(), l.title.as_str()))
            .collect();
        assert_eq!(
            titles,
            [
                ("Atelier Nord", "Toutes les équipes"),
                ("Atelier Nord", "Elouan (ELO)"),
                ("Atelier Nord", "Jalon (JAL)"),
                ("Atelier Nord", "Studio (STU)"),
                ("Studio Bleu", "Toutes les équipes"),
            ]
        );
        assert!(view.links.iter().all(|l| !l.selected));
        assert_eq!(view.project_label, "Tous les projets");
        assert_eq!(view.projects.len(), 2);
        assert_eq!(view.label_placeholder, "Aucun");
    }

    #[test]
    fn says_what_is_linked() {
        let whole = view(Some("org-atelier"), None, None);
        assert_eq!(whole.link_label, "Atelier Nord, toutes les équipes");
        assert!(whole.linked && whole.links[0].selected);
        let team = view(Some("org-atelier"), Some("stu"), Some("Portail client"));
        assert_eq!(team.link_label, "Atelier Nord, Studio (STU)");
        assert_eq!(team.links.iter().filter(|l| l.selected).count(), 1);
        assert_eq!(team.project_label, "Portail client");
        assert!(team.projects.iter().any(|p| p.selected));
        // Another Linear workspace: not the first one's projects.
        assert!(view(Some("org-studio"), None, None).projects.is_empty());
        // Its key was removed.
        let gone = view(Some("org-gone"), Some("ELO"), None);
        assert_eq!(gone.link_label, "Workspace Linear sans clé, ELO");
        assert!(gone.linked);
    }
}
