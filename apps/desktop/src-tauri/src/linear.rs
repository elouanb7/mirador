//! The Linear page's commands: they cross to the bridge's calls (`ffi/src/linear.rs`,
//! `linear_edit.rs`), whose views go to the interface as they are. Each write follows a click.
//!
//! The first call wakes the core's Linear service, which reads the keychain, then Linear on its
//! own and says so with a new state. The calls that wait for Linear say it below.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use serde::Serialize;
use tauri::{Manager, State};

/// What every place of the interface that speaks of Linear reads at each new state: the page,
/// the sidebar's count, the issues to launch of a workspace, the keys.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinearPage {
    pub board: ffi::LinearBoardView,
    /// The issues assigned to the user, left to launch, the most pressing first.
    pub assigned: Vec<ffi::LinearIssueView>,
    pub key: ffi::LinearKeyStatus,
    /// The Linear workspaces whose key is saved.
    pub connections: Vec<ffi::LinearConnectionView>,
}

/// The main window came to the front, or closed: the core reads Linear often, or now and then. Off
/// the main thread: the first call reads the database.
pub(crate) fn window_open(app: &tauri::AppHandle, open: bool) {
    let Some(core) = app.state::<Mirador>().core.clone() else {
        return;
    };
    tauri::async_runtime::spawn_blocking(move || core.set_linear_window_open(open));
}

// MARK: The page

/// No network: what the core last read, filtered. Another filter makes it read Linear again in
/// the background.
#[tauri::command]
pub async fn linear_page(
    mirador: State<'_, Mirador>,
    shown: ffi::LinearShown,
) -> CommandResult<LinearPage> {
    off_main(&mirador, move |core| {
        Ok(LinearPage {
            board: core.linear_board(shown)?,
            assigned: core.linear_assigned_issues()?,
            key: core.linear_key_status(),
            connections: core.linear_connections(),
        })
    })
    .await
}

/// « Actualiser ». The reading goes on in the background.
#[tauri::command]
pub async fn refresh_linear(mirador: State<'_, Mirador>) -> CommandResult<()> {
    off_main(&mirador, |core| {
        core.refresh_linear();
        Ok(())
    })
    .await
}

/// « Voir plus » of a column. The reading goes on in the background.
#[tauri::command]
pub async fn load_more_linear(mirador: State<'_, Mirador>, column: String) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.load_more_linear(column);
        Ok(())
    })
    .await
}

// MARK: An issue

/// Another state: it shows at once (a new state), then Linear is told; back where it was if
/// Linear refuses. Waits for Linear.
#[tauri::command]
pub async fn move_linear_issue(
    mirador: State<'_, Mirador>,
    issue_id: String,
    column: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.move_linear_issue(issue_id, column)
    })
    .await
}

/// Waits for Linear.
#[tauri::command]
pub async fn linear_issue_detail(
    mirador: State<'_, Mirador>,
    issue_id: String,
) -> CommandResult<ffi::LinearIssueDetail> {
    off_main(&mirador, move |core| core.linear_issue_detail(issue_id)).await
}

/// The priorities and the people of its menus. No network.
#[tauri::command]
pub async fn linear_issue_choices(
    mirador: State<'_, Mirador>,
    issue_id: String,
) -> CommandResult<ffi::LinearIssueChoices> {
    off_main(&mirador, move |core| core.linear_issue_choices(issue_id)).await
}

/// Like `move_linear_issue`. Waits for Linear.
#[tauri::command]
pub async fn set_linear_priority(
    mirador: State<'_, Mirador>,
    issue_id: String,
    priority: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.set_linear_priority(issue_id, priority)
    })
    .await
}

/// Like `move_linear_issue`. Waits for Linear.
#[tauri::command]
pub async fn assign_linear_issue(
    mirador: State<'_, Mirador>,
    issue_id: String,
    assignee: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.assign_linear_issue(issue_id, assignee)
    })
    .await
}

/// « Lancer avec Claude »: what the new task's field starts with. Nothing is launched here, and
/// nothing changes in Linear. No network.
#[tauri::command]
pub async fn linear_issue_task(
    mirador: State<'_, Mirador>,
    issue_id: String,
) -> CommandResult<ffi::LinearIssueTask> {
    off_main(&mirador, move |core| core.linear_issue_task(issue_id)).await
}

// MARK: A new issue

/// The teams, the priorities and the people offered, for `team` once picked. No network.
#[tauri::command]
pub async fn linear_new_issue_choices(
    mirador: State<'_, Mirador>,
    workspace_id: Option<i64>,
    team: Option<String>,
) -> CommandResult<ffi::LinearNewIssueChoices> {
    off_main(&mirador, move |core| {
        core.linear_new_issue_choices(workspace_id, team)
    })
    .await
}

/// The projects of a team. Waits for Linear.
#[tauri::command]
pub async fn linear_new_issue_projects(
    mirador: State<'_, Mirador>,
    team: String,
    workspace_id: Option<i64>,
) -> CommandResult<Vec<ffi::LinearFacetOption>> {
    off_main(&mirador, move |core| {
        core.linear_new_issue_projects(team, workspace_id)
    })
    .await
}

/// « Créer l'issue ». Waits for Linear.
#[tauri::command]
pub async fn create_linear_issue(
    mirador: State<'_, Mirador>,
    issue: ffi::LinearNewIssue,
) -> CommandResult<ffi::LinearIssueView> {
    off_main(&mirador, move |core| core.create_linear_issue(issue)).await
}

// MARK: The keys, and what a workspace is linked to

/// Checks the key with Linear, then saves it in the system's keychain beside those of the other
/// Linear workspaces. Returns « Connecté à Atelier Nord. ». Waits for Linear.
#[tauri::command]
pub async fn save_linear_key(mirador: State<'_, Mirador>, key: String) -> CommandResult<String> {
    off_main(&mirador, move |core| core.save_linear_key(key)).await
}

/// « Retirer » (after the interface's confirmation), for one Linear workspace.
#[tauri::command]
pub async fn remove_linear_key(mirador: State<'_, Mirador>, id: String) -> CommandResult<()> {
    off_main(&mirador, move |core| core.remove_linear_key(id)).await
}

#[tauri::command]
pub async fn linear_workspace_settings(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
) -> CommandResult<ffi::LinearWorkspaceSettings> {
    off_main(&mirador, move |core| {
        core.linear_workspace_settings(workspace_id)
    })
    .await
}

/// An empty text clears its setting.
#[tauri::command]
pub async fn set_linear_workspace_settings(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    organization: String,
    team: String,
    project: String,
    label: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.set_linear_workspace_settings(workspace_id, organization, team, project, label)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn person() -> ffi::LinearPerson {
        ffi::LinearPerson {
            id: "user-2".into(),
            name: "Camille Durand".into(),
            initials: "CD".into(),
            color: "#26a269".into(),
        }
    }

    fn issue() -> ffi::LinearIssueView {
        ffi::LinearIssueView {
            id: "issue-142".into(),
            identifier: "POR-142".into(),
            title: "Ajouter le scope studio au portail".into(),
            url: "https://linear.app/atelier/issue/POR-142".into(),
            column: "unstarted:todo".into(),
            state_label: "Todo".into(),
            state_kind: ffi::LinearStateKind::Unstarted,
            state_color: "#8a8f98".into(),
            workspace_id: Some(1),
            workspace_name: Some("portail".into()),
            route_label: "Projet Portail client".into(),
            choices: vec![ffi::WorkspaceChoice {
                id: 1,
                name: "portail".into(),
                client: Some("atelier".into()),
            }],
            session_id: Some("session-1".into()),
            session_state: Some(ffi::SessionState::Waiting),
            status_label: Some("En attente".into()),
            pull_request_url: Some("https://github.com/atelier/portail/pull/214".into()),
            team_name: "Portail".into(),
            team_key: "POR".into(),
            team_color: Some("#5e6ad2".into()),
            project_name: Some("Portail client".into()),
            project_color: Some("#26b5ce".into()),
            organization_name: Some("Atelier Nord".into()),
            assignee: Some(person()),
            labels: vec![ffi::LinearLabel {
                name: "Bug".into(),
                color: "#eb5757".into(),
            }],
            priority: ffi::LinearPriority::Urgent,
            priority_label: Some("Urgente".into()),
            urgent: true,
            due_label: Some("Pour demain".into()),
            overdue: false,
            updated_label: "il y a 2 h".into(),
            can_launch: false,
            columns: vec!["unstarted:todo".into()],
        }
    }

    fn option() -> ffi::LinearFacetOption {
        ffi::LinearFacetOption {
            id: "t1".into(),
            title: "Portail".into(),
            detail: Some("POR".into()),
            section: Some("Atelier Nord".into()),
            color: Some("#5e6ad2".into()),
            initials: Some("CD".into()),
            selected: true,
        }
    }

    fn related() -> ffi::LinearRelatedIssue {
        ffi::LinearRelatedIssue {
            id: "issue-120".into(),
            identifier: "POR-120".into(),
            title: "Page de connexion du studio".into(),
            url: "https://linear.app/atelier/issue/POR-120".into(),
            state_label: "Done".into(),
            state_kind: ffi::LinearStateKind::Completed,
            state_color: "#5e6ad2".into(),
        }
    }

    /// The names of an object, sorted: what `src/linear/types.ts` declares.
    fn keys(value: &Value) -> Vec<&str> {
        let mut keys: Vec<_> = value
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        keys
    }

    const ISSUE: [&str; 32] = [
        "assignee",
        "canLaunch",
        "choices",
        "column",
        "columns",
        "dueLabel",
        "id",
        "identifier",
        "labels",
        "organizationName",
        "overdue",
        "priority",
        "priorityLabel",
        "projectColor",
        "projectName",
        "pullRequestUrl",
        "routeLabel",
        "sessionId",
        "sessionState",
        "stateColor",
        "stateKind",
        "stateLabel",
        "statusLabel",
        "teamColor",
        "teamKey",
        "teamName",
        "title",
        "updatedLabel",
        "urgent",
        "url",
        "workspaceId",
        "workspaceName",
    ];

    const OPTION: [&str; 7] = [
        "color", "detail", "id", "initials", "section", "selected", "title",
    ];

    #[test]
    fn the_page_crosses_with_the_names_typescript_reads() {
        let page = serde_json::to_value(LinearPage {
            board: ffi::LinearBoardView {
                connected: true,
                subtitle: "Issues lues il y a 2 min.".into(),
                error: Some("Linear ne répond pas.".into()),
                syncing: false,
                columns: vec![ffi::LinearColumnView {
                    key: "unstarted:todo".into(),
                    title: "Todo".into(),
                    kind: ffi::LinearStateKind::Unstarted,
                    color: "#8a8f98".into(),
                    empty_label: "Aucune issue.".into(),
                    issues: vec![issue()],
                    more: true,
                    loading: false,
                }],
                column_options: vec![ffi::LinearColumnOption {
                    key: "unstarted:todo".into(),
                    title: "Todo".into(),
                    kind: ffi::LinearStateKind::Unstarted,
                    color: "#8a8f98".into(),
                    shown: true,
                }],
                to_launch_count: 3,
                facets: vec![ffi::LinearFacet {
                    kind: ffi::LinearFacetKind::Team,
                    title: "Équipe".into(),
                    label: "Portail".into(),
                    active: true,
                    options: vec![option()],
                }],
                sorts: vec![ffi::LinearSortOption {
                    sort: ffi::LinearSort::DueDate,
                    title: "Échéance".into(),
                }],
                empty_title: "Aucune clé Linear enregistrée.".into(),
                empty_message: "Une clé personnelle suffit.".into(),
            },
            assigned: vec![issue()],
            key: ffi::LinearKeyStatus {
                state: ffi::LinearKeyState::Present,
                label: "Connecté à Atelier Nord.".into(),
                error: None,
            },
            connections: vec![ffi::LinearConnectionView {
                id: "org-1".into(),
                name: "Atelier Nord".into(),
                label: "Clé enregistrée.".into(),
                error: None,
            }],
        })
        .unwrap();

        assert_eq!(keys(&page), ["assigned", "board", "connections", "key"]);
        assert_eq!(keys(&page["key"]), ["error", "label", "state"]);
        assert_eq!(page["key"]["state"], "present");
        assert_eq!(
            keys(&page["connections"][0]),
            ["error", "id", "label", "name"]
        );
        let board = &page["board"];
        assert_eq!(
            keys(board),
            [
                "columnOptions",
                "columns",
                "connected",
                "emptyMessage",
                "emptyTitle",
                "error",
                "facets",
                "sorts",
                "subtitle",
                "syncing",
                "toLaunchCount"
            ]
        );
        assert_eq!(
            keys(&board["columns"][0]),
            [
                "color",
                "emptyLabel",
                "issues",
                "key",
                "kind",
                "loading",
                "more",
                "title"
            ]
        );
        assert_eq!(
            keys(&board["columnOptions"][0]),
            ["color", "key", "kind", "shown", "title"]
        );
        assert_eq!(
            keys(&board["facets"][0]),
            ["active", "kind", "label", "options", "title"]
        );
        assert_eq!(board["facets"][0]["kind"], "team");
        assert_eq!(keys(&board["facets"][0]["options"][0]), OPTION);
        assert_eq!(
            board["sorts"][0],
            json!({ "sort": "dueDate", "title": "Échéance" })
        );
        for issue in [&board["columns"][0]["issues"][0], &page["assigned"][0]] {
            assert_eq!(keys(issue), ISSUE);
            assert_eq!(issue["stateKind"], "unstarted");
            assert_eq!(issue["priority"], "urgent");
            assert_eq!(issue["sessionState"], "waiting");
            assert_eq!(keys(&issue["choices"][0]), ["client", "id", "name"]);
            assert_eq!(
                keys(&issue["assignee"]),
                ["color", "id", "initials", "name"]
            );
            assert_eq!(keys(&issue["labels"][0]), ["color", "name"]);
        }
    }

    #[test]
    fn an_issue_in_full_crosses_with_the_names_typescript_reads() {
        let detail = serde_json::to_value(ffi::LinearIssueDetail {
            issue: issue(),
            description: "Le **studio** se connecte.".into(),
            created_label: "Créée le 3 décembre par Camille Durand".into(),
            updated_label: "Modifiée il y a 2 h".into(),
            parent: Some(related()),
            children: vec![related()],
            comments: vec![ffi::LinearComment {
                id: "comment-1".into(),
                author: person(),
                body: "À relire.".into(),
                at_label: "il y a 1 h".into(),
            }],
            more_comments: true,
            attachments: vec![ffi::LinearAttachment {
                title: "Scope studio".into(),
                subtitle: Some("#214".into()),
                url: "https://github.com/atelier/portail/pull/214".into(),
            }],
        })
        .unwrap();

        assert_eq!(
            keys(&detail),
            [
                "attachments",
                "children",
                "comments",
                "createdLabel",
                "description",
                "issue",
                "moreComments",
                "parent",
                "updatedLabel"
            ]
        );
        assert_eq!(keys(&detail["issue"]), ISSUE);
        for issue in [&detail["parent"], &detail["children"][0]] {
            assert_eq!(
                keys(issue),
                [
                    "id",
                    "identifier",
                    "stateColor",
                    "stateKind",
                    "stateLabel",
                    "title",
                    "url"
                ]
            );
            assert_eq!(issue["stateKind"], "completed");
        }
        assert_eq!(
            keys(&detail["comments"][0]),
            ["atLabel", "author", "body", "id"]
        );
        assert_eq!(
            keys(&detail["attachments"][0]),
            ["subtitle", "title", "url"]
        );
    }

    #[test]
    fn what_the_interface_sends_is_read() {
        let shown: ffi::LinearShown = serde_json::from_value(json!({
            "organizations": [], "teams": ["t1"], "projects": [], "labels": [], "assignees": ["me"],
            "sort": "updated", "search": "por-142", "hiddenColumns": ["canceled:canceled"],
        }))
        .unwrap();
        assert_eq!(shown.sort, ffi::LinearSort::Updated);
        assert_eq!(shown.hidden_columns, ["canceled:canceled"]);

        let new: ffi::LinearNewIssue = serde_json::from_value(json!({
            "team": "t1", "title": "Titre", "description": "", "priority": "0",
            "project": null, "assignee": "me",
        }))
        .unwrap();
        assert_eq!((new.project, new.priority.as_str()), (None, "0"));
    }
}
