//! « Lancer avec Claude »: an issue becomes a new task, in the workspace it goes to. The user
//! reads the request in the new task's field and sends it from there, in Mirador or in an editor;
//! a copy made for it takes the branch Linear suggests ([`Issue::branch_name`]), so that Linear
//! follows the pull request by itself. Once it is launched, the issue is linked to its session and
//! goes to « In Progress »; nothing changes in Linear before.

use super::*;
use crate::linear::launch_prompt;

/// An issue about to be launched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueTask {
    pub issue_id: String,
    /// « ELO-142 ».
    pub identifier: String,
    pub title: String,
    /// The request to start from, for the user to change and send.
    pub prompt: String,
    /// Where it goes; `None`: the user picks.
    pub workspace_id: Option<i64>,
    /// The branch Linear suggests.
    pub branch: Option<String>,
}

impl IssueTask {
    /// « ELO-142 Corriger l'export PDF »: what its copy is named after.
    pub fn label(&self) -> String {
        format!("{} {}", self.identifier, self.title)
    }
}

impl LinearService {
    /// What launching an issue already read puts in the new task's field. No network.
    pub fn issue_task(&self, issue_id: &str) -> Result<IssueTask, String> {
        let issue = self.issue_to_change(issue_id)?;
        let (workspaces, routes) = self.registry()?;
        let link = self.link_of(&issue)?;
        let targets = routing::targets(&workspaces, &routes);
        let several = self.lock().connections().len() > 1;
        let url = Some(issue.url.as_str()).filter(|url| several && !url.is_empty());
        Ok(IssueTask {
            prompt: launch_prompt(&issue.identifier, url),
            workspace_id: routing::route(&issue, &targets, link.as_ref()).workspace_id,
            issue_id: issue.id,
            identifier: issue.identifier,
            title: issue.title,
            branch: issue.branch_name,
        })
    }

    fn link_of(&self, issue: &Issue) -> Result<Option<Link>, String> {
        let links = read(self.store.as_ref(), |store| store.linear_links()).map_err(internal)?;
        Ok(links.into_iter().find(|link| link.issue_id == issue.id))
    }

    /// Before an editor opens with the request: the session that starts there is the issue's.
    pub fn expect_session(
        &self,
        issue_id: &str,
        workspace_id: i64,
        now: i64,
    ) -> Result<(), String> {
        let issue = self.issue_to_change(issue_id)?;
        self.launch_workspace(workspace_id)?;
        read(self.store.as_ref(), |store| {
            store.record_linear_launch(&issue.id, &issue.identifier, workspace_id, now)
        })
        .map_err(internal)?;
        self.store.notify();
        Ok(())
    }

    /// The editor could not open: the issue is not waiting for a session.
    pub fn forget_launch(&self, issue_id: &str) {
        let forgotten = read(self.store.as_ref(), |store| {
            store.forget_linear_launch(issue_id)
        });
        if let Err(error) = forgotten {
            internal(error);
        }
        self.store.notify();
    }

    /// The issue was launched: in `session_id` when Mirador started it, else in the editor
    /// ([`Self::expect_session`] came first). It goes to « In Progress » in Linear when it had
    /// not started. Blocks on the network. Returns the sentence to show; `None` when the issue
    /// stays where it was.
    pub fn launched(
        &self,
        issue_id: &str,
        workspace_id: Option<i64>,
        session_id: Option<&str>,
        now: i64,
    ) -> Result<Option<String>, String> {
        let issue = self.issue_to_change(issue_id)?;
        if let Some(session_id) = session_id {
            read(self.store.as_ref(), |store| {
                store.record_linear_session(
                    &issue.id,
                    &issue.identifier,
                    workspace_id,
                    session_id,
                    now,
                )
            })
            .map_err(internal)?;
            self.store.notify();
        }

        // With the key of the issue's own Linear workspace, and its team's states if read.
        let found = {
            let state = self.lock();
            state
                .connection_of(&issue)
                .map(|c| (c.saved.key.clone(), c.team_states(&issue.team.id)))
        };
        let Some((key, states)) = found else {
            return Ok(None);
        };
        let moved = self.client(&key).start(&issue, &states);
        let message = match moved {
            Ok(Some(state)) => {
                self.lock()
                    .change(&issue.id, |issue| issue.state = state.clone());
                Some(tr!("{0} passe en {1}.", issue.identifier, state.name))
            }
            Ok(None) => None,
            Err(error) => Some(tr!(
                "{0} reste en {1} : {2}",
                issue.identifier,
                issue.state.name,
                error
            )),
        };
        self.store.notify();
        Ok(message)
    }

    fn launch_workspace(&self, workspace_id: i64) -> Result<Workspace, String> {
        read(self.store.as_ref(), |store| store.workspace(workspace_id))
            .map_err(internal)?
            .filter(|w| w.status != WorkspaceStatus::Ignored)
            .ok_or_else(|| tr!("Workspace n° {0} introuvable.", workspace_id))
    }

    /// The issues assigned to the key's owner, still to do and that no session took: those the
    /// interface offers to launch, the most pressing first. No network.
    pub fn assigned(&self, now: i64) -> Result<Vec<Card>, String> {
        let (issues, several) = {
            let state = self.lock();
            let issues: Vec<Issue> = state
                .connections()
                .iter()
                .flat_map(|c| c.to_do().cloned())
                .collect();
            (issues, state.connections().len() > 1)
        };
        if issues.is_empty() {
            return Ok(Vec::new());
        }
        let inputs = self.board_inputs()?;
        let targets = routing::targets(&inputs.workspaces, &inputs.routes);
        let mut issues: Vec<Issue> = issues
            .into_iter()
            .filter(|issue| {
                let link = inputs.links.iter().find(|l| l.issue_id == issue.id);
                !board::with_claude(link, now)
            })
            .collect();
        issues.sort_by_cached_key(|issue| {
            (
                // No priority comes last, as in Linear.
                if issue.priority == 0 {
                    u8::MAX
                } else {
                    issue.priority
                },
                issue.due_date.is_none(),
                issue.due_date.clone(),
                std::cmp::Reverse(issue.updated_at.clone()),
            )
        });
        Ok(issues
            .iter()
            .map(|issue| {
                let link = inputs.links.iter().find(|l| l.issue_id == issue.id);
                let mut card = board::card(
                    issue,
                    &targets,
                    link,
                    &inputs.sessions,
                    &self.states_of(issue),
                    now,
                );
                card.organization_name = issue
                    .organization
                    .as_ref()
                    .filter(|_| several)
                    .map(|o| o.name.clone());
                card
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;
    use crate::linear::api::tests::{AUTH_ERROR, ISSUES_LAST_PAGE};

    const STARTED: &str = r#"{"data":{"issueUpdate":{"success":true,"issue":{"state":{"id":"state-stu-progress","name":"In Progress","type":"started"}}}}}"#;

    fn session(id: &str) -> Session {
        Session {
            session_id: id.into(),
            workspace_id: None,
            title: None,
            state: crate::model::SessionState::Running,
            cwd: "/w/portail".into(),
            transcript_path: None,
            entrypoint: None,
            started_at: NOW,
            last_activity_at: NOW,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    fn links(access: &TestStore) -> Vec<Link> {
        read(access as &dyn StoreAccess, |s| s.linear_links()).unwrap()
    }

    #[test]
    fn an_issue_becomes_a_task_on_the_branch_linear_suggests() {
        let (service, transport, access, workspace) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let task = service.issue_task("issue-stu-3").unwrap();
        assert_eq!(
            task,
            IssueTask {
                issue_id: "issue-stu-3".into(),
                identifier: "STU-3".into(),
                title: "Page de connexion".into(),
                prompt: "Prends l'issue STU-3 avec le MCP Linear. Pose-moi tes questions avant de commencer.".into(),
                workspace_id: Some(workspace),
                branch: Some("elouan/stu-3-page-de-connexion".into()),
            }
        );
        assert_eq!(task.label(), "STU-3 Page de connexion");
        // Reading it is not launching it.
        assert!(links(&access).is_empty());
        assert!(service.issue_task("ELO-404").is_err());
    }

    #[test]
    fn a_session_of_mirador_s_takes_its_issue_at_once() {
        let (service, transport, access, workspace) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        transport.reply("MiradorMoveIssue", 200, STARTED);
        service.sync(NOW).unwrap();
        assert_eq!(service.assigned(NOW).unwrap().len(), 1);

        // Another launch, waiting for the editor in the same workspace, caught its session first.
        read(access.as_ref() as &dyn StoreAccess, |s| {
            s.save_session(&session("session-1"))?;
            s.record_linear_launch("issue-other", "STU-9", workspace, NOW)?;
            s.link_linear_session("issue-other", "session-1", NOW)
        })
        .unwrap();
        let said = service
            .launched("issue-stu-3", Some(workspace), Some("session-1"), NOW)
            .unwrap();
        assert_eq!(said.as_deref(), Some("STU-3 passe en In Progress."));
        let links = links(&access);
        let session_of = |id: &str| {
            links
                .iter()
                .find(|l| l.issue_id == id)
                .and_then(|l| l.session_id.clone())
        };
        assert_eq!(session_of("issue-stu-3").as_deref(), Some("session-1"));
        assert_eq!(
            session_of("issue-other"),
            None,
            "it waits for its own again"
        );

        let board = service.board(&Shown::default(), NOW + 1000).unwrap();
        let card = &column(&board, "In Progress").cards[0];
        assert_eq!(card.identifier, "STU-3");
        assert!(!card.can_launch);
        assert_eq!(board.to_launch, 0);
        assert!(service.assigned(NOW).unwrap().is_empty());
        // Started already: Linear is not asked again.
        let asked_before = asked(&transport, "MiradorMoveIssue");
        assert_eq!(
            service
                .launched("issue-stu-3", Some(workspace), Some("session-2"), NOW)
                .unwrap(),
            None
        );
        assert_eq!(asked(&transport, "MiradorMoveIssue"), asked_before);
    }

    #[test]
    fn an_editor_s_session_is_expected_until_it_cannot_open() {
        let (service, transport, access, workspace) = setup(Some("k"));
        atelier(&transport, ISSUES_LAST_PAGE);
        transport.reply("MiradorMoveIssue", 401, AUTH_ERROR);
        service.sync(NOW).unwrap();
        service
            .expect_session("issue-stu-3", workspace, NOW)
            .unwrap();
        let board = service.board(&Shown::default(), NOW + 1000).unwrap();
        let card = &column(&board, "Todo").cards[0];
        assert_eq!(card.status_label.as_deref(), Some(board::SESSION_EXPECTED));
        assert_eq!(asked(&transport, "MiradorMoveIssue"), 0, "not opened yet");

        service.forget_launch("issue-stu-3");
        assert!(links(&access).is_empty());
        assert!(service.expect_session("issue-stu-3", 999, NOW).is_err());

        // Opened, but Linear refuses: the launch stays, and the user knows.
        service
            .expect_session("issue-stu-3", workspace, NOW)
            .unwrap();
        let said = service
            .launched("issue-stu-3", Some(workspace), None, NOW)
            .unwrap()
            .unwrap();
        assert!(said.starts_with("STU-3 reste en Todo : "), "{said}");
        assert_eq!(links(&access).len(), 1);
    }

    #[test]
    fn the_issues_to_launch_come_by_urgency() {
        let (service, transport, _, _) = setup(Some("k"));
        let node = |id: &str, priority: u8, due: &str, updated: &str| {
            let mut issue = crate::linear::api::tests::fixture(ISSUES_LAST_PAGE)
                .pointer("/data/issues/nodes/0")
                .cloned()
                .unwrap();
            issue["id"] = serde_json::json!(id);
            issue["identifier"] = serde_json::json!(id);
            issue["priority"] = serde_json::json!(priority);
            issue["updatedAt"] = serde_json::json!(updated);
            if !due.is_empty() {
                issue["dueDate"] = serde_json::json!(due);
            }
            issue
        };
        let mine = serde_json::json!({"data": {"issues": {"nodes": [
            node("STU-1", 0, "", "2026-12-12T10:00:00.000Z"),
            node("STU-2", 2, "", "2026-12-01T10:00:00.000Z"),
            node("STU-4", 2, "2026-12-30", "2026-12-01T10:00:00.000Z"),
            node("STU-5", 1, "", "2026-12-01T10:00:00.000Z"),
            node("STU-6", 2, "", "2026-12-05T10:00:00.000Z"),
        ]}}});
        transport.reply("MiradorMine", 200, &mine.to_string());
        atelier(&transport, ISSUES_LAST_PAGE);
        service.sync(NOW).unwrap();
        let order: Vec<String> = service
            .assigned(NOW)
            .unwrap()
            .into_iter()
            .map(|card| card.identifier)
            .collect();
        assert_eq!(order, ["STU-5", "STU-4", "STU-6", "STU-2", "STU-1"]);
    }
}
