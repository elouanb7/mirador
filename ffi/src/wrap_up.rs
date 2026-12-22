//! « Suivi » as the apps see it: the « À valider » of every project, to tick, and the work
//! git still holds. The reading is in `mirador_core::wrap_up` and `mirador_core::git_state`;
//! this file words it.

use super::publish::{MergeView, merge_view};
use super::{CoreError, MiradorCore, failed};
use mirador_core::git_state::{CheckoutState, RepositoryState, UnpushedBranch};
use mirador_core::model::Workspace;
use mirador_core::pull_requests::PullRequestState;
use mirador_core::wrap_up::{FolderValidation, RepositoryWork};
use mirador_core::{present, tr, trn};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ValidationItemView {
    pub text: String,
    pub is_validated: bool,
}

/// The « À valider » of one folder's `STATUS.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ValidationGroupView {
    pub workspace_id: i64,
    /// The workspace's name, then its folder's when they differ: « Atelier · portail ».
    pub title: String,
    /// As `set_validated` takes it.
    pub folder: String,
    /// `~/Code/atelier/portail`.
    pub folder_label: String,
    /// When the file was last written (milliseconds).
    pub updated_at: Option<i64>,
    pub items: Vec<ValidationItemView>,
    /// Those still to validate.
    pub left_count: u32,
    /// The conversation last active in this folder, where an answer goes.
    pub reply_session_id: Option<String>,
}

/// The start of an answer to an item of « À valider »: its words, quoted.
#[uniffi::export]
pub fn validation_reply_draft(text: String) -> String {
    mirador_core::wrap_up::reply_draft(&text)
}

/// Files not committed, or a branch to push.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct WorkLineView {
    /// The branch, or « Sans branche ».
    pub branch: String,
    /// « 3 fichiers modifiés · 1 nouveau », « 2 commits à pousser ».
    pub detail: String,
    /// The worktree's folder (`~/…`); `None` in the repository's own folder and for a branch.
    pub worktree_label: Option<String>,
    /// When it was last touched (milliseconds).
    pub at: Option<i64>,
}

/// The work left in one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct WorkLeftView {
    pub workspace_id: i64,
    pub title: String,
    pub folder_label: String,
    /// The files not committed first, then the branches to push.
    pub lines: Vec<WorkLineView>,
    pub at: Option<i64>,
}

/// An open pull request of the user's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestView {
    pub workspace_id: i64,
    /// The project, as the other sections name it.
    pub project: String,
    pub number: u64,
    pub title: String,
    /// Its page on GitHub (`https://…`).
    pub url: String,
    /// « Vérifications en échec », « Brouillon ».
    pub state_label: String,
    /// It waits for a fix: checks that fail, a conflict, changes asked for.
    pub is_blocked: bool,
    /// When it was last updated (milliseconds).
    pub at: Option<i64>,
    /// « Fusionner », when nothing known holds it back.
    #[uniffi(default = None)]
    pub merge: Option<MergeView>,
    /// The isolated copy its branch was made in: offered to go once it is merged.
    #[uniffi(default = None)]
    pub copy_folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestsView {
    /// False when GitHub could not be asked: no `gh`, signed out, offline.
    pub is_available: bool,
    /// The last updated first.
    pub items: Vec<PullRequestView>,
}

pub(crate) fn pull_request_state_label(state: PullRequestState) -> String {
    match state {
        PullRequestState::ChecksFailed => tr!("Vérifications en échec"),
        PullRequestState::Conflict => tr!("Conflit à résoudre"),
        PullRequestState::ChangesRequested => tr!("Corrections demandées"),
        PullRequestState::ChecksRunning => tr!("Vérifications en cours"),
        PullRequestState::Draft => tr!("Brouillon"),
        PullRequestState::ReviewRequired => tr!("Attend une relecture"),
        PullRequestState::Approved => tr!("Approuvée"),
        PullRequestState::Open => tr!("Ouverte"),
    }
    .to_string()
}

pub(crate) fn is_blocked(state: PullRequestState) -> bool {
    matches!(
        state,
        PullRequestState::ChecksFailed
            | PullRequestState::Conflict
            | PullRequestState::ChangesRequested
    )
}

#[uniffi::export]
impl MiradorCore {
    /// The user's open pull requests in the projects not hidden. Asks GitHub through `gh`: call
    /// it off the main thread.
    pub fn pull_requests(&self) -> Result<PullRequestsView, CoreError> {
        let Some(open) = self.handle.pull_requests().map_err(failed)? else {
            return Ok(PullRequestsView {
                is_available: false,
                items: Vec::new(),
            });
        };
        let workspaces = self.handle.snapshot().map_err(failed)?.workspaces;
        Ok(PullRequestsView {
            is_available: true,
            items: open
                .into_iter()
                .map(|open| PullRequestView {
                    merge: merge_view(&open.pull_request),
                    copy_folder: self
                        .handle
                        .copy_of_pull_request(&open.pull_request)
                        .map(|copy| copy.folder.to_string_lossy().into_owned()),
                    project: title(&workspaces, open.workspace_id, &open.folder),
                    workspace_id: open.workspace_id,
                    number: open.pull_request.number,
                    title: open.pull_request.title,
                    url: open.pull_request.url,
                    state_label: pull_request_state_label(open.pull_request.state),
                    is_blocked: is_blocked(open.pull_request.state),
                    at: open.pull_request.updated_at,
                })
                .collect(),
        })
    }

    /// « À valider » of every project not hidden, the file last written first.
    pub fn validations(&self) -> Result<Vec<ValidationGroupView>, CoreError> {
        let groups = self.handle.validations().map_err(failed)?;
        let workspaces = self.handle.snapshot().map_err(failed)?.workspaces;
        Ok(groups
            .into_iter()
            .map(|group| validation_view(group, &workspaces))
            .collect())
    }

    /// Ticks or unticks an item (`folder` and `text` as `validations` gave them). Kept by
    /// Mirador alone: the `STATUS.md` is not written. The listener is told.
    pub fn set_validated(
        &self,
        folder: String,
        text: String,
        validated: bool,
    ) -> Result<(), CoreError> {
        self.handle
            .set_validated(Path::new(&folder), &text, validated)
            .map_err(failed)
    }

    /// « Non publié » : the work not committed or not pushed, the repository last touched
    /// first. Runs git in every project: call it off the main thread.
    pub fn work_left(&self) -> Result<Vec<WorkLeftView>, CoreError> {
        let left = self.handle.work_left().map_err(failed)?;
        let workspaces = self.handle.snapshot().map_err(failed)?.workspaces;
        Ok(left
            .into_iter()
            .map(|work| work_view(work, &workspaces))
            .collect())
    }
}

fn label(folder: &Path) -> String {
    present::tilde(&folder.to_string_lossy())
}

/// « Atelier · portail »; the workspace's name alone when its folder has the same.
fn title(workspaces: &[Workspace], workspace_id: i64, folder: &Path) -> String {
    let folder = folder
        .file_name()
        .map_or_else(|| label(folder), |name| name.to_string_lossy().into_owned());
    match workspaces.iter().find(|w| w.id == workspace_id) {
        Some(workspace) if workspace.name.to_lowercase() == folder.to_lowercase() => {
            workspace.name.clone()
        }
        Some(workspace) => format!("{} · {}", workspace.name, folder),
        None => folder,
    }
}

fn validation_view(group: FolderValidation, workspaces: &[Workspace]) -> ValidationGroupView {
    let items: Vec<ValidationItemView> = group
        .items
        .into_iter()
        .map(|item| ValidationItemView {
            is_validated: item.validated_at.is_some(),
            text: item.text,
        })
        .collect();
    ValidationGroupView {
        workspace_id: group.workspace_id,
        title: title(workspaces, group.workspace_id, &group.folder),
        folder_label: label(&group.folder),
        folder: group.folder.to_string_lossy().into_owned(),
        updated_at: group.updated_at,
        reply_session_id: group.reply_session,
        left_count: items.iter().filter(|item| !item.is_validated).count() as u32,
        items,
    }
}

fn work_view(work: RepositoryWork, workspaces: &[Workspace]) -> WorkLeftView {
    let RepositoryState {
        root,
        checkouts,
        unpushed,
    } = &work.state;
    let lines = checkouts
        .iter()
        .map(checkout_line)
        .chain(unpushed.iter().map(branch_line))
        .collect();
    WorkLeftView {
        workspace_id: work.workspace_id,
        title: title(workspaces, work.workspace_id, root),
        folder_label: label(root),
        at: work.state.last_touched_at(),
        lines,
    }
}

fn checkout_line(checkout: &CheckoutState) -> WorkLineView {
    let mut parts = Vec::new();
    match checkout.changed {
        0 => {}
        n => parts.push(trn!(n, "{0} fichier modifié", "{0} fichiers modifiés")),
    }
    match checkout.untracked {
        0 => {}
        n => parts.push(trn!(n, "{0} nouveau", "{0} nouveaux")),
    }
    WorkLineView {
        branch: checkout
            .branch
            .clone()
            .unwrap_or_else(|| tr!("Sans branche").to_string()),
        detail: parts.join(" · "),
        worktree_label: checkout.is_worktree.then(|| label(&checkout.folder)),
        at: checkout.last_change_at,
    }
}

fn branch_line(branch: &UnpushedBranch) -> WorkLineView {
    WorkLineView {
        branch: branch.name.clone(),
        detail: if branch.never_pushed {
            trn!(
                branch.commits,
                "{0} commit, branche jamais poussée",
                "{0} commits, branche jamais poussée"
            )
        } else {
            trn!(
                branch.commits,
                "{0} commit à pousser",
                "{0} commits à pousser"
            )
        },
        worktree_label: None,
        at: branch.last_commit_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirador_core::wrap_up::ValidationItem;
    use std::path::PathBuf;

    #[test]
    fn words_the_work_left_in_a_repository() {
        let work = RepositoryWork {
            workspace_id: 1,
            state: RepositoryState {
                root: PathBuf::from("/w/portail"),
                checkouts: vec![
                    CheckoutState {
                        folder: "/w/portail".into(),
                        branch: Some("main".into()),
                        changed: 3,
                        untracked: 1,
                        last_change_at: Some(40),
                        ..CheckoutState::default()
                    },
                    CheckoutState {
                        folder: "/w/copie".into(),
                        is_worktree: true,
                        untracked: 2,
                        ..CheckoutState::default()
                    },
                ],
                unpushed: vec![
                    UnpushedBranch {
                        name: "main".into(),
                        commits: 1,
                        never_pushed: false,
                        last_commit_at: Some(90),
                    },
                    UnpushedBranch {
                        name: "essai".into(),
                        commits: 2,
                        never_pushed: true,
                        last_commit_at: None,
                    },
                ],
            },
        };
        let view = work_view(work, &[]);
        assert_eq!((view.title.as_str(), view.at), ("portail", Some(90)));
        let lines: Vec<_> = view
            .lines
            .iter()
            .map(|l| {
                (
                    l.branch.as_str(),
                    l.detail.as_str(),
                    l.worktree_label.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                ("main", "3 fichiers modifiés · 1 nouveau", None),
                ("Sans branche", "2 nouveaux", Some("/w/copie")),
                ("main", "1 commit à pousser", None),
                ("essai", "2 commits, branche jamais poussée", None),
            ]
        );
    }

    #[test]
    fn counts_what_is_still_to_validate() {
        let item = |text: &str, validated_at| ValidationItem {
            text: text.into(),
            validated_at,
        };
        let view = validation_view(
            FolderValidation {
                workspace_id: 1,
                folder: "/w/portail".into(),
                updated_at: Some(5),
                items: vec![item("Le menu", Some(9)), item("L’encoche", None)],
                reply_session: None,
            },
            &[],
        );
        assert_eq!((view.left_count, view.folder.as_str()), (1, "/w/portail"));
        assert!(view.items[0].is_validated && !view.items[1].is_validated);
    }
}
