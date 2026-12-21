//! « Publier » on « À relire », and « Fusionner » : from an isolated copy to its merged pull
//! request, as Swift sees it. The work is in `mirador_core::isolation::publish` and
//! `mirador_core::pull_requests`; this file only crosses the bridge and words the state.
//! Everything that writes starts on the user's click.

use super::isolation::removed_sentence;
use super::wrap_up::{is_blocked, pull_request_state_label};
use super::{CoreError, MiradorCore, failed};
use mirador_core::isolation::publish::{
    self, ProposedText, Publication, PublishRequest, PullRequestText, Step, StepState,
};
use mirador_core::isolation::uncommitted_files;
use mirador_core::pull_requests::{self, BranchPullRequest, MergeMethod, PullRequest, Stage};
use mirador_core::{tr, trn};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Where a session's copy stands on its way to GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyPublicationView {
    /// The copy, for the calls below.
    pub folder: String,
    /// « mirador/ajoute-l-export » ; empty when the copy is on no branch.
    pub branch: String,
    pub base: String,
    /// The commit checked out.
    pub head: String,
    /// « 3 fichiers non commités · 2 commits à pousser ».
    pub state_label: String,
    pub has_uncommitted: bool,
    /// Commits of its own, pushed or not: what a pull request would hold.
    pub has_commits: bool,
    pub has_unpushed: bool,
    pub can_push: bool,
    pub on_github: bool,
    /// Why nothing can go now (Claude works there, no branch).
    pub blocked: Option<String>,
    /// What the user should know before it goes, in sentences.
    pub warnings: Vec<String>,
    /// The request's first line, to start from.
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum PullRequestStage {
    Open,
    Merged,
    Closed,
}

/// The pull request of a copy's branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyPullRequestView {
    pub number: u64,
    pub title: String,
    pub url: String,
    /// Its last commit.
    pub head: String,
    pub stage: PullRequestStage,
    /// « Vérifications en cours », « Fusionnée ».
    pub state_label: String,
    pub is_blocked: bool,
    /// « Fusionner », when nothing known holds it back.
    pub merge: Option<MergeView>,
}

/// What « Fusionner » asks GitHub: this pull request, as it was shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct MergeView {
    pub repository: String,
    pub number: u64,
    /// Its last commit: refused if another was pushed since.
    pub head: String,
    pub method: MergeMethodKind,
    /// The question before it goes.
    pub question: String,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum MergeMethodKind {
    Merge,
    Squash,
    Rebase,
}

/// What one button of « Publier » does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PublishChoiceView {
    /// « Commiter, pousser et ouvrir la pull request ».
    pub label: String,
    pub commits: bool,
    pub pushes: bool,
    pub opens_pull_request: bool,
}

/// The commit's message and the pull request's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PublishTextView {
    pub commit: String,
    pub title: String,
    pub body: String,
}

/// What one click asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PublishOrder {
    /// Commits everything that is not, under this message; `None`: no commit.
    pub commit: Option<String>,
    pub push: bool,
    pub opens_pull_request: bool,
    pub title: String,
    pub body: String,
    pub draft: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum PublishStepState {
    Waiting,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PublishStepView {
    /// « Commit », « Push », « Pull request ».
    pub label: String,
    pub state: PublishStepState,
}

/// A publication under way, or how the last one ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct PublishProgressView {
    pub steps: Vec<PublishStepView>,
    /// What git, the project's hooks and `gh` said.
    pub output: Vec<String>,
    pub running: bool,
    pub failure: Option<String>,
}

#[uniffi::export]
impl MiradorCore {
    /// Where the session's isolated copy stands; `None` when it works in none. Runs git: off
    /// the main thread.
    pub fn session_publication(
        &self,
        session_id: String,
    ) -> Result<Option<CopyPublicationView>, CoreError> {
        let Some(copy) = self.handle.copy_of_session(&session_id) else {
            return Ok(None);
        };
        let now = self.handle.copy_publication(&copy.folder).map_err(failed)?;
        Ok(Some(publication_view(
            now,
            copy.folder.to_string_lossy().into_owned(),
            copy.title,
        )))
    }

    /// The pull request of the copy's branch, if it has one. Asks GitHub: off the main thread.
    pub fn copy_pull_request(
        &self,
        folder: String,
    ) -> Result<Option<CopyPullRequestView>, CoreError> {
        self.handle
            .copy_pull_request(Path::new(&folder))
            .map(|found| found.map(pull_request_view))
            .map_err(failed)
    }

    /// Commits, pushes, opens the pull request: what `order` asks. On the user's click, off the
    /// main thread; [`Self::publish_progress`] tells how it goes. The pull request's page when
    /// one was opened.
    pub fn publish_copy(
        &self,
        folder: String,
        order: PublishOrder,
    ) -> Result<Option<String>, CoreError> {
        let request = PublishRequest {
            commit: order.commit,
            push: order.push,
            pull_request: order.opens_pull_request.then_some(PullRequestText {
                title: order.title,
                body: order.body,
                draft: order.draft,
            }),
        };
        self.handle
            .publish_copy(Path::new(&folder), &request)
            .map_err(failed)
    }

    /// How the publication of a copy goes, or how the last one ended.
    pub fn publish_progress(&self, folder: String) -> Option<PublishProgressView> {
        publish::progress(Path::new(&folder)).map(|progress| PublishProgressView {
            steps: progress
                .steps
                .into_iter()
                .map(|(step, state)| PublishStepView {
                    label: match step {
                        Step::Commit => tr!("Commit"),
                        Step::Push => tr!("Push"),
                        Step::PullRequest => tr!("Pull request"),
                    }
                    .to_string(),
                    state: match state {
                        StepState::Waiting => PublishStepState::Waiting,
                        StepState::Running => PublishStepState::Running,
                        StepState::Done => PublishStepState::Done,
                        StepState::Failed => PublishStepState::Failed,
                    },
                })
                .collect(),
            output: progress.output,
            running: progress.running,
            failure: progress.failure,
        })
    }

    /// « Arrêter » : the command under way stops, what is done stays.
    pub fn cancel_publish(&self, folder: String) {
        publish::cancel(Path::new(&folder));
    }

    /// « Fusionner », after the user confirmed `merge.question`. Asks GitHub: off the main
    /// thread.
    pub fn merge_pull_request(&self, merge: MergeView) -> Result<(), CoreError> {
        let method = match merge.method {
            MergeMethodKind::Merge => MergeMethod::Merge,
            MergeMethodKind::Squash => MergeMethod::Squash,
            MergeMethodKind::Rebase => MergeMethod::Rebase,
        };
        pull_requests::merge(&merge.repository, merge.number, &merge.head, method).map_err(failed)
    }

    /// « Supprimer la copie » once its pull request is merged. Asks GitHub: off the main
    /// thread. Returns what was done, in a sentence.
    pub fn remove_merged_copy(&self, folder: String) -> Result<String, CoreError> {
        self.handle
            .remove_merged_copy(Path::new(&folder))
            .map(|removed| removed_sentence(&removed))
            .map_err(failed)
    }
}

/// « Demander à l'agent » : the message the click sends into the conversation.
#[uniffi::export]
pub fn publish_text_request(base: String) -> String {
    publish::text_request(&base)
}

/// What can go from the copy as it stands, the whole way first; empty when all of it has.
/// `pull_request`: its branch's, as last read.
#[uniffi::export]
pub fn publish_choices(
    publication: CopyPublicationView,
    pull_request: Option<CopyPullRequestView>,
) -> Vec<PublishChoiceView> {
    let commits = publication.has_uncommitted;
    let unpushed = publication.has_unpushed;
    let stage = pull_request.as_ref().map(|p| p.stage);
    let all_merged = stage == Some(PullRequestStage::Merged)
        && !commits
        && pull_request.is_some_and(|p| p.head == publication.head);
    if all_merged {
        return Vec::new();
    }
    let opens = publication.on_github
        && stage != Some(PullRequestStage::Open)
        && (commits || publication.has_commits);
    let pushes = publication.can_push && (commits || unpushed);
    let mut choices = Vec::new();
    if opens {
        choices.push(PublishChoiceView {
            label: match (commits, unpushed) {
                (true, _) => tr!("Commiter, pousser et ouvrir la pull request"),
                (false, true) => tr!("Pousser et ouvrir la pull request"),
                (false, false) => tr!("Ouvrir la pull request"),
            }
            .to_string(),
            commits,
            pushes: true,
            opens_pull_request: true,
        });
    }
    if pushes {
        choices.push(PublishChoiceView {
            label: if commits {
                tr!("Commiter et pousser")
            } else {
                tr!("Pousser")
            }
            .to_string(),
            commits,
            pushes: true,
            opens_pull_request: false,
        });
    }
    if commits {
        choices.push(PublishChoiceView {
            label: tr!("Commiter").to_string(),
            commits: true,
            pushes: false,
            opens_pull_request: false,
        });
    }
    choices
}

impl From<ProposedText> for PublishTextView {
    fn from(text: ProposedText) -> Self {
        Self {
            commit: text.commit,
            title: text.title,
            body: text.body,
        }
    }
}

fn publication_view(now: Publication, folder: String, title: String) -> CopyPublicationView {
    let on_base = now.branch.as_deref() == Some(now.base.as_str());
    let blocked = if now.at_work {
        Some(tr!(
            "Claude travaille dans cette copie : la publication attend la fin de son tour."
        ))
    } else if now.branch.is_none() || on_base {
        Some(tr!(
            "La copie n’est pas sur la branche de sa tâche : rien ne peut être publié d’ici."
        ))
    } else {
        None
    };
    let mut state = Vec::new();
    if now.uncommitted > 0 {
        state.push(uncommitted_files(now.uncommitted));
    }
    if now.unpushed > 0 && now.remote.is_some() {
        state.push(trn!(
            now.unpushed,
            "{0} commit à pousser",
            "{0} commits à pousser"
        ));
    } else if now.commits > 0 && now.remote.is_none() {
        state.push(trn!(now.commits, "{0} commit", "{0} commits"));
    }
    if state.is_empty() {
        state.push(
            if now.commits > 0 {
                tr!("Tout est poussé")
            } else {
                tr!("Rien à publier")
            }
            .to_string(),
        );
    }
    let mut warnings = Vec::new();
    if !now.secrets.is_empty() {
        warnings.push(tr!(
            "Le commit prendrait {0}, qui peut contenir un secret : à ajouter au .gitignore, sauf si c’est voulu.",
            now.secrets.join(", ")
        ));
    }
    if now.base_unpushed > 0 && now.github.is_some() {
        warnings.push(trn!(
            now.base_unpushed,
            "{1} a {0} commit pas encore poussé : il serait aussi dans la pull request.",
            "{1} a {0} commits pas encore poussés : ils seraient aussi dans la pull request.",
            now.base
        ));
    }
    CopyPublicationView {
        folder,
        branch: now.branch.unwrap_or_default(),
        base: now.base,
        head: now.head,
        state_label: state.join(" · "),
        has_uncommitted: now.uncommitted > 0,
        has_commits: now.commits > 0,
        has_unpushed: now.unpushed > 0,
        can_push: now.remote.is_some(),
        on_github: now.github.is_some(),
        blocked: blocked.map(|b| b.to_string()),
        warnings,
        title,
    }
}

fn pull_request_view(found: BranchPullRequest) -> CopyPullRequestView {
    let is_open = found.stage == Stage::Open;
    let pull_request = found.pull_request;
    CopyPullRequestView {
        stage: match found.stage {
            Stage::Open => PullRequestStage::Open,
            Stage::Merged => PullRequestStage::Merged,
            Stage::Closed => PullRequestStage::Closed,
        },
        state_label: match found.stage {
            Stage::Open => pull_request_state_label(pull_request.state),
            Stage::Merged => tr!("Fusionnée").to_string(),
            Stage::Closed => tr!("Fermée sans fusion").to_string(),
        },
        is_blocked: is_open && is_blocked(pull_request.state),
        merge: merge_view(&pull_request).filter(|_| is_open),
        number: pull_request.number,
        title: pull_request.title,
        url: pull_request.url,
        head: pull_request.head,
    }
}

/// « Fusionner » on a pull request; `None` while something holds it back.
pub(crate) fn merge_view(pull_request: &PullRequest) -> Option<MergeView> {
    if !pull_request.state.can_merge() || pull_request.head.is_empty() {
        return None;
    }
    Some(MergeView {
        repository: pull_request.repository.clone(),
        number: pull_request.number,
        head: pull_request.head.clone(),
        method: match pull_request.merge_method {
            MergeMethod::Merge => MergeMethodKind::Merge,
            MergeMethod::Squash => MergeMethodKind::Squash,
            MergeMethod::Rebase => MergeMethodKind::Rebase,
        },
        question: tr!(
            "Fusionner la pull request n° {0} dans {1} ?",
            pull_request.number,
            pull_request.base
        ),
        detail: match pull_request.merge_method {
            MergeMethod::Merge => {
                tr!(
                    "« {0} » : ses commits, avec un commit de fusion.",
                    pull_request.title
                )
            }
            MergeMethod::Squash => {
                tr!(
                    "« {0} » : ses commits réunis en un seul.",
                    pull_request.title
                )
            }
            MergeMethod::Rebase => {
                tr!(
                    "« {0} » : ses commits, un par un, à la suite.",
                    pull_request.title
                )
            }
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn publication(uncommitted: usize, commits: usize, unpushed: usize) -> CopyPublicationView {
        let now = Publication {
            branch: Some("mirador/export".into()),
            base: "main".into(),
            head: "abc".into(),
            uncommitted,
            commits,
            unpushed,
            remote: Some("origin".into()),
            github: Some("acme/app".into()),
            ..Publication::default()
        };
        publication_view(now, "/copies/app/export".into(), "Export".into())
    }

    fn pull_request(stage: PullRequestStage, head: &str) -> CopyPullRequestView {
        CopyPullRequestView {
            number: 7,
            title: "Export".into(),
            url: "https://github.com/acme/app/pull/7".into(),
            head: head.into(),
            stage,
            state_label: String::new(),
            is_blocked: false,
            merge: None,
        }
    }

    /// What each choice does: commit, push, pull request.
    fn choices(
        publication: CopyPublicationView,
        pull_request: Option<CopyPullRequestView>,
    ) -> Vec<(bool, bool, bool)> {
        publish_choices(publication, pull_request)
            .iter()
            .map(|c| (c.commits, c.pushes, c.opens_pull_request))
            .collect()
    }

    #[test]
    fn the_whole_way_comes_first_then_less() {
        assert_eq!(
            choices(publication(2, 0, 0), None),
            [
                (true, true, true),
                (true, true, false),
                (true, false, false)
            ]
        );
        assert_eq!(
            choices(publication(0, 1, 1), None),
            [(false, true, true), (false, true, false)]
        );
        assert_eq!(choices(publication(0, 1, 0), None), [(false, true, true)]);
        assert_eq!(choices(publication(0, 0, 0), None), []);
    }

    #[test]
    fn a_branch_has_one_open_pull_request_at_a_time() {
        let open = || Some(pull_request(PullRequestStage::Open, "abc"));
        assert_eq!(
            choices(publication(1, 1, 0), open()),
            [(true, true, false), (true, false, false)]
        );
        assert_eq!(choices(publication(0, 1, 0), open()), []);
        // Merged: nothing left, even once its branch is gone from GitHub; what came after goes
        // in another one.
        let merged = |head: &str| Some(pull_request(PullRequestStage::Merged, head));
        assert_eq!(choices(publication(0, 1, 1), merged("abc")), []);
        assert_eq!(
            choices(publication(0, 2, 1), merged("older")),
            [(false, true, true), (false, true, false)]
        );
    }

    #[test]
    fn without_github_the_work_is_only_pushed() {
        let mut elsewhere = publication(1, 0, 0);
        elsewhere.on_github = false;
        assert_eq!(
            choices(elsewhere.clone(), None),
            [(true, true, false), (true, false, false)]
        );
        elsewhere.can_push = false;
        assert_eq!(choices(elsewhere, None), [(true, false, false)]);
    }

    #[test]
    fn nothing_goes_from_the_base_branch_or_while_claude_works() {
        let view = |now: Publication| publication_view(now, String::new(), String::new());
        let base = Publication {
            base: "main".into(),
            ..Publication::default()
        };
        assert!(view(base.clone()).blocked.is_some());
        let on_base = Publication {
            branch: Some("main".into()),
            ..base.clone()
        };
        assert!(view(on_base).blocked.is_some());
        let own = Publication {
            branch: Some("mirador/export".into()),
            ..base
        };
        assert!(view(own.clone()).blocked.is_none());
        assert!(
            view(Publication {
                at_work: true,
                ..own
            })
            .blocked
            .is_some()
        );
    }
}
