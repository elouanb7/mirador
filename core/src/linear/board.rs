//! The Linear page in words ready to draw: a column per state, as Linear draws its board
//! ([`super::columns`]), each with the issues read so far and whether Linear has more. On each
//! card, Mirador's side: the workspace it goes to, the session linked, the pull request.

use super::api::WorkflowState;
use super::columns::{self, Column};
use super::filter::{self, Facet, Filter, Sort, Source};
use super::links::is_pending;
use super::routing::{self, Target};
use super::{Issue, Label, Link, User, detail};
use crate::model::{Session, SessionState};
use crate::present;
use chrono::{NaiveDate, TimeZone};

/// An issue on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub issue_id: String,
    /// « ELO-142 ».
    pub identifier: String,
    pub title: String,
    pub url: String,
    /// Its column ([`columns::key`]).
    pub column: String,
    /// Linear's state: « Todo », « In Progress ».
    pub state_label: String,
    /// Linear's category of that state: `backlog`, `started`…
    pub state_kind: String,
    /// Linear's, `#rrggbb`.
    pub state_color: String,
    pub workspace_id: Option<i64>,
    pub workspace_name: Option<String>,
    /// Why this workspace: « Projet Portail client », « Équipe ELO »; « Workspace à choisir »
    /// without one.
    pub route_label: String,
    /// Without a workspace: the likeliest ones, for the choice.
    pub candidates: Vec<i64>,
    pub session_id: Option<String>,
    pub session_state: Option<SessionState>,
    /// The badge: the session's state (« En cours »), « Session attendue », « PR #12 »; `None`
    /// without a session nor a pull request.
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
    /// Its Linear workspace, « Atelier Nord », when several are read.
    pub organization_name: Option<String>,
    /// Who it is assigned to.
    pub assignee: Option<User>,
    pub labels: Vec<Label>,
    /// Linear's scale: 1 urgent, 2 high, 3 medium, 4 low, 0 none.
    pub priority: u8,
    /// « Urgente », « Haute », « Moyenne », « Basse »; `None` without one.
    pub priority_label: Option<String>,
    /// « Urgente »: worth a stronger color.
    pub urgent: bool,
    /// « Pour le 12 décembre », « Pour demain », « En retard, 3 décembre »; `None` without a due
    /// date, or once done or canceled.
    pub due_label: Option<String>,
    pub overdue: bool,
    /// When Linear last changed it: « il y a 2 h ».
    pub updated_label: String,
    /// Open and without a session: « Lancer avec Claude » is offered.
    pub can_launch: bool,
    /// The columns its team has: where it can be dropped (its own included), in its team's
    /// order. Empty while its team's workflow is not read.
    pub columns: Vec<String>,
}

// Translated where shown ([`crate::i18n::translate`]).
pub const NO_WORKSPACE: &str = tr_key!("Workspace à choisir");
pub const SESSION_EXPECTED: &str = tr_key!("Session attendue");
pub const SESSION_LINKED: &str = tr_key!("Session liée");

/// A session is linked, or about to be.
pub fn with_claude(link: Option<&Link>, now: i64) -> bool {
    link.is_some_and(|l| l.session_id.is_some() || is_pending(l, now))
}

/// An issue's card; `states` are its Linear workspace's (its team's tell where it can go).
pub fn card(
    issue: &Issue,
    targets: &[Target],
    link: Option<&Link>,
    sessions: &[Session],
    states: &[WorkflowState],
    now: i64,
) -> Card {
    let routing = routing::route(issue, targets, link);
    let workspace = routing
        .workspace_id
        .and_then(|id| targets.iter().find(|t| t.workspace.id == id))
        .map(|t| t.workspace);
    let session = link
        .and_then(|l| l.session_id.as_deref())
        .and_then(|id| sessions.iter().find(|s| s.session_id == id));
    let session_state = session.map(|s| {
        if s.ended_at.is_some() {
            SessionState::Idle
        } else {
            s.state
        }
    });
    let pull_request = issue.pull_requests.first();
    let closed = issue.state.is_closed();
    let today = local_date(now);
    let due: Option<NaiveDate> = issue
        .due_date
        .as_ref()
        .filter(|_| !closed)
        .and_then(|d| d.parse().ok());
    let status_label = match (session_state, link) {
        (Some(state), _) => Some(state.label().to_string()),
        (None, Some(l)) if l.session_id.is_some() => Some(crate::i18n::translate(SESSION_LINKED)),
        (None, Some(l)) if is_pending(l, now) => Some(crate::i18n::translate(SESSION_EXPECTED)),
        _ => pull_request.map(|pr| pr.label()),
    };
    Card {
        issue_id: issue.id.clone(),
        identifier: issue.identifier.clone(),
        title: issue.title.clone(),
        url: issue.url.clone(),
        column: columns::key_of(&issue.state),
        state_label: issue.state.name.clone(),
        state_kind: issue.state.kind.clone(),
        state_color: issue.state.color.clone(),
        workspace_id: workspace.map(|w| w.id),
        workspace_name: workspace.map(|w| w.name.clone()),
        route_label: routing
            .reason
            .map(|reason| routing::reason_label(reason, issue))
            .unwrap_or_else(|| crate::i18n::translate(NO_WORKSPACE)),
        candidates: routing.candidates,
        session_id: session
            .map(|s| s.session_id.clone())
            .or_else(|| link.and_then(|l| l.session_id.clone())),
        session_state,
        status_label,
        pull_request_url: pull_request.map(|pr| pr.url.clone()),
        team_name: issue.team.name.clone(),
        team_key: issue.team.key.clone(),
        team_color: issue.team.color.clone(),
        project_name: issue.project.as_ref().map(|p| p.name.clone()),
        project_color: issue.project.as_ref().and_then(|p| p.color.clone()),
        organization_name: None,
        assignee: issue.assignee.clone(),
        labels: issue.labels.clone(),
        priority: issue.priority,
        priority_label: priority_label(issue.priority).map(str::to_string),
        urgent: issue.priority == 1,
        overdue: due.is_some_and(|due| due < today),
        due_label: due.map(|due| due_words(due, today)),
        updated_label: detail::millis(&issue.updated_at)
            .map(|at| present::ago(now, at))
            .unwrap_or_default(),
        can_launch: !closed && !with_claude(link, now),
        columns: columns::keys_of_team(states, &issue.team.id),
    }
}

/// Linear's priorities; `None` without one.
pub fn priority_label(priority: u8) -> Option<&'static str> {
    match priority {
        1 => Some(tr!("Urgente")),
        2 => Some(tr!("Haute")),
        3 => Some(tr!("Moyenne")),
        4 => Some(tr!("Basse")),
        _ => None,
    }
}

fn local_date(at_ms: i64) -> NaiveDate {
    chrono::Local
        .timestamp_millis_opt(at_ms)
        .single()
        .map(|at| at.date_naive())
        .unwrap_or_default()
}

fn due_words(due: NaiveDate, today: NaiveDate) -> String {
    match (due - today).num_days() {
        0 => tr!("Pour aujourd'hui").to_string(),
        1 => tr!("Pour demain").to_string(),
        days if days < 0 => tr!("En retard, {0}", present::date_in_year(due, today)),
        _ => tr!("Pour le {0}", present::date_in_year(due, today)),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnView {
    /// [`columns::key`]: to hand back to load more, or to drop an issue there.
    pub key: String,
    /// « In Progress », as the teams named it.
    pub title: String,
    /// Linear's category: `backlog`, `unstarted`, `started`, `completed`, `canceled`, `triage`.
    pub kind: String,
    /// Linear's, the first team's: `#rrggbb`.
    pub color: String,
    pub empty_label: String,
    pub cards: Vec<Card>,
    /// Linear has more: « Voir plus » reads the next page.
    pub more: bool,
    /// A page is being read.
    pub loading: bool,
}

/// A column the page can show or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnOption {
    /// [`columns::key`], for [`Shown::hidden_columns`].
    pub key: String,
    pub title: String,
    pub kind: String,
    pub color: String,
    pub shown: bool,
}

/// Where the reading of Linear stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncInfo {
    pub has_key: bool,
    /// Last successful reading.
    pub fetched_at: Option<i64>,
    /// Last failure, in words; the issues of the last reading stay.
    pub error: Option<String>,
    pub syncing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// A key is saved.
    pub connected: bool,
    /// « Issues lues il y a 2 min. »
    pub subtitle: String,
    pub error: Option<String>,
    pub syncing: bool,
    /// Those shown.
    pub columns: Vec<ColumnView>,
    /// Every column of the teams kept, in the board's order.
    pub column_options: Vec<ColumnOption>,
    /// For the sidebar, whatever the filters: the issues assigned to the user, still to do, that
    /// no session took.
    pub to_launch: usize,
    pub facets: Vec<Facet>,
}

/// What the page shows of the issues, as the user chose it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    pub filter: Filter,
    pub sort: Sort,
    /// As typed ([`super::search`]).
    pub search: String,
    /// The columns not shown ([`columns::key`]), which are not read either.
    pub hidden_columns: Vec<String>,
}

impl Shown {
    pub fn hides(&self, column: &str) -> bool {
        self.hidden_columns.iter().any(|key| key == column)
    }
}

/// A column and what was read of it, in every Linear workspace.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub column: Column,
    pub issues: Vec<Issue>,
    pub more: bool,
    pub loading: bool,
}

/// What a board is made of: the pages read, then Mirador's side.
#[derive(Clone, Copy)]
pub struct Input<'a> {
    /// Every column, those not shown too.
    pub columns: &'a [Loaded],
    /// The Linear workspaces read.
    pub sources: &'a [Source],
    pub targets: &'a [Target<'a>],
    pub links: &'a [Link],
    pub sessions: &'a [Session],
    pub sync: &'a SyncInfo,
    /// The ids of the issues assigned to the user and still to do, every Linear workspace's.
    pub mine: &'a [String],
}

// Translated where shown ([`crate::i18n::translate`]).
pub const NO_KEY: &str = tr_key!("Aucune clé Linear enregistrée.");
pub const NO_KEY_HELP: &str = tr_key!(
    "Une clé personnelle Linear ouvre son workspace Linear : ses issues s'affichent ici, une colonne par état, comme dans Linear."
);

/// The columns in order, their issues in the order asked for.
pub fn build(input: &Input, shown: &Shown, now: i64) -> Board {
    let Input {
        targets,
        links,
        sessions,
        sync,
        sources,
        ..
    } = *input;
    let link_of = |issue: &Issue| links.iter().find(|l| l.issue_id == issue.id);
    let to_launch = input
        .mine
        .iter()
        .filter(|id| !with_claude(links.iter().find(|l| &l.issue_id == *id), now))
        .count();
    let filter = filter::effective(&shown.filter, sources);
    let facets = filter::facets(&filter, sources);
    let filtered = facets.iter().any(|f| f.active);
    let states_of = |issue: &Issue| -> &[WorkflowState] {
        sources
            .iter()
            .find(|s| Some(&s.organization) == issue.organization.as_ref())
            .map_or(&[], |s| s.catalog.states.as_slice())
    };
    let columns = if sync.has_key { input.columns } else { &[] };
    let column_options = columns
        .iter()
        .map(|loaded| ColumnOption {
            key: loaded.column.key.clone(),
            title: loaded.column.title.clone(),
            kind: loaded.column.kind.clone(),
            color: loaded.column.color.clone(),
            shown: !shown.hides(&loaded.column.key),
        })
        .collect();
    let searched = shown.search.trim();
    let columns: Vec<ColumnView> = columns
        .iter()
        .filter(|loaded| !shown.hides(&loaded.column.key))
        .map(|loaded| {
            let mut issues = loaded.issues.clone();
            filter::sort(&mut issues, shown.sort);
            ColumnView {
                key: loaded.column.key.clone(),
                title: loaded.column.title.clone(),
                kind: loaded.column.kind.clone(),
                color: loaded.column.color.clone(),
                empty_label: if loaded.loading {
                    tr!("Lecture…").to_string()
                } else if !searched.is_empty() {
                    tr!("Aucune issue pour « {0} ».", searched)
                } else if filtered {
                    tr!("Aucune issue avec ces filtres.").to_string()
                } else {
                    tr!("Aucune issue.").to_string()
                },
                cards: issues
                    .iter()
                    .map(|issue| Card {
                        organization_name: issue
                            .organization
                            .as_ref()
                            .filter(|_| sources.len() > 1)
                            .map(|o| o.name.clone()),
                        ..card(
                            issue,
                            targets,
                            link_of(issue),
                            sessions,
                            states_of(issue),
                            now,
                        )
                    })
                    .collect(),
                more: loaded.more,
                loading: loaded.loading,
            }
        })
        .collect();
    Board {
        connected: sync.has_key,
        subtitle: subtitle(sync, now),
        error: sync.error.clone().filter(|_| sync.has_key),
        syncing: sync.syncing,
        to_launch,
        columns,
        column_options,
        facets,
    }
}

/// « Issues lues il y a 2 min. »; without a key, what the page shows.
pub fn subtitle(sync: &SyncInfo, now: i64) -> String {
    match (sync.fetched_at, sync.syncing) {
        _ if !sync.has_key => tr!("Issues de Linear.").to_string(),
        (Some(at), _) => tr!("Issues lues {0}.", present::ago(now, at)),
        (None, true) => tr!("Lecture de Linear…").to_string(),
        (None, false) => tr!("Issues de Linear.").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linear::Route;
    use crate::linear::filter::tests::atelier;
    use crate::linear::routing::targets;
    use crate::linear::routing::tests::{issues, registry};
    use std::path::PathBuf;

    const NOW: i64 = 10_000_000;

    fn session(id: &str, state: SessionState) -> Session {
        Session {
            session_id: id.into(),
            workspace_id: Some(2),
            title: None,
            state,
            cwd: PathBuf::from("/code/2"),
            transcript_path: None,
            entrypoint: Some("claude-vscode".into()),
            started_at: 0,
            last_activity_at: NOW,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    fn link(issue_id: &str, identifier: &str, session: Option<&str>, launched_at: i64) -> Link {
        Link {
            issue_id: issue_id.into(),
            identifier: identifier.into(),
            workspace_id: Some(2),
            session_id: session.map(str::to_string),
            launched_at,
            linked_at: session.map(|_| launched_at),
        }
    }

    fn sync() -> SyncInfo {
        SyncInfo {
            has_key: true,
            fetched_at: Some(NOW - 120_000),
            error: None,
            syncing: false,
        }
    }

    /// « Atelier Nord »'s columns, the fixtures' issues in theirs.
    fn loaded() -> Vec<Loaded> {
        let source = atelier();
        let mut all = issues();
        for issue in &mut all {
            issue.organization = Some(source.organization.clone());
        }
        columns::columns(&[source], |_, _| true)
            .into_iter()
            .map(|column| Loaded {
                issues: all
                    .iter()
                    .filter(|i| columns::key_of(&i.state) == column.key)
                    .cloned()
                    .collect(),
                more: column.key == "unstarted:todo",
                loading: false,
                column,
            })
            .collect()
    }

    fn board(targets: &[Target], links: &[Link], sessions: &[Session], sync: &SyncInfo) -> Board {
        let columns = loaded();
        let sources = [atelier()];
        let input = Input {
            columns: &columns,
            sources: &sources,
            targets,
            links,
            sessions,
            sync,
            mine: &["issue-142".into(), "issue-stu-3".into()],
        };
        build(&input, &Shown::default(), NOW)
    }

    fn column<'a>(board: &'a Board, title: &str) -> &'a ColumnView {
        board.columns.iter().find(|c| c.title == title).unwrap()
    }

    fn identifiers(column: &ColumnView) -> Vec<&str> {
        column.cards.iter().map(|c| c.identifier.as_str()).collect()
    }

    #[test]
    fn a_column_per_state_with_mirador_on_the_cards() {
        let mut workspaces = registry();
        // No team on « Mirador », nor its name: MIR-7 matches nothing.
        workspaces[2].linear_team = None;
        workspaces[2].name = "Tour".into();
        let routes = vec![Route {
            workspace_id: 1,
            project: Some("Portail client".into()),
            ..Route::default()
        }];
        let targets = targets(&workspaces, &routes);
        let links = vec![
            link("issue-143", "ELO-143", Some("s1"), NOW - 60_000),
            // Launched a minute ago, no session yet.
            link("issue-stu-3", "STU-3", None, NOW - 60_000),
        ];
        let sessions = vec![session("s1", SessionState::Running)];
        let board = board(&targets, &links, &sessions, &sync());

        let titles: Vec<&str> = board.columns.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Backlog",
                "Todo",
                "In Progress",
                "In Review",
                "Bloquée",
                "Done",
                "Canceled"
            ]
        );
        assert_eq!(identifiers(column(&board, "Todo")), ["ELO-142", "STU-3"]);
        assert_eq!(identifiers(column(&board, "Backlog")), ["ELO-143"]);
        assert_eq!(identifiers(column(&board, "In Review")), ["JAL-12"]);
        assert_eq!(identifiers(column(&board, "In Progress")), ["MIR-7"]);
        assert!(column(&board, "Todo").more);
        assert_eq!(column(&board, "Done").empty_label, "Aucune issue.");
        // STU-3 has a session coming: only ELO-142 is left to launch.
        assert_eq!(board.to_launch, 1);
        assert_eq!(board.subtitle, "Issues lues il y a 2 min.");

        let todo = &column(&board, "Todo").cards[0];
        assert!(todo.can_launch);
        assert_eq!(todo.column, "unstarted:todo");
        assert_eq!(todo.state_kind, "unstarted");
        assert_eq!(todo.workspace_name.as_deref(), Some("Portail client"));
        assert_eq!(todo.route_label, "Projet Portail client");
        assert_eq!(todo.status_label, None);
        assert_eq!(todo.assignee.as_ref().unwrap().name, "Elouan");
        assert_eq!(todo.assignee.as_ref().unwrap().initials, "EB");
        assert_eq!(todo.labels[0].name, "claude");
        assert_eq!(todo.labels[0].color, "#eb5757");
        assert_eq!((todo.priority, todo.team_key.as_str()), (2, "ELO"));
        assert_eq!(todo.state_color, "#e2e2e2");
        assert_eq!(todo.team_color.as_deref(), Some("#5e6ad2"));
        assert_eq!(todo.project_name.as_deref(), Some("Portail client"));
        assert_eq!(todo.project_color.as_deref(), Some("#4cb782"));
        assert_eq!(
            todo.columns,
            [
                "backlog:backlog",
                "unstarted:todo",
                "started:in progress",
                "started:in review",
                "completed:done",
                "canceled:canceled"
            ],
            "the columns of team ELO"
        );

        let running = &column(&board, "Backlog").cards[0];
        assert!(!running.can_launch);
        assert_eq!(running.workspace_id, Some(2));
        assert_eq!(running.route_label, "Lancée depuis Mirador");
        assert_eq!(running.session_id.as_deref(), Some("s1"));
        assert_eq!(running.session_state, Some(SessionState::Running));
        assert_eq!(running.status_label.as_deref(), Some("En cours"));
        assert_eq!(
            column(&board, "Todo").cards[1].status_label.as_deref(),
            Some(SESSION_EXPECTED)
        );

        let review = &column(&board, "In Review").cards[0];
        assert_eq!(review.status_label.as_deref(), Some("PR #12"));
        assert_eq!(
            review.pull_request_url.as_deref(),
            Some("https://github.com/atelier/portail/pull/12")
        );
        assert!(review.can_launch, "open, no session");

        // MIR-7 matches nothing: a choice; its team's workflow is not read.
        let unrouted = &column(&board, "In Progress").cards[0];
        assert_eq!(unrouted.workspace_id, None);
        assert_eq!(unrouted.route_label, NO_WORKSPACE);
        assert!(!unrouted.candidates.is_empty());
        assert!(unrouted.columns.is_empty());
    }

    #[test]
    fn sorted_as_asked_and_filters_said() {
        let workspaces = registry();
        let targets = targets(&workspaces, &[]);
        let mut columns = loaded();
        // Todo holds STU-3 (priority 3) and ELO-142 (priority 2), and a late one done.
        let mut done = issues().remove(0);
        done.state.name = "Done".into();
        done.state.kind = "completed".into();
        done.due_date = Some("2020-01-01".into());
        columns[5].issues.push(done);
        let sources = [atelier()];
        let sync = sync();
        let input = Input {
            columns: &columns,
            sources: &sources,
            targets: &targets,
            links: &[],
            sessions: &[],
            sync: &sync,
            mine: &[],
        };
        let shown = Shown {
            filter: Filter {
                teams: vec!["team-jal".into()],
                ..Filter::default()
            },
            sort: Sort::Priority,
            ..Shown::default()
        };
        let board = build(&input, &shown, NOW);
        assert_eq!(
            board.columns[0].empty_label,
            "Aucune issue avec ces filtres."
        );
        assert_eq!(identifiers(&board.columns[1]), ["ELO-142", "STU-3"]);
        let done = &board.columns[5].cards[0];
        assert!(!done.can_launch);
        assert_eq!(done.due_label, None, "no due date once done");
        let first = &board.columns[1].cards[0];
        assert_eq!(first.priority_label.as_deref(), Some("Haute"));
        assert_eq!(first.organization_name, None);
        let team = board
            .facets
            .iter()
            .find(|f| f.kind == filter::FacetKind::Team)
            .unwrap();
        assert_eq!(team.label, "Jalon");
    }

    #[test]
    fn hidden_columns_stay_offered() {
        let workspaces = registry();
        let targets = targets(&workspaces, &[]);
        let columns = loaded();
        let sources = [atelier()];
        let sync = sync();
        let input = Input {
            columns: &columns,
            sources: &sources,
            targets: &targets,
            links: &[],
            sessions: &[],
            sync: &sync,
            mine: &[],
        };
        let shown = Shown {
            hidden_columns: vec!["canceled:canceled".into(), "started:gone".into()],
            search: " scope ".into(),
            ..Shown::default()
        };
        let board = build(&input, &shown, NOW);
        assert_eq!(board.columns.len(), 6);
        assert!(board.columns.iter().all(|c| c.kind != "canceled"));
        assert_eq!(board.column_options.len(), 7);
        let hidden: Vec<&str> = board
            .column_options
            .iter()
            .filter(|o| !o.shown)
            .map(|o| o.title.as_str())
            .collect();
        assert_eq!(hidden, ["Canceled"]);
        assert_eq!(board.columns[0].color, "#bec2c8");
        assert_eq!(
            column(&board, "Done").empty_label,
            "Aucune issue pour « scope »."
        );
    }

    #[test]
    fn due_dates_in_words() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let words = |due: &str| due_words(day(due), day("2026-12-10"));
        assert_eq!(words("2026-12-10"), "Pour aujourd'hui");
        assert_eq!(words("2026-12-11"), "Pour demain");
        assert_eq!(words("2026-12-31"), "Pour le 31 décembre");
        assert_eq!(words("2027-03-01"), "Pour le 1er mars 2027");
        assert_eq!(words("2026-12-03"), "En retard, 3 décembre");
        crate::i18n::with_language(crate::i18n::Language::En, || {
            assert_eq!(words("2026-12-31"), "Due December 31");
            assert_eq!(words("2027-03-01"), "Due March 1, 2027");
            assert_eq!(words("2026-12-03"), "Overdue, December 3");
        });
    }

    #[test]
    fn a_launch_never_sent_can_be_launched_again() {
        let old = link("issue-142", "ELO-142", None, NOW - 2 * 3600 * 1000);
        assert!(!with_claude(Some(&old), NOW));
        let fresh = link("issue-142", "ELO-142", None, NOW - 1000);
        assert!(with_claude(Some(&fresh), NOW));
        let linked = link("issue-142", "ELO-142", Some("s"), NOW - 2 * 3600 * 1000);
        assert!(with_claude(Some(&linked), NOW));
        assert!(!with_claude(None, NOW));
    }

    #[test]
    fn an_ended_session_is_at_rest() {
        let workspaces = registry();
        let targets = targets(&workspaces, &[]);
        let links = vec![link("issue-143", "ELO-143", Some("s1"), NOW)];
        let ended = Session {
            ended_at: Some(NOW),
            ..session("s1", SessionState::Review)
        };
        let ended = board(&targets, &links, &[ended], &sync());
        let card = &column(&ended, "Backlog").cards[0];
        assert_eq!(card.status_label.as_deref(), Some("Au repos"));
        // The session left the window of the last days: still linked.
        let board = board(&targets, &links, &[], &sync());
        assert_eq!(
            column(&board, "Backlog").cards[0].status_label.as_deref(),
            Some(SESSION_LINKED)
        );
    }

    #[test]
    fn without_a_key_the_board_is_empty() {
        let workspaces = registry();
        let targets = targets(&workspaces, &[]);
        let board = board(
            &targets,
            &[],
            &[],
            &SyncInfo {
                error: Some("ancienne erreur".into()),
                ..SyncInfo::default()
            },
        );
        assert!(!board.connected);
        assert_eq!(board.subtitle, "Issues de Linear.");
        assert_eq!(board.error, None);
        assert!(board.columns.is_empty());
    }

    #[test]
    fn subtitles() {
        let reading = SyncInfo {
            has_key: true,
            syncing: true,
            ..SyncInfo::default()
        };
        assert_eq!(subtitle(&reading, NOW), "Lecture de Linear…");
        assert_eq!(subtitle(&sync(), NOW), "Issues lues il y a 2 min.");
        crate::i18n::with_language(crate::i18n::Language::En, || {
            assert_eq!(subtitle(&reading, NOW), "Reading Linear…");
            assert_eq!(subtitle(&sync(), NOW), "Issues read 2 min ago.");
        });
    }
}
