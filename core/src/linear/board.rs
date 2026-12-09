//! The Linear page in words ready to draw (cahier des charges, « Colonnes »): « À lancer »
//! (label, no session), « Avec Claude » (a session linked, or about to be), « En review » (a
//! review state in Linear, or a pull request attached).

use super::links::is_pending;
use super::routing::{self, Target};
use super::{Issue, Link};
use crate::model::{Session, SessionState};
use crate::present;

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
        can_launch: column == Column::ToLaunch,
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
    /// For the sidebar.
    pub to_launch: usize,
}

// Translated where shown ([`crate::i18n::translate`]).
pub const NO_KEY: &str = tr_key!("Aucune clé Linear enregistrée.");
pub const NO_KEY_HELP: &str = tr_key!(
    "La clé personnelle Linear s'enregistre dans Réglages › Clés API. Les issues au label « claude » s'affichent ensuite ici."
);

/// Visible issues only (a workspace takes the issues carrying its label), in Linear's order
/// (most recently updated first).
pub fn build(
    issues: &[Issue],
    targets: &[Target],
    links: &[Link],
    sessions: &[Session],
    sync: &SyncInfo,
    now: i64,
) -> Board {
    let labels = routing::labels(targets);
    let cards: Vec<Card> = if sync.has_key {
        issues
            .iter()
            .map(|issue| {
                let link = links.iter().find(|l| l.issue_id == issue.id);
                card(issue, targets, link, sessions, now)
            })
            .collect()
    } else {
        Vec::new()
    };
    let columns: Vec<ColumnView> = Column::ALL
        .iter()
        .map(|&column| ColumnView {
            column,
            title: column.title().to_string(),
            empty_label: column.empty_label().to_string(),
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
        to_launch: columns[0].cards.len(),
        columns,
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
        let board = build(&issues(), &targets, &links, &sessions, &sync(), NOW);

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
        let board = build(&issues(), &targets, &links, &[ended], &sync(), NOW);
        let card = &board.columns[1].cards[0];
        assert_eq!(card.status_label.as_deref(), Some("Au repos"));
        // The session left the window of the last days: still linked.
        let board = build(&issues(), &targets, &links, &[], &sync(), NOW);
        assert_eq!(
            board.columns[1].cards[0].status_label.as_deref(),
            Some(SESSION_LINKED)
        );
    }

    #[test]
    fn without_a_key_the_board_is_empty() {
        let workspaces = registry();
        let targets = targets(&workspaces, &[]);
        let board = build(
            &issues(),
            &targets,
            &[],
            &[],
            &SyncInfo {
                error: Some("ancienne erreur".into()),
                ..SyncInfo::default()
            },
            NOW,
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
