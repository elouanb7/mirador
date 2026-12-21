//! What the user does to Linear's issues from Mirador, as Swift sees it: launching one (it
//! becomes a new task), creating one, changing its priority or who it is assigned to, and the
//! command that gives an agent Linear's own tools. Every call follows a click.
//! The work is in `mirador_core::linear`; this file only crosses the bridge.

use super::linear::{LinearFacetOption, LinearIssueView, issue_view, option_views};
use super::review_sheet::ReviewCommentView;
use super::{CoreError, MiradorCore, failed};
use mirador_core::linear::agent_tools;
use mirador_core::linear::draft::IssueDraft;
use mirador_core::linear::service::{IssueChoices, NewIssue};
use mirador_core::util::now_ms;
use serde::{Deserialize, Serialize};

/// An issue about to be launched: what the new task's field starts with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearIssueTask {
    /// For `CopyTask::issue_id` and `linear_launched`.
    pub issue_id: String,
    /// « ELO-142 ».
    pub identifier: String,
    pub title: String,
    /// The request, for the user to change and send.
    pub request: String,
    /// The workspace it goes to; `None`: the user picks.
    pub workspace_id: Option<i64>,
    /// The branch of its copy: Linear then follows the pull request by itself.
    pub branch: Option<String>,
}

/// The menus of an issue: `LinearFacetOption::id` goes back to the call that changes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearIssueChoices {
    /// « Sans priorité », « Urgente »…
    pub priorities: Vec<LinearFacetOption>,
    /// « Sans assignation », « Moi », then the members.
    pub assignees: Vec<LinearFacetOption>,
}

/// What the sheet of a new issue offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearNewIssueChoices {
    /// The one to create the issue in is `selected`; empty while no team is read.
    pub teams: Vec<LinearFacetOption>,
    pub priorities: Vec<LinearFacetOption>,
    pub assignees: Vec<LinearFacetOption>,
}

/// An issue to create; the ids are those of the options picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearNewIssue {
    pub team: String,
    pub title: String,
    /// Markdown.
    pub description: String,
    pub priority: String,
    pub project: Option<String>,
    pub assignee: String,
}

/// An issue proposed from something Mirador shows, for the user to read again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearIssueDraft {
    pub title: String,
    pub description: String,
}

impl From<IssueDraft> for LinearIssueDraft {
    fn from(draft: IssueDraft) -> Self {
        Self {
            title: draft.title,
            description: draft.description,
        }
    }
}

/// Linear's own tools for the agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct LinearAgentTools {
    /// Claude Code has them in every project.
    pub installed: bool,
    /// What it changes, in a sentence.
    pub label: String,
    /// To run once in a terminal; Mirador never does.
    pub command: String,
}

/// Linear's scale, from an option's id.
fn scale(id: &str) -> u8 {
    id.parse().unwrap_or(0)
}

fn choices_view(choices: IssueChoices) -> LinearIssueChoices {
    LinearIssueChoices {
        priorities: option_views(choices.priorities),
        assignees: option_views(choices.assignees),
    }
}

#[uniffi::export]
impl MiradorCore {
    /// « Lancer avec Claude »: what the new task's field starts with. Nothing is launched, and
    /// nothing changes in Linear. No network.
    pub fn linear_issue_task(&self, issue_id: String) -> Result<LinearIssueTask, CoreError> {
        let task = self.linear().issue_task(&issue_id).map_err(failed)?;
        Ok(LinearIssueTask {
            issue_id: task.issue_id,
            identifier: task.identifier,
            title: task.title,
            request: task.prompt,
            workspace_id: task.workspace_id,
            branch: task.branch,
        })
    }

    /// Before the editor opens with an issue's request: the next session of this workspace is
    /// the issue's.
    pub fn expect_linear_session(
        &self,
        issue_id: String,
        workspace_id: i64,
    ) -> Result<(), CoreError> {
        self.linear()
            .expect_session(&issue_id, workspace_id, now_ms())
            .map_err(failed)
    }

    /// The editor did not open after `expect_linear_session`.
    pub fn forget_linear_launch(&self, issue_id: String) {
        self.linear().forget_launch(&issue_id);
    }

    /// An issue was launched: in `session_id` when Mirador started it, in the editor otherwise.
    /// It goes to « In Progress » when it had not started. Returns « ELO-142 passe en In
    /// Progress. », or why it did not; `None` when nothing changed. Waits for Linear: call it
    /// off the main thread.
    pub fn linear_launched(
        &self,
        issue_id: String,
        workspace_id: Option<i64>,
        session_id: Option<String>,
    ) -> Result<Option<String>, CoreError> {
        self.linear()
            .launched(&issue_id, workspace_id, session_id.as_deref(), now_ms())
            .map_err(failed)
    }

    /// The issues assigned to the user, still to do and that no session took, the most pressing
    /// first. No network.
    pub fn linear_assigned_issues(&self) -> Result<Vec<LinearIssueView>, CoreError> {
        let cards = self.linear().assigned(now_ms()).map_err(failed)?;
        let workspaces = self.registry()?;
        Ok(cards
            .into_iter()
            .map(|card| issue_view(card, &workspaces))
            .collect())
    }

    /// The menus of an issue. No network.
    pub fn linear_issue_choices(&self, issue_id: String) -> Result<LinearIssueChoices, CoreError> {
        self.linear()
            .issue_choices(&issue_id)
            .map(choices_view)
            .map_err(failed)
    }

    /// Another priority: it shows at once, then Linear is told; back as it was if Linear refuses
    /// (the error says so). Waits for Linear: call it off the main thread.
    pub fn set_linear_priority(&self, issue_id: String, priority: String) -> Result<(), CoreError> {
        self.linear()
            .set_priority(&issue_id, scale(&priority))
            .map_err(failed)
    }

    /// Assigns an issue, or frees it. The same as `set_linear_priority` otherwise.
    pub fn assign_linear_issue(&self, issue_id: String, assignee: String) -> Result<(), CoreError> {
        self.linear()
            .assign(&issue_id, Some(&assignee))
            .map_err(failed)
    }

    /// What the sheet of a new issue offers: for `team` once picked, else the team of the
    /// workspace it is about. No network.
    pub fn linear_new_issue_choices(
        &self,
        workspace_id: Option<i64>,
        team: Option<String>,
    ) -> Result<LinearNewIssueChoices, CoreError> {
        let offered = self
            .linear()
            .new_issue_choices(workspace_id, team.as_deref())
            .map_err(failed)?;
        let choices = choices_view(offered.choices);
        Ok(LinearNewIssueChoices {
            teams: option_views(offered.teams),
            priorities: choices.priorities,
            assignees: choices.assignees,
        })
    }

    /// The projects of a team, the workspace's own `selected`. Waits for Linear.
    pub fn linear_new_issue_projects(
        &self,
        team: String,
        workspace_id: Option<i64>,
    ) -> Result<Vec<LinearFacetOption>, CoreError> {
        self.linear()
            .new_issue_projects(&team, workspace_id)
            .map(option_views)
            .map_err(failed)
    }

    /// « Créer l'issue ». Waits for Linear: call it off the main thread.
    pub fn create_linear_issue(&self, issue: LinearNewIssue) -> Result<LinearIssueView, CoreError> {
        let card = self
            .linear()
            .create_issue(
                &NewIssue {
                    team_id: issue.team,
                    title: issue.title,
                    description: issue.description,
                    priority: scale(&issue.priority),
                    project_id: issue.project,
                    assignee_id: Some(issue.assignee),
                },
                now_ms(),
            )
            .map_err(failed)?;
        let workspaces = self.registry()?;
        Ok(issue_view(card, &workspaces))
    }
}

/// Whether Claude Code has Linear's tools, and the command that adds them. Reads a file: call it
/// off the main thread.
#[uniffi::export]
pub fn linear_agent_tools() -> LinearAgentTools {
    let installed = agent_tools::claude_has_linear(&mirador_core::paths::claude_json());
    LinearAgentTools {
        installed,
        label: agent_tools::label(installed),
        command: agent_tools::CLAUDE_COMMAND.into(),
    }
}

/// « Créer une issue » on an item « À valider » of `project`.
#[uniffi::export]
pub fn linear_draft_from_validation(text: String, project: String) -> LinearIssueDraft {
    IssueDraft::from_validation(&text, &project).into()
}

/// « Créer une issue » from the comments of « À relire ».
#[uniffi::export]
pub fn linear_draft_from_review(
    comments: Vec<ReviewCommentView>,
    session: String,
    request: Option<String>,
) -> LinearIssueDraft {
    let comments: Vec<_> = comments.into_iter().map(Into::into).collect();
    IssueDraft::from_review(&comments, &session, request.as_deref()).into()
}

/// « Créer une issue » on a session's alert.
#[uniffi::export]
pub fn linear_draft_from_alert(sentence: String, session: String) -> LinearIssueDraft {
    IssueDraft::from_alert(&sentence, &session).into()
}
