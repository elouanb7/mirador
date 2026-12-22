// Linear's commands (src-tauri/src/linear.rs). Those that write follow a click; the core tells of
// what changed with a new state.
import { invoke } from "@tauri-apps/api/core";
import type {
  LinearFacetOption,
  LinearIssueChoices,
  LinearIssueDetail,
  LinearIssueTask,
  LinearIssueView,
  LinearNewIssue,
  LinearNewIssueChoices,
  LinearPageView,
  LinearShown,
  LinearWorkspaceSettings,
} from "./types";

export const linearApi = {
  page: (shown: LinearShown) => invoke<LinearPageView>("linear_page", { shown }),
  /** The reading goes on in the background. */
  refresh: () => invoke<void>("refresh_linear"),
  loadMore: (column: string) => invoke<void>("load_more_linear", { column }),

  move: (issueId: string, column: string) => invoke<void>("move_linear_issue", { issueId, column }),
  setPriority: (issueId: string, priority: string) => invoke<void>("set_linear_priority", { issueId, priority }),
  assign: (issueId: string, assignee: string) => invoke<void>("assign_linear_issue", { issueId, assignee }),
  detail: (issueId: string) => invoke<LinearIssueDetail>("linear_issue_detail", { issueId }),
  choices: (issueId: string) => invoke<LinearIssueChoices>("linear_issue_choices", { issueId }),
  /** What the new task's field starts with; nothing is launched. */
  task: (issueId: string) => invoke<LinearIssueTask>("linear_issue_task", { issueId }),

  newIssueChoices: (workspaceId: number | null, team: string | null) =>
    invoke<LinearNewIssueChoices>("linear_new_issue_choices", { workspaceId, team }),
  newIssueProjects: (team: string, workspaceId: number | null) =>
    invoke<LinearFacetOption[]>("linear_new_issue_projects", { team, workspaceId }),
  create: (issue: LinearNewIssue) => invoke<LinearIssueView>("create_linear_issue", { issue }),

  /** The core checks the key with Linear, then saves it; « Connecté à Atelier Nord. ». */
  saveKey: (key: string) => invoke<string>("save_linear_key", { key }),
  /** Of one Linear workspace (`LinearConnectionView.id`). */
  removeKey: (id: string) => invoke<void>("remove_linear_key", { id }),

  workspaceSettings: (workspaceId: number) =>
    invoke<LinearWorkspaceSettings>("linear_workspace_settings", { workspaceId }),
  setWorkspaceSettings: (
    workspaceId: number,
    settings: { organization: string; team: string; project: string; label: string },
  ) => invoke<void>("set_linear_workspace_settings", { workspaceId, ...settings }),
};
