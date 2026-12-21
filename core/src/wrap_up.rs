//! « Suivi » : what is done but not finished, every project together. The « À valider » of
//! each `STATUS.md`, to tick, beside the work git still holds (`git_state`).
//!
//! A tick is Mirador's own: it lives in its base (`validated_items`) and the `STATUS.md` is
//! never written. It goes by the item's words: an item an agent wrote again is to validate
//! again, and a tick whose item left the file is forgotten.

use crate::git_state::RepositoryState;
use crate::model::{Session, Workspace, WorkspaceStatus};
use crate::project_status::ProjectStatus;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The ticked items of one folder: their key ([`item_key`]) and when they were (milliseconds).
pub type Ticks = HashMap<String, i64>;

/// A line of « À valider ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationItem {
    pub text: String,
    /// `None`: still to validate.
    pub validated_at: Option<i64>,
}

/// The « À valider » of one folder's `STATUS.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderValidation {
    pub workspace_id: i64,
    pub folder: PathBuf,
    /// When the file was last written (milliseconds).
    pub updated_at: Option<i64>,
    pub items: Vec<ValidationItem>,
    /// The conversation an answer goes to ([`last_session_in`]).
    pub reply_session: Option<String>,
}

/// The session last active in `folder` or below it: the one that knows best what its
/// `STATUS.md` asks to validate. Ended ones count, a conversation can be taken up again; those
/// of a tool Mirador only reads don't, an answer could not be sent there.
pub fn last_session_in<'a>(sessions: &'a [Session], folder: &Path) -> Option<&'a Session> {
    sessions
        .iter()
        .filter(|session| session.cwd.starts_with(folder) && !session.agent.is_read_only())
        .max_by_key(|session| session.last_activity_at)
}

/// The start of an answer to an item: its words, quoted, then the place to write.
pub fn reply_draft(item: &str) -> String {
    format!(
        "{}\n\n",
        tr!("À propos de ce point à valider : « {0} »", item_key(item))
    )
}

/// The work left in one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryWork {
    pub workspace_id: i64,
    pub state: RepositoryState,
}

/// An open pull request, and the project it is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectPullRequest {
    pub workspace_id: i64,
    pub folder: PathBuf,
    pub pull_request: crate::pull_requests::PullRequest,
}

/// The folders of the workspaces not hidden, each once, with the first workspace that has it.
pub fn shown_folders(workspaces: &[Workspace]) -> Vec<(i64, PathBuf)> {
    let mut seen = HashSet::new();
    workspaces
        .iter()
        .filter(|workspace| workspace.status != WorkspaceStatus::Ignored)
        .flat_map(|workspace| {
            workspace
                .folders
                .iter()
                .map(|folder| (workspace.id, folder))
        })
        .filter(|(_, folder)| seen.insert(*folder))
        .map(|(id, folder)| (id, folder.clone()))
        .collect()
}

/// The repositories with work left, each once, the last touched first.
pub fn repositories_left(
    states: impl IntoIterator<Item = (i64, Option<RepositoryState>)>,
) -> Vec<RepositoryWork> {
    let mut seen = HashSet::new();
    let mut left: Vec<RepositoryWork> = states
        .into_iter()
        .filter_map(|(workspace_id, state)| {
            let state = state.filter(|state| !state.is_clean())?;
            seen.insert(state.root.clone()).then_some(RepositoryWork {
                workspace_id,
                state,
            })
        })
        .collect();
    left.sort_by_key(|work| std::cmp::Reverse(work.state.last_touched_at()));
    left
}

/// What a tick goes by: the item's words, whatever the spaces and the line breaks.
pub fn item_key(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The « À valider » of a file, in its order, with the ticks; a line written twice shows once.
pub fn validation_items(status: &ProjectStatus, ticks: Option<&Ticks>) -> Vec<ValidationItem> {
    let mut seen = HashSet::new();
    status
        .to_validate
        .iter()
        .filter_map(|text| {
            let key = item_key(text);
            let validated_at = ticks.and_then(|ticks| ticks.get(&key)).copied();
            seen.insert(key).then(|| ValidationItem {
                text: text.clone(),
                validated_at,
            })
        })
        .collect()
}

/// The ticks whose item is no longer in the file.
pub fn stale_ticks(status: &ProjectStatus, ticks: &Ticks) -> Vec<String> {
    let mut stale: Vec<String> = ticks
        .keys()
        .filter(|key| {
            !status
                .to_validate
                .iter()
                .any(|text| item_key(text) == **key)
        })
        .cloned()
        .collect();
    stale.sort();
    stale
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(items: &[&str]) -> ProjectStatus {
        ProjectStatus {
            to_validate: items.iter().map(|i| i.to_string()).collect(),
            ..ProjectStatus::default()
        }
    }

    #[test]
    fn a_tick_follows_the_words_not_the_spaces() {
        let ticks = Ticks::from([(item_key("Le  menu\n « Monnaie »"), 7)]);
        let items = validation_items(
            &status(&["Le menu « Monnaie »", "L’encoche", "L’encoche"]),
            Some(&ticks),
        );
        let seen: Vec<_> = items
            .iter()
            .map(|i| (i.text.as_str(), i.validated_at))
            .collect();
        assert_eq!(
            seen,
            [("Le menu « Monnaie »", Some(7)), ("L’encoche", None)]
        );
    }

    #[test]
    fn a_repository_shows_once_the_last_touched_first() {
        use crate::git_state::CheckoutState;
        let work = |root: &str, at: i64| RepositoryState {
            root: root.into(),
            checkouts: vec![CheckoutState {
                changed: 1,
                last_change_at: Some(at),
                ..CheckoutState::default()
            }],
            unpushed: Vec::new(),
        };
        let left = repositories_left([
            (1, Some(work("/w/app", 5))),
            (2, Some(work("/w/app", 5))),
            (3, Some(RepositoryState::default())),
            (4, None),
            (5, Some(work("/w/site", 9))),
        ]);
        let seen: Vec<_> = left.iter().map(|work| work.workspace_id).collect();
        assert_eq!(seen, [5, 1]);
    }

    #[test]
    fn an_item_written_again_is_to_validate_again() {
        let ticks = Ticks::from([(item_key("Le menu"), 7), (item_key("L’encoche"), 8)]);
        let rewritten = status(&["Le menu, en euros", "L’encoche"]);
        assert_eq!(stale_ticks(&rewritten, &ticks), ["Le menu"]);
        let items = validation_items(&rewritten, Some(&ticks));
        assert_eq!(items[0].validated_at, None);
        assert_eq!(items[1].validated_at, Some(8));
    }

    #[test]
    fn an_answer_never_goes_to_a_tool_mirador_only_reads() {
        use crate::model::{AgentKind, SessionState};
        let session = |id: &str, agent: AgentKind, at: i64| Session {
            session_id: id.into(),
            workspace_id: None,
            title: None,
            state: SessionState::Idle,
            cwd: PathBuf::from("/w/app/api"),
            transcript_path: None,
            entrypoint: None,
            started_at: at,
            last_activity_at: at,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent,
            mode: None,
        };
        let claude = session("claude", AgentKind::ClaudeCode, 1);
        let codex = session("codex", AgentKind::Codex, 2);
        let folder = Path::new("/w/app");
        let both = [claude, codex.clone()];
        assert_eq!(last_session_in(&both, folder).unwrap().session_id, "claude");
        assert!(last_session_in(&[codex], folder).is_none());
    }
}
