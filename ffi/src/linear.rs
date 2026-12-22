//! Linear (V1.1), as Swift sees it: the board in words ready to draw (a column per state, read a
//! page at a time), its filters, search and order, an issue in full, moving one, the keys (one per Linear workspace),
//! what each workspace is linked to.
//! Launching an issue, creating one and changing it are in `linear_edit`.
//! The work is in `mirador_core::linear`; this file only crosses the bridge.

use super::{CoreError, MiradorCore, SessionState, WorkspaceChoice, failed, state};
use mirador_core::linear::api::HttpTransport;
use mirador_core::linear::board::{self, Board, Card, Shown};
use mirador_core::linear::choices::LinkSettings;
use mirador_core::linear::detail::{Detail, Related};
use mirador_core::linear::filter::{Facet, FacetKind, FacetOption, Filter, Sort};
use mirador_core::linear::secret::Keychain;
use mirador_core::linear::service::{ConnectionView, KeyState, KeyStatus};
use mirador_core::linear::{self, LinearService, Route, User};
use mirador_core::model::Workspace;
use mirador_core::util::now_ms;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

/// One service per process, like the core it reads.
static SERVICE: OnceLock<Arc<LinearService>> = OnceLock::new();

/// Linear's category of a state: what its column and its cards look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LinearPriority {
    None,
    Urgent,
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearLabel {
    pub name: String,
    /// `#rrggbb`, like every color here: Linear's.
    pub color: String,
}

/// A member of a Linear workspace, or the integration that wrote a comment (no id then).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearPerson {
    pub id: String,
    pub name: String,
    /// « CD », on its avatar.
    pub initials: String,
    /// The avatar's background.
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearIssueView {
    /// Linear's id, for `linear_issue_task`, `linear_issue_detail` and the changes.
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
    pub state_color: String,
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
    /// « ELO ».
    pub team_key: String,
    pub team_color: Option<String>,
    /// « Portail client ».
    pub project_name: Option<String>,
    pub project_color: Option<String>,
    /// Its Linear workspace, when several are read.
    pub organization_name: Option<String>,
    /// Who it is assigned to.
    pub assignee: Option<LinearPerson>,
    pub labels: Vec<LinearLabel>,
    pub priority: LinearPriority,
    /// « Urgente », « Haute », « Moyenne », « Basse ».
    pub priority_label: Option<String>,
    pub urgent: bool,
    /// « Pour le 12 décembre », « En retard, 3 décembre ».
    pub due_label: Option<String>,
    pub overdue: bool,
    /// When Linear last changed it: « il y a 2 h ».
    pub updated_label: String,
    /// Open and without a session: « Lancer avec Claude » is offered.
    pub can_launch: bool,
    /// The columns its team has (their keys): where it can be dropped, in its team's order.
    pub columns: Vec<String>,
}

/// An issue named by another: its parent, a sub-issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearRelatedIssue {
    /// For `linear_issue_detail`.
    pub id: String,
    pub identifier: String,
    pub title: String,
    pub url: String,
    pub state_label: String,
    pub state_kind: LinearStateKind,
    pub state_color: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearComment {
    pub id: String,
    pub author: LinearPerson,
    /// Markdown.
    pub body: String,
    /// « il y a 2 h », « 3 décembre ».
    pub at_label: String,
}

/// A pull request, a design, a link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearAttachment {
    pub title: String,
    pub subtitle: Option<String>,
    pub url: String,
}

/// An issue in full, in its panel.
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearIssueDetail {
    pub issue: LinearIssueView,
    /// Markdown; empty without one. The addresses of its images (and of the comments') are good
    /// for an hour.
    pub description: String,
    /// « Créée le 3 décembre par Camille ».
    pub created_label: String,
    /// « Modifiée il y a 2 h ».
    pub updated_label: String,
    pub parent: Option<LinearRelatedIssue>,
    pub children: Vec<LinearRelatedIssue>,
    /// Oldest first.
    pub comments: Vec<LinearComment>,
    /// Linear has older ones.
    pub more_comments: bool,
    pub attachments: Vec<LinearAttachment>,
}

/// The page's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LinearSort {
    Updated,
    Priority,
    DueDate,
    Team,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearSortOption {
    pub sort: LinearSort,
    /// « Dernière modification ».
    pub title: String,
}

/// What the user chose to see: the options' ids, as the board gave them; empty lists: all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearShown {
    pub organizations: Vec<String>,
    pub teams: Vec<String>,
    pub projects: Vec<String>,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub sort: LinearSort,
    /// As typed: words of the title or the description, « ELO-142 », « 142 ».
    pub search: String,
    /// The keys of the columns not shown (`LinearColumnOption::key`); they are not read.
    pub hidden_columns: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LinearFacetKind {
    /// The Linear workspaces, when several are read.
    Organization,
    Team,
    Project,
    Label,
    /// « Moi », « Sans assignation », the members.
    Assignee,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearFacetOption {
    pub id: String,
    /// « Produit », « Portail client », « Sans projet ».
    pub title: String,
    /// A team's key, « ELO ».
    pub detail: Option<String>,
    /// Its Linear workspace, when several are read: a title over its options.
    pub section: Option<String>,
    /// A label's, a team's, a project's, a member's avatar.
    pub color: Option<String>,
    /// A member's.
    pub initials: Option<String>,
    pub selected: bool,
}

/// A filter of the page, several choices at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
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
#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearColumnView {
    /// For `load_more_linear` and `move_linear_issue`.
    pub key: String,
    /// « Todo », « In Progress », as the teams named it.
    pub title: String,
    pub kind: LinearStateKind,
    pub color: String,
    /// « Aucune issue. », « Aucune issue pour « import ». », « Lecture… »
    pub empty_label: String,
    pub issues: Vec<LinearIssueView>,
    /// Linear has more: its next page comes with `load_more_linear`.
    pub more: bool,
    /// A page is being read.
    pub loading: bool,
}

/// A column to show or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearColumnOption {
    /// For `LinearShown::hidden_columns`.
    pub key: String,
    pub title: String,
    pub kind: LinearStateKind,
    pub color: String,
    pub shown: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearBoardView {
    /// A key is saved (or the keychain is still being read).
    pub connected: bool,
    /// « Issues lues il y a 2 min. »
    pub subtitle: String,
    /// The last reading failed: the issues shown are the previous reading's.
    pub error: Option<String>,
    pub syncing: bool,
    /// A column per state, in the workflow's order: those shown.
    pub columns: Vec<LinearColumnView>,
    /// Every column of the teams kept, in the same order.
    pub column_options: Vec<LinearColumnOption>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum LinearKeyState {
    /// The keychain has not been read yet.
    Unknown,
    Absent,
    Present,
}

/// « Réglages › Intégrations › Linear ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearKeyStatus {
    pub state: LinearKeyState,
    /// « Aucune clé enregistrée. », « Connecté à Atelier Nord et Studio Bleu. »
    pub label: String,
    /// The last readings' failure.
    pub error: Option<String>,
}

/// A Linear workspace and its key, in « Réglages › Clés API ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearProjectOption {
    pub organization: String,
    pub section: String,
    pub name: String,
    pub selected: bool,
}

/// A workspace's Linear settings, on its page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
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

    /// An issue in full (`LinearIssueView::id`, `LinearRelatedIssue::id`), read from Linear; the
    /// board's copy follows, and the listener is told when it changed. Read only. Waits for
    /// Linear: call it off the main thread.
    pub fn linear_issue_detail(&self, issue_id: String) -> Result<LinearIssueDetail, CoreError> {
        let detail = self
            .linear()
            .issue_detail(&issue_id, now_ms())
            .map_err(failed)?;
        let workspaces = self.registry()?;
        Ok(detail_view(detail, &workspaces))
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
        search: shown.search,
        hidden_columns: shown.hidden_columns,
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
        options: option_views(facet.options),
    }
}

pub(crate) fn option_views(options: Vec<FacetOption>) -> Vec<LinearFacetOption> {
    options
        .into_iter()
        .map(|o| LinearFacetOption {
            id: o.id,
            title: o.title,
            detail: o.detail,
            section: o.section,
            color: o.color,
            initials: o.initials,
            selected: o.selected,
        })
        .collect()
}

fn connection_view(connection: ConnectionView) -> LinearConnectionView {
    LinearConnectionView {
        id: connection.id,
        name: connection.name,
        label: connection.label,
        error: connection.error,
    }
}

/// Linear's scale.
fn priority(scale: u8) -> LinearPriority {
    match scale {
        1 => LinearPriority::Urgent,
        2 => LinearPriority::High,
        3 => LinearPriority::Medium,
        4 => LinearPriority::Low,
        _ => LinearPriority::None,
    }
}

fn person_view(user: User) -> LinearPerson {
    LinearPerson {
        id: user.id,
        name: user.name,
        initials: user.initials,
        color: user.color,
    }
}

fn related_view(issue: Related) -> LinearRelatedIssue {
    LinearRelatedIssue {
        id: issue.id,
        identifier: issue.identifier,
        title: issue.title,
        url: issue.url,
        state_kind: state_kind(&issue.state.kind),
        state_label: issue.state.name,
        state_color: issue.state.color,
    }
}

fn detail_view(detail: Detail, workspaces: &[Workspace]) -> LinearIssueDetail {
    LinearIssueDetail {
        issue: issue_view(detail.card, workspaces),
        description: detail.description,
        created_label: detail.created_label,
        updated_label: detail.updated_label,
        parent: detail.parent.map(related_view),
        children: detail.children.into_iter().map(related_view).collect(),
        comments: detail
            .comments
            .into_iter()
            .map(|c| LinearComment {
                id: c.id,
                author: person_view(c.author),
                body: c.body,
                at_label: c.at_label,
            })
            .collect(),
        more_comments: detail.more_comments,
        attachments: detail
            .attachments
            .into_iter()
            .map(|a| LinearAttachment {
                title: a.title,
                subtitle: a.subtitle,
                url: a.url,
            })
            .collect(),
    }
}

pub(crate) fn issue_view(card: Card, workspaces: &[Workspace]) -> LinearIssueView {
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
        state_color: card.state_color,
        workspace_id: card.workspace_id,
        workspace_name: card.workspace_name,
        route_label: card.route_label,
        session_id: card.session_id,
        session_state: card.session_state.map(state),
        status_label: card.status_label,
        pull_request_url: card.pull_request_url,
        team_name: card.team_name,
        team_key: card.team_key,
        team_color: card.team_color,
        project_name: card.project_name,
        project_color: card.project_color,
        organization_name: card.organization_name,
        assignee: card.assignee.map(person_view),
        labels: card
            .labels
            .into_iter()
            .map(|l| LinearLabel {
                name: l.name,
                color: l.color,
            })
            .collect(),
        priority: priority(card.priority),
        priority_label: card.priority_label,
        urgent: card.urgent,
        due_label: card.due_label,
        overdue: card.overdue,
        updated_label: card.updated_label,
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
                color: c.color,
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
        column_options: board
            .column_options
            .into_iter()
            .map(|c| LinearColumnOption {
                kind: state_kind(&c.kind),
                key: c.key,
                title: c.title,
                color: c.color,
                shown: c.shown,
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
    use mirador_core::linear::board::{ColumnOption, ColumnView};
    use mirador_core::linear::detail::{Attachment, Comment};
    use mirador_core::linear::{IssueState, Label};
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

    fn camille() -> User {
        User {
            id: "user-2".into(),
            name: "Camille".into(),
            initials: "CD".into(),
            color: "#4cb782".into(),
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
            state_color: "#f2c94c".into(),
            workspace_id: None,
            workspace_name: None,
            route_label: board::NO_WORKSPACE.into(),
            candidates: vec![2, 9],
            session_id: Some("s1".into()),
            session_state: Some(model::SessionState::Waiting),
            status_label: Some("En attente".into()),
            pull_request_url: None,
            team_name: "Elouan".into(),
            team_key: "ELO".into(),
            team_color: Some("#5e6ad2".into()),
            project_name: Some("Portail client".into()),
            project_color: None,
            organization_name: Some("Atelier Nord".into()),
            assignee: Some(camille()),
            labels: vec![Label {
                name: "claude".into(),
                color: "#eb5757".into(),
            }],
            priority: 1,
            priority_label: Some("Urgente".into()),
            urgent: true,
            due_label: None,
            overdue: false,
            updated_label: "il y a 2 h".into(),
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
        assert_eq!(view.assignee.unwrap().initials, "CD");
        assert_eq!(view.labels[0].color, "#eb5757");
        assert_eq!(view.priority, LinearPriority::Urgent);
        assert_eq!(
            (priority(0), priority(4)),
            (LinearPriority::None, LinearPriority::Low)
        );

        let board = Board {
            connected: true,
            subtitle: "Issues lues à l'instant.".into(),
            error: None,
            syncing: false,
            columns: vec![ColumnView {
                key: "started:in progress".into(),
                title: "In Progress".into(),
                kind: "started".into(),
                color: "#f2c94c".into(),
                empty_label: "Aucune issue.".into(),
                cards: vec![card()],
                more: true,
                loading: false,
            }],
            column_options: vec![ColumnOption {
                key: "completed:done".into(),
                title: "Done".into(),
                kind: "completed".into(),
                color: "#5e6ad2".into(),
                shown: false,
            }],
            to_launch: 0,
            facets: vec![],
        };
        let view = board_view(board, &workspaces);
        assert_eq!(view.columns[0].issues[0].identifier, "ELO-142");
        assert_eq!(view.columns[0].kind, LinearStateKind::Started);
        assert!(view.columns[0].more);
        assert_eq!(view.columns[0].color, "#f2c94c");
        assert_eq!(view.column_options[0].kind, LinearStateKind::Completed);
        assert!(!view.column_options[0].shown);
        assert_eq!(view.empty_title, "Aucune clé Linear enregistrée.");
        assert_eq!(view.sorts[0].title, "Dernière modification");
    }

    #[test]
    fn what_is_shown_crosses_the_bridge() {
        let shown = shown_of(LinearShown {
            organizations: vec![],
            teams: vec!["team-elo".into()],
            projects: vec![],
            labels: vec![],
            assignees: vec![],
            sort: LinearSort::Priority,
            search: "import".into(),
            hidden_columns: vec!["completed:done".into()],
        });
        assert_eq!(shown.filter.teams, ["team-elo"]);
        assert_eq!(shown.sort, Sort::Priority);
        assert_eq!(shown.search, "import");
        assert!(shown.hides("completed:done"));
    }

    #[test]
    fn an_issue_in_full_crosses_the_bridge() {
        let related = |id: &str| Related {
            id: id.into(),
            identifier: "ELO-100".into(),
            title: "Portail".into(),
            url: "https://linear.app/a/issue/ELO-100".into(),
            state: IssueState {
                id: "state-done".into(),
                name: "Done".into(),
                kind: "completed".into(),
                color: "#5e6ad2".into(),
            },
        };
        let view = detail_view(
            Detail {
                card: card(),
                description: "## But".into(),
                created_label: "Créée le 3 décembre par Camille".into(),
                updated_label: "Modifiée il y a 2 h".into(),
                parent: Some(related("issue-100")),
                children: vec![related("issue-150"), related("issue-151")],
                comments: vec![Comment {
                    id: "comment-1".into(),
                    author: camille(),
                    body: "Vu".into(),
                    at_label: "il y a 2 h".into(),
                }],
                more_comments: true,
                attachments: vec![Attachment {
                    title: "#12 Scope studio".into(),
                    subtitle: None,
                    url: "https://github.com/a/b/pull/12".into(),
                }],
            },
            &[],
        );
        assert_eq!(view.issue.identifier, "ELO-142");
        assert_eq!(view.description, "## But");
        let parent = view.parent.unwrap();
        assert_eq!(parent.state_label, "Done");
        assert_eq!(parent.state_kind, LinearStateKind::Completed);
        assert_eq!(view.children[1].id, "issue-151");
        assert_eq!(view.comments[0].author.name, "Camille");
        assert!(view.more_comments);
        assert_eq!(view.attachments[0].title, "#12 Scope studio");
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
