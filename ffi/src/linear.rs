//! Linear (V1.1), as Swift sees it: the board in words ready to draw (a column per state, read a
//! page at a time), its filters and order, moving an issue, the keys (one per Linear workspace),
//! « Lancer avec Claude », what each workspace is linked to.
//! The work is in `mirador_core::linear`; this file only crosses the bridge.

use super::{CoreError, MiradorCore, SessionState, WorkspaceChoice, failed, open_then_link, state};
use mirador_core::launcher;
use mirador_core::linear::api::HttpTransport;
use mirador_core::linear::board::{self, Board, Card, Shown};
use mirador_core::linear::choices::LinkSettings;
use mirador_core::linear::filter::{Facet, FacetKind, Filter, Sort};
use mirador_core::linear::secret::Keychain;
use mirador_core::linear::service::{ConnectionView, KeyState, KeyStatus};
use mirador_core::linear::{self, LinearService, Route};
use mirador_core::model::Workspace;
use mirador_core::util::now_ms;
use std::sync::{Arc, OnceLock};

/// One service per process, like the core it reads.
static SERVICE: OnceLock<Arc<LinearService>> = OnceLock::new();

/// Linear's category of a state: what its column and its cards look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum LinearStateKind {
    Triage,
    Backlog,
    /// « Todo ».
    Unstarted,
    Started,
    Completed,
    Canceled,
    Other,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct LinearIssueView {
    /// Linear's id, to hand back to `launch_linear_issue`.
    pub id: String,
    /// « ELO-142 », shown in `code`.
    pub identifier: String,
    pub title: String,
    /// The issue in Linear.
    pub url: String,
    /// Its column's key (`LinearColumnView::key`).
    pub column: String,
    /// Linear's state: « Todo », « In Progress ».
    pub state_label: String,
    pub state_kind: LinearStateKind,
    /// The workspace it goes to; `None`: to choose (`choices`).
    pub workspace_id: Option<i64>,
    pub workspace_name: Option<String>,
    /// Why this workspace: « Projet Portail client », « Équipe ELO », « Workspace à choisir ».
    pub route_label: String,
    /// Without a workspace: the likeliest ones first.
    pub choices: Vec<WorkspaceChoice>,
    /// The session linked to the issue.
    pub session_id: Option<String>,
    pub session_state: Option<SessionState>,
    /// The badge: « En cours », « Session attendue », « PR #12 »; `None` without a session nor
    /// a pull request.
    pub status_label: Option<String>,
    pub pull_request_url: Option<String>,
    /// « Produit ».
    pub team_name: String,
    /// Its Linear workspace, when several are read.
    pub organization_name: Option<String>,
    /// Who it is assigned to.
    pub assignee_name: Option<String>,
    pub labels: Vec<String>,
    /// « Urgente », « Haute », « Moyenne », « Basse ».
    pub priority_label: Option<String>,
    pub urgent: bool,
    /// « Pour le 12 décembre », « En retard, 3 décembre ».
    pub due_label: Option<String>,
    pub overdue: bool,
    /// Open and without a session: « Lancer avec Claude » is offered.
    pub can_launch: bool,
    /// The columns its team has (their keys): where it can be dropped, in its team's order.
    pub columns: Vec<String>,
}

/// The page's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum LinearSort {
    Updated,
    Priority,
    DueDate,
    Team,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearSortOption {
    pub sort: LinearSort,
    /// « Dernière modification ».
    pub title: String,
}

/// What the user chose to see: the options' ids, as the board gave them; empty lists: all.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearShown {
    pub organizations: Vec<String>,
    pub teams: Vec<String>,
    pub projects: Vec<String>,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub sort: LinearSort,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum LinearFacetKind {
    /// The Linear workspaces, when several are read.
    Organization,
    Team,
    Project,
    Label,
    /// « Moi », « Sans assignation », the members.
    Assignee,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearFacetOption {
    pub id: String,
    /// « Produit », « Portail client », « Sans projet ».
    pub title: String,
    /// A team's key, « ELO ».
    pub detail: Option<String>,
    /// Its Linear workspace, when several are read: a title over its options.
    pub section: Option<String>,
    pub selected: bool,
}

/// A filter of the page, several choices at once.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearFacet {
    pub kind: LinearFacetKind,
    /// « Équipe ».
    pub title: String,
    /// On its button: « Toutes les équipes », « Produit », « 2 équipes ».
    pub label: String,
    pub active: bool,
    pub options: Vec<LinearFacetOption>,
}

/// A column: a state of the teams' workflows (the states of one name merged).
#[derive(Debug, Clone, uniffi::Record)]
pub struct LinearColumnView {
    /// For `load_more_linear` and `move_linear_issue`.
    pub key: String,
    /// « Todo », « In Progress », as the teams named it.
    pub title: String,
    pub kind: LinearStateKind,
    /// « Aucune issue. », « Lecture… »
    pub empty_label: String,
    pub issues: Vec<LinearIssueView>,
    /// Linear has more: its next page comes with `load_more_linear`.
    pub more: bool,
    /// A page is being read.
    pub loading: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct LinearBoardView {
    /// A key is saved (or the keychain is still being read).
    pub connected: bool,
    /// « Issues lues il y a 2 min. »
    pub subtitle: String,
    /// The last reading failed: the issues shown are the previous reading's.
    pub error: Option<String>,
    pub syncing: bool,
    /// A column per state, in the workflow's order.
    pub columns: Vec<LinearColumnView>,
    /// For the sidebar, whatever the filters: the issues assigned to the user, still to do,
    /// that no session took.
    pub to_launch_count: u32,
    /// The filters worth showing, Linear workspaces first.
    pub facets: Vec<LinearFacet>,
    pub sorts: Vec<LinearSortOption>,
    /// Without a key: « Aucune clé Linear enregistrée. » and where to save one.
    pub empty_title: String,
    pub empty_message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LinearKeyState {
    /// The keychain has not been read yet.
    Unknown,
    Absent,
    Present,
}

/// « Réglages › Intégrations › Linear ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearKeyStatus {
    pub state: LinearKeyState,
    /// « Aucune clé enregistrée. », « Connecté à Atelier Nord et Studio Bleu. »
    pub label: String,
    /// The last readings' failure.
    pub error: Option<String>,
}

/// A Linear workspace and its key, in « Réglages › Clés API ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearConnectionView {
    /// For `remove_linear_key`.
    pub id: String,
    /// « Atelier Nord ».
    pub name: String,
    /// « Clé enregistrée pour Elouan. »
    pub label: String,
    /// The last reading's failure.
    pub error: Option<String>,
}

/// A choice of « Relié à »: a Linear workspace, or one of its teams.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearLinkOption {
    pub organization: String,
    /// The Linear workspace's name, over its choices.
    pub section: String,
    /// The team's key; empty: every team.
    pub team: String,
    /// « Toutes les équipes », « Produit (ELO) ».
    pub title: String,
    pub selected: bool,
}

/// A choice of « Projet ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearProjectOption {
    pub organization: String,
    pub section: String,
    pub name: String,
    pub selected: bool,
}

/// A workspace's Linear settings, on its page.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LinearWorkspaceSettings {
    pub workspace_id: i64,
    /// The Linear workspace's id; empty: none chosen.
    pub organization: String,
    /// The team's key; empty: every team, or none chosen.
    pub team: String,
    /// The project's name; empty: every project.
    pub project: String,
    /// Empty: `mirador.json`'s, else « claude ».
    pub label: String,
    /// « Atelier Nord, Produit (ELO) », « ELO (mirador.json) », « Rien ».
    pub link_label: String,
    /// The user linked it: « Délier » is offered.
    pub linked: bool,
    pub links: Vec<LinearLinkOption>,
    /// « Portail client », « Tous les projets ».
    pub project_label: String,
    pub projects: Vec<LinearProjectOption>,
    /// What applies while the field is empty: « claude », « ia (mirador.json) ».
    pub label_placeholder: String,
}

#[uniffi::export]
impl MiradorCore {
    /// The Linear page, from the pages read, in order. No network: call it with the rest of the
    /// state, and at each change of filter (the pages are then read again in the background,
    /// and the listener told).
    pub fn linear_board(&self, shown: LinearShown) -> Result<LinearBoardView, CoreError> {
        let board = self
            .linear()
            .board(&shown_of(shown), now_ms())
            .map_err(failed)?;
        let workspaces = self.registry()?;
        Ok(board_view(board, &workspaces))
    }

    pub fn linear_key_status(&self) -> LinearKeyStatus {
        key_status_view(self.linear().key_status())
    }

    /// The Linear workspaces whose key is saved, in the order they were added.
    pub fn linear_connections(&self) -> Vec<LinearConnectionView> {
        self.linear()
            .connections()
            .into_iter()
            .map(connection_view)
            .collect()
    }

    /// Checks the key with Linear, then saves it in the keychain next to those of the other
    /// Linear workspaces (it replaces the key of its own); returns « Connecté à Atelier Nord. ».
    /// Waits for Linear: call it off the main thread.
    pub fn save_linear_key(&self, key: String) -> Result<String, CoreError> {
        self.linear().save_key(&key).map_err(failed)
    }

    /// « Retirer » on a Linear workspace (`LinearConnectionView::id`).
    pub fn remove_linear_key(&self, id: String) -> Result<(), CoreError> {
        self.linear().remove_key(&id).map_err(failed)
    }

    /// « Actualiser »: Linear is read again in the background; the listener is told.
    pub fn refresh_linear(&self) {
        self.linear().request_refresh();
    }

    /// The end of a column was reached: its next page is read in the background; the listener
    /// is told.
    pub fn load_more_linear(&self, column: String) {
        self.linear().load_more(&column);
    }

    /// An issue dropped in another column (`LinearColumnView::key`): it moves at once, then
    /// Linear is told; back where it was if Linear refuses (the error says so). Waits for
    /// Linear: call it off the main thread.
    pub fn move_linear_issue(&self, issue_id: String, column: String) -> Result<(), CoreError> {
        self.linear().move_issue(&issue_id, &column).map_err(failed)
    }

    /// The main window opened or closed: Linear is read every 60 s, or every 5 min.
    pub fn set_linear_window_open(&self, open: bool) {
        self.linear().set_window_open(open);
    }

    /// « Lancer avec Claude »: opens the workspace in the editor with the prompt filled in (not
    /// sent), links the issue to the session that starts there, and moves the issue to « In
    /// Progress ». Put the workspace's editor window in front first. Waits for the editor and
    /// Linear: call it off the main thread. Returns the sentence to show.
    pub fn launch_linear_issue(
        &self,
        issue_id: String,
        workspace_id: i64,
    ) -> Result<String, CoreError> {
        let editor = self.launch_editor(workspace_id);
        self.linear()
            .launch(
                &issue_id,
                workspace_id,
                &editor.name,
                now_ms(),
                |workspace: &Workspace, prompt: &str| {
                    let link = launcher::extension_link(&editor, Some(prompt), None)
                        .map_err(|e| e.to_string())?;
                    open_then_link(&editor, &workspace.open_target(), &link)
                        .map_err(|e| e.to_string())
                },
            )
            .map_err(failed)
    }

    /// The issue of a page of the embedded Linear (its address), read from Linear when it is not
    /// on the board. `None` without a key for its Linear workspace or for an issue Linear does
    /// not show. May wait for Linear: call it off the main thread.
    pub fn linear_issue(&self, address: String) -> Result<Option<LinearIssueView>, CoreError> {
        let Some(page) = linear::issue_address(&address) else {
            return Ok(None);
        };
        let card = self
            .linear()
            .issue_card(&page.identifier, Some(&page.url_key), now_ms())
            .map_err(failed)?;
        let workspaces = self.registry()?;
        Ok(card.map(|card| issue_view(card, &workspaces)))
    }

    pub fn linear_workspace_settings(
        &self,
        workspace_id: i64,
    ) -> Result<LinearWorkspaceSettings, CoreError> {
        self.linear()
            .link_settings(workspace_id)
            .map(settings_view)
            .map_err(failed)
    }

    /// Links a workspace to a Linear workspace, a team, a project, and sets its label (empty:
    /// cleared). The listener is told.
    pub fn set_linear_workspace_settings(
        &self,
        workspace_id: i64,
        organization: String,
        team: String,
        project: String,
        label: String,
    ) -> Result<(), CoreError> {
        let some = |text: String| Some(text).filter(|t| !t.trim().is_empty());
        self.linear()
            .set_route(&Route {
                workspace_id,
                organization: some(organization),
                team: some(team),
                project: some(project),
                label: some(label),
            })
            .map_err(failed)
    }
}

/// « ELO-142 » for an issue page of the Linear web app (`https://linear.app/…/issue/ELO-142/…`),
/// `None` for any other address.
#[uniffi::export]
pub fn linear_issue_identifier(url: String) -> Option<String> {
    linear::issue_address(&url).map(|page| page.identifier)
}

impl MiradorCore {
    pub(crate) fn linear(&self) -> Arc<LinearService> {
        SERVICE
            .get_or_init(|| {
                let service = LinearService::new(
                    Arc::new(Keychain::linear()),
                    Arc::new(HttpTransport::default()),
                    Arc::new(self.handle.clone()),
                );
                service.start_polling();
                service
            })
            .clone()
    }
}

fn state_kind(kind: &str) -> LinearStateKind {
    match kind {
        "triage" => LinearStateKind::Triage,
        "backlog" => LinearStateKind::Backlog,
        "unstarted" => LinearStateKind::Unstarted,
        "started" => LinearStateKind::Started,
        "completed" => LinearStateKind::Completed,
        "canceled" => LinearStateKind::Canceled,
        _ => LinearStateKind::Other,
    }
}

fn shown_of(shown: LinearShown) -> Shown {
    Shown {
        filter: Filter {
            organizations: shown.organizations,
            teams: shown.teams,
            projects: shown.projects,
            labels: shown.labels,
            assignees: shown.assignees,
        },
        sort: match shown.sort {
            LinearSort::Updated => Sort::Updated,
            LinearSort::Priority => Sort::Priority,
            LinearSort::DueDate => Sort::DueDate,
            LinearSort::Team => Sort::Team,
        },
    }
}

fn sort_view(sort: Sort) -> LinearSortOption {
    LinearSortOption {
        sort: match sort {
            Sort::Updated => LinearSort::Updated,
            Sort::Priority => LinearSort::Priority,
            Sort::DueDate => LinearSort::DueDate,
            Sort::Team => LinearSort::Team,
        },
        title: sort.title().to_string(),
    }
}

fn facet_view(facet: Facet) -> LinearFacet {
    LinearFacet {
        kind: match facet.kind {
            FacetKind::Organization => LinearFacetKind::Organization,
            FacetKind::Team => LinearFacetKind::Team,
            FacetKind::Project => LinearFacetKind::Project,
            FacetKind::Label => LinearFacetKind::Label,
            FacetKind::Assignee => LinearFacetKind::Assignee,
        },
        title: facet.title,
        label: facet.label,
        active: facet.active,
        options: facet
            .options
            .into_iter()
            .map(|o| LinearFacetOption {
                id: o.id,
                title: o.title,
                detail: o.detail,
                section: o.section,
                selected: o.selected,
            })
            .collect(),
    }
}

fn connection_view(connection: ConnectionView) -> LinearConnectionView {
    LinearConnectionView {
        id: connection.id,
        name: connection.name,
        label: connection.label,
        error: connection.error,
    }
}

fn issue_view(card: Card, workspaces: &[Workspace]) -> LinearIssueView {
    LinearIssueView {
        choices: card
            .candidates
            .iter()
            .filter_map(|id| workspaces.iter().find(|w| w.id == *id))
            .map(|w| WorkspaceChoice {
                id: w.id,
                name: w.name.clone(),
                client: w.client.clone(),
            })
            .collect(),
        id: card.issue_id,
        identifier: card.identifier,
        title: card.title,
        url: card.url,
        column: card.column,
        state_label: card.state_label,
        state_kind: state_kind(&card.state_kind),
        workspace_id: card.workspace_id,
        workspace_name: card.workspace_name,
        route_label: card.route_label,
        session_id: card.session_id,
        session_state: card.session_state.map(state),
        status_label: card.status_label,
        pull_request_url: card.pull_request_url,
        team_name: card.team_name,
        organization_name: card.organization_name,
        assignee_name: card.assignee_name,
        labels: card.labels,
        priority_label: card.priority_label,
        urgent: card.urgent,
        due_label: card.due_label,
        overdue: card.overdue,
        can_launch: card.can_launch,
        columns: card.columns,
    }
}

fn board_view(board: Board, workspaces: &[Workspace]) -> LinearBoardView {
    LinearBoardView {
        connected: board.connected,
        subtitle: board.subtitle,
        error: board.error,
        syncing: board.syncing,
        to_launch_count: board.to_launch as u32,
        facets: board.facets.into_iter().map(facet_view).collect(),
        sorts: Sort::ALL.into_iter().map(sort_view).collect(),
        columns: board
            .columns
            .into_iter()
            .map(|c| LinearColumnView {
                kind: state_kind(&c.kind),
                key: c.key,
                title: c.title,
                empty_label: c.empty_label,
                issues: c
                    .cards
                    .into_iter()
                    .map(|card| issue_view(card, workspaces))
                    .collect(),
                more: c.more,
                loading: c.loading,
            })
            .collect(),
        empty_title: mirador_core::i18n::translate(board::NO_KEY),
        empty_message: mirador_core::i18n::translate(board::NO_KEY_HELP),
    }
}

fn key_status_view(status: KeyStatus) -> LinearKeyStatus {
    LinearKeyStatus {
        state: match status.state {
            KeyState::Unknown => LinearKeyState::Unknown,
            KeyState::Absent => LinearKeyState::Absent,
            KeyState::Present => LinearKeyState::Present,
        },
        label: status.label,
        error: status.error,
    }
}

fn settings_view(settings: LinkSettings) -> LinearWorkspaceSettings {
    LinearWorkspaceSettings {
        workspace_id: settings.route.workspace_id,
        organization: settings.route.organization.unwrap_or_default(),
        team: settings.route.team.unwrap_or_default(),
        project: settings.route.project.unwrap_or_default(),
        label: settings.route.label.unwrap_or_default(),
        link_label: settings.link_label,
        linked: settings.linked,
        links: settings
            .links
            .into_iter()
            .map(|l| LinearLinkOption {
                organization: l.organization,
                section: l.section,
                team: l.team.unwrap_or_default(),
                title: l.title,
                selected: l.selected,
            })
            .collect(),
        project_label: settings.project_label,
        projects: settings
            .projects
            .into_iter()
            .map(|p| LinearProjectOption {
                organization: p.organization,
                section: p.section,
                name: p.name,
                selected: p.selected,
            })
            .collect(),
        label_placeholder: settings.label_placeholder,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirador_core::linear::board::ColumnView;
    use mirador_core::model::{self, WorkspaceStatus};
    use std::path::PathBuf;

    fn workspace(id: i64, name: &str) -> Workspace {
        Workspace {
            id,
            key: format!("/code/{id}"),
            name: name.into(),
            client: Some("Atelier".into()),
            folders: vec![PathBuf::from(format!("/code/{id}"))],
            code_workspace: None,
            keywords: vec![],
            description: None,
            linear_team: Some("JAL".into()),
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Validated,
            sources: vec![],
            pinned: false,
            tags: Vec::new(),
        }
    }

    fn card() -> Card {
        Card {
            issue_id: "issue-142".into(),
            identifier: "ELO-142".into(),
            title: "Ajouter le scope studio".into(),
            url: "https://linear.app/a/issue/ELO-142".into(),
            column: "started:in progress".into(),
            state_label: "In Progress".into(),
            state_kind: "started".into(),
            workspace_id: None,
            workspace_name: None,
            route_label: board::NO_WORKSPACE.into(),
            candidates: vec![2, 9],
            session_id: Some("s1".into()),
            session_state: Some(model::SessionState::Waiting),
            status_label: Some("En attente".into()),
            pull_request_url: None,
            team_name: "Elouan".into(),
            organization_name: Some("Atelier Nord".into()),
            assignee_name: Some("Elouan".into()),
            labels: vec!["claude".into()],
            priority_label: Some("Urgente".into()),
            urgent: true,
            due_label: None,
            overdue: false,
            can_launch: false,
            columns: vec!["unstarted:todo".into(), "started:in progress".into()],
        }
    }

    #[test]
    fn cards_cross_the_bridge() {
        let workspaces = vec![workspace(1, "Portail"), workspace(2, "Bornes")];
        let view = issue_view(card(), &workspaces);
        assert_eq!(view.column, "started:in progress");
        assert_eq!(view.state_kind, LinearStateKind::Started);
        assert_eq!(view.columns.len(), 2);
        assert_eq!(view.session_state, Some(SessionState::Waiting));
        assert_eq!(view.choices.len(), 1, "unknown workspaces are left out");
        assert_eq!(view.choices[0].name, "Bornes");

        let board = Board {
            connected: true,
            subtitle: "Issues lues à l'instant.".into(),
            error: None,
            syncing: false,
            columns: vec![ColumnView {
                key: "started:in progress".into(),
                title: "In Progress".into(),
                kind: "started".into(),
                empty_label: "Aucune issue.".into(),
                cards: vec![card()],
                more: true,
                loading: false,
            }],
            to_launch: 0,
            facets: vec![],
        };
        let view = board_view(board, &workspaces);
        assert_eq!(view.columns[0].issues[0].identifier, "ELO-142");
        assert_eq!(view.columns[0].kind, LinearStateKind::Started);
        assert!(view.columns[0].more);
        assert_eq!(view.empty_title, "Aucune clé Linear enregistrée.");
        assert_eq!(view.sorts[0].title, "Dernière modification");
    }

    #[test]
    fn workspace_settings_cross_the_bridge() {
        let w = workspace(1, "Portail");
        let route = Route {
            workspace_id: 1,
            ..Route::default()
        };
        let view = settings_view(linear::choices::settings(route, Some(&w), &[]));
        assert_eq!((view.workspace_id, view.team.as_str()), (1, ""));
        assert_eq!(view.link_label, "JAL (mirador.json)");
        assert_eq!(view.label_placeholder, "Aucun");
        assert!(!view.linked && view.links.is_empty());
    }

    #[test]
    fn reads_issue_addresses() {
        assert_eq!(
            linear_issue_identifier("https://linear.app/a/issue/elo-142/titre".into()).as_deref(),
            Some("ELO-142")
        );
        assert_eq!(
            linear_issue_identifier("https://linear.app/a/inbox".into()),
            None
        );
    }
}
