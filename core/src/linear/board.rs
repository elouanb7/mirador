//! The Linear page in words ready to draw (cahier des charges, « Colonnes »): « À lancer »
//! (label, no session), « Avec Claude » (a session linked, or about to be), « En review » (a
//! review state in Linear, or a pull request attached).

use super::filter::{self, Facet, Filter, Sort, Source};
use super::links::is_pending;
use super::routing::{self, Target};
use super::{Issue, Link};
use crate::model::{Session, SessionState};
use crate::present;
use chrono::{NaiveDate, TimeZone};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Column {
    ToLaunch,
    WithClaude,
    InReview,
}

impl Column {
    pub const ALL: [Column; 3] = [Column::ToLaunch, Column::WithClaude, Column::InReview];

    pub fn title(self) -> &'static str {
        match self {
            Self::ToLaunch => tr!("À lancer"),
            Self::WithClaude => tr!("Avec Claude"),
            Self::InReview => tr!("En review"),
        }
    }

    pub fn empty_label(self) -> &'static str {
        match self {
            Self::ToLaunch => tr!("Aucune issue à lancer."),
            Self::WithClaude => tr!("Aucune issue avec Claude."),
            Self::InReview => tr!("Aucune issue en review."),
        }
    }
}

/// Where an issue stands. A review (state or pull request) comes first: the work is done.
pub fn column(issue: &Issue, link: Option<&Link>, now: i64) -> Column {
    if issue.state.is_review() || !issue.pull_requests.is_empty() {
        Column::InReview
    } else if link.is_some_and(|l| l.session_id.is_some() || is_pending(l, now)) {
        Column::WithClaude
    } else {
        Column::ToLaunch
    }
}

/// An issue on the board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub issue_id: String,
    /// « ELO-142 ».
    pub identifier: String,
    pub title: String,
    pub url: String,
    pub column: Column,
    /// Linear's state: « Todo », « In Progress ».
    pub state_label: String,
    pub workspace_id: Option<i64>,
    pub workspace_name: Option<String>,
    /// Why this workspace: « Projet Portail client », « Équipe ELO »; « Workspace à choisir »
    /// without one.
    pub route_label: String,
    /// Without a workspace: the likeliest ones, for the choice.
    pub candidates: Vec<i64>,
    pub session_id: Option<String>,
    pub session_state: Option<SessionState>,
    /// The badge: the session's state (« En cours »), « Session attendue », « PR #12 »,
    /// « In Review ». `None` in « À lancer » (the button is there).
    pub status_label: Option<String>,
    pub pull_request_url: Option<String>,
    /// « Produit ».
    pub team_name: String,
    /// Its Linear workspace, « Atelier Nord », when several are read.
    pub organization_name: Option<String>,
    /// « Urgente », « Haute », « Moyenne », « Basse »; `None` without one.
    pub priority_label: Option<String>,
    /// « Urgente »: worth a stronger color.
    pub urgent: bool,
    /// « Pour le 12 décembre », « Pour demain », « En retard, 3 décembre »; `None` without a due
    /// date, or once in review.
    pub due_label: Option<String>,
    pub overdue: bool,
    /// « Lancer avec Claude » is offered.
    pub can_launch: bool,
}

// Translated where shown ([`crate::i18n::translate`]).
pub const NO_WORKSPACE: &str = tr_key!("Workspace à choisir");
pub const SESSION_EXPECTED: &str = tr_key!("Session attendue");
pub const SESSION_LINKED: &str = tr_key!("Session liée");

pub fn card(
    issue: &Issue,
    targets: &[Target],
    link: Option<&Link>,
    sessions: &[Session],
    now: i64,
) -> Card {
    let routing = routing::route(issue, targets, link);
    let workspace = routing
        .workspace_id
        .and_then(|id| targets.iter().find(|t| t.workspace.id == id))
        .map(|t| t.workspace);
    let column = column(issue, link, now);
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
    let today = local_date(now);
    let due: Option<NaiveDate> = issue
        .due_date
        .as_ref()
        .filter(|_| column != Column::InReview)
        .and_then(|d| d.parse().ok());
    let status_label = match column {
        Column::ToLaunch => None,
        Column::WithClaude => Some(match (session_state, link) {
            (Some(state), _) => state.label().to_string(),
            (None, Some(l)) if l.session_id.is_some() => crate::i18n::translate(SESSION_LINKED),
            _ => crate::i18n::translate(SESSION_EXPECTED),
        }),
        Column::InReview => Some(
            pull_request
                .map(|pr| pr.label())
                .unwrap_or_else(|| issue.state.name.clone()),
        ),
    };
    Card {
        issue_id: issue.id.clone(),
        identifier: issue.identifier.clone(),
        title: issue.title.clone(),
        url: issue.url.clone(),
        column,
        state_label: issue.state.name.clone(),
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
        organization_name: None,
        priority_label: priority_label(issue.priority).map(str::to_string),
        urgent: issue.priority == 1,
        overdue: due.is_some_and(|due| due < today),
        due_label: due.map(|due| due_words(due, today)),
        can_launch: column == Column::ToLaunch,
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
    pub column: Column,
    pub title: String,
    pub empty_label: String,
    pub cards: Vec<Card>,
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
    /// « Issues au label « claude », lues il y a 2 min. »
    pub subtitle: String,
    pub error: Option<String>,
    pub syncing: bool,
    pub columns: Vec<ColumnView>,
    /// For the sidebar: whatever the filters.
    pub to_launch: usize,
    pub facets: Vec<Facet>,
    /// « 3 issues masquées », by the filters; `None` when nothing is filtered out.
    pub hidden_label: Option<String>,
}

/// What the page shows of the issues read, as the user chose it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    pub filter: Filter,
    pub sort: Sort,
}

/// What a board is made of: the last readings, then Mirador's side.
#[derive(Clone, Copy)]
pub struct Input<'a> {
    /// Every Linear workspace's, in any order.
    pub issues: &'a [Issue],
    /// The Linear workspaces read.
    pub sources: &'a [Source],
    pub targets: &'a [Target<'a>],
    pub links: &'a [Link],
    pub sessions: &'a [Session],
    pub sync: &'a SyncInfo,
}

// Translated where shown ([`crate::i18n::translate`]).
pub const NO_KEY: &str = tr_key!("Aucune clé Linear enregistrée.");
pub const NO_KEY_HELP: &str = tr_key!(
    "La clé personnelle Linear s'enregistre dans Réglages › Clés API. Les issues au label « claude » s'affichent ensuite ici."
);

/// Visible issues only (a workspace takes the issues carrying its label), filtered and in the
/// order asked for.
pub fn build(input: &Input, shown: &Shown, now: i64) -> Board {
    let Input {
        targets,
        links,
        sessions,
        sync,
        sources,
        ..
    } = *input;
    let labels = routing::labels(targets);
    let mut issues = if sync.has_key {
        input.issues.to_vec()
    } else {
        Vec::new()
    };
    filter::sort(&mut issues, shown.sort);
    let link_of = |issue: &Issue| links.iter().find(|l| l.issue_id == issue.id);
    let to_launch = issues
        .iter()
        .filter(|i| column(i, link_of(i), now) == Column::ToLaunch)
        .count();
    let filtered = filter::apply(&issues, &shown.filter, sources);
    let hidden = issues.len() - filtered.issues.len();
    let cards: Vec<Card> = filtered
        .issues
        .iter()
        .map(|issue| Card {
            organization_name: issue
                .organization
                .as_ref()
                .filter(|_| sources.len() > 1)
                .map(|o| o.name.clone()),
            ..card(issue, targets, link_of(issue), sessions, now)
        })
        .collect();
    let columns: Vec<ColumnView> = Column::ALL
        .iter()
        .map(|&column| ColumnView {
            column,
            title: column.title().to_string(),
            empty_label: if hidden > 0 {
                tr!("Aucune issue avec ces filtres.").to_string()
            } else {
                column.empty_label().to_string()
            },
            cards: cards
                .iter()
                .filter(|c| c.column == column)
                .cloned()
                .collect(),
        })
        .collect();
    Board {
        connected: sync.has_key,
        subtitle: subtitle(&labels, sync, now),
        error: sync.error.clone().filter(|_| sync.has_key),
        syncing: sync.syncing,
        to_launch,
        columns,
        facets: filtered.facets,
        hidden_label: (hidden > 0)
            .then(|| trn!(hidden, "{0} issue masquée", "{0} issues masquées")),
    }
}

/// « Issues au label « claude », lues il y a 2 min. »; without a key, what the page will show
/// (the empty state says what is missing).
pub fn subtitle(labels: &[String], sync: &SyncInfo, now: i64) -> String {
    let quoted: Vec<String> = labels.iter().map(|l| tr!("« {0} »", l)).collect();
    let which = match quoted.as_slice() {
        [one] => tr!("Issues au label {0}", one),
        [rest @ .., last] => tr!("Issues aux labels {0} et {1}", rest.join(", "), last),
        [] => tr!("Issues").to_string(),
    };
    match (sync.fetched_at, sync.syncing) {
        _ if !sync.has_key => format!("{which}."),
        (Some(at), _) => tr!("{0}, lues {1}.", which, present::ago(now, at)),
        (None, true) => tr!("{0} : lecture en cours…", which),
        (None, false) => format!("{which}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linear::Route;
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

    /// Without filters, in Linear's order.
    fn board(targets: &[Target], links: &[Link], sessions: &[Session], sync: &SyncInfo) -> Board {
        let issues = issues();
        let input = Input {
            issues: &issues,
            sources: &[],
            targets,
            links,
            sessions,
            sync,
        };
        build(&input, &Shown::default(), NOW)
    }

    #[test]
    fn sorts_issues_into_three_columns() {
        let mut workspaces = registry();
        // No team on « Mirador »: MIR-7 matches nothing.
        workspaces[2].linear_team = None;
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

        let identifiers = |column: usize| -> Vec<&str> {
            board.columns[column]
                .cards
                .iter()
                .map(|c| c.identifier.as_str())
                .collect()
        };
        assert_eq!(identifiers(0), ["ELO-142", "MIR-7"]);
        assert_eq!(identifiers(1), ["ELO-143", "STU-3"]);
        assert_eq!(identifiers(2), ["JAL-12"]);
        assert_eq!(board.to_launch, 2);
        assert_eq!(board.columns[0].title, "À lancer");
        assert_eq!(board.columns[1].empty_label, "Aucune issue avec Claude.");
        assert_eq!(
            board.subtitle,
            "Issues au label « claude », lues il y a 2 min."
        );

        let to_launch = &board.columns[0].cards[0];
        assert!(to_launch.can_launch);
        assert_eq!(to_launch.workspace_name.as_deref(), Some("Portail client"));
        assert_eq!(to_launch.route_label, "Projet Portail client");
        assert_eq!(to_launch.status_label, None);

        let running = &board.columns[1].cards[0];
        assert!(!running.can_launch);
        assert_eq!(running.workspace_id, Some(2));
        assert_eq!(running.route_label, "Lancée depuis Mirador");
        assert_eq!(running.session_id.as_deref(), Some("s1"));
        assert_eq!(running.session_state, Some(SessionState::Running));
        assert_eq!(running.status_label.as_deref(), Some("En cours"));
        assert_eq!(
            board.columns[1].cards[1].status_label.as_deref(),
            Some(SESSION_EXPECTED)
        );

        let review = &board.columns[2].cards[0];
        assert_eq!(review.status_label.as_deref(), Some("PR #12"));
        assert_eq!(
            review.pull_request_url.as_deref(),
            Some("https://github.com/atelier/portail/pull/12")
        );

        // MIR-7 matches nothing: a choice.
        let unrouted = &board.columns[0].cards[1];
        assert_eq!(unrouted.workspace_id, None);
        assert_eq!(unrouted.route_label, NO_WORKSPACE);
        assert!(!unrouted.candidates.is_empty());
    }

    #[test]
    fn filters_hide_issues_but_not_the_count_to_launch() {
        let workspaces = registry();
        let targets = targets(&workspaces, &[]);
        let issues = issues();
        let sync = sync();
        let input = Input {
            issues: &issues,
            sources: &[],
            targets: &targets,
            links: &[],
            sessions: &[],
            sync: &sync,
        };
        let shown = Shown {
            filter: Filter {
                teams: vec!["team-jal".into()],
                ..Filter::default()
            },
            sort: Sort::Priority,
        };
        let board = build(&input, &shown, NOW);
        assert!(board.columns[0].cards.is_empty());
        assert_eq!(
            board.columns[0].empty_label,
            "Aucune issue avec ces filtres."
        );
        assert_eq!(board.columns[2].cards[0].identifier, "JAL-12");
        assert_eq!(board.to_launch, 4);
        assert_eq!(board.hidden_label.as_deref(), Some("4 issues masquées"));
        let board = build(
            &input,
            &Shown {
                sort: Sort::Priority,
                ..Shown::default()
            },
            NOW,
        );
        assert_eq!(board.hidden_label, None);
        let first = &board.columns[0].cards[0];
        assert_eq!((first.identifier.as_str(), first.urgent), ("MIR-7", true));
        assert_eq!(first.priority_label.as_deref(), Some("Urgente"));
        assert_eq!(first.organization_name, None);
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
    fn a_launch_never_sent_goes_back_to_launch() {
        let issues = issues();
        let issue = issues.iter().find(|i| i.identifier == "ELO-142").unwrap();
        let old = link("issue-142", "ELO-142", None, NOW - 2 * 3600 * 1000);
        assert_eq!(column(issue, Some(&old), NOW), Column::ToLaunch);
        let fresh = link("issue-142", "ELO-142", None, NOW - 1000);
        assert_eq!(column(issue, Some(&fresh), NOW), Column::WithClaude);
        let linked = link("issue-142", "ELO-142", Some("s"), NOW - 2 * 3600 * 1000);
        assert_eq!(column(issue, Some(&linked), NOW), Column::WithClaude);
        // A pull request wins over the session.
        let mut reviewed = issue.clone();
        reviewed.pull_requests = vec![crate::linear::PullRequest {
            url: "https://github.com/a/b/pull/3".into(),
            number: Some(3),
        }];
        assert_eq!(column(&reviewed, Some(&linked), NOW), Column::InReview);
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
        let card = &ended.columns[1].cards[0];
        assert_eq!(card.status_label.as_deref(), Some("Au repos"));
        // The session left the window of the last days: still linked.
        let board = board(&targets, &links, &[], &sync());
        assert_eq!(
            board.columns[1].cards[0].status_label.as_deref(),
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
        assert_eq!(board.subtitle, "Issues au label « claude ».");
        assert_eq!(board.error, None);
        assert!(board.columns.iter().all(|c| c.cards.is_empty()));
    }

    #[test]
    fn subtitles() {
        let labels = vec!["claude".to_string(), "ia".to_string(), "ops".to_string()];
        let reading = SyncInfo {
            has_key: true,
            syncing: true,
            ..SyncInfo::default()
        };
        assert_eq!(
            subtitle(&labels, &reading, NOW),
            "Issues aux labels « claude », « ia » et « ops » : lecture en cours…"
        );
        assert_eq!(
            subtitle(&labels[..1], &sync(), NOW),
            "Issues au label « claude », lues il y a 2 min."
        );
        crate::i18n::with_language(crate::i18n::Language::En, || {
            assert_eq!(
                subtitle(&labels, &reading, NOW),
                "Issues labeled “claude”, “ia” and “ops”: reading…"
            );
            assert_eq!(
                subtitle(&labels[..1], &sync(), NOW),
                "Issues labeled “claude”, read 2 min ago."
            );
            assert_eq!(Column::InReview.empty_label(), "No issues in review.");
        });
    }
}
