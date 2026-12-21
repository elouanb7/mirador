// The commands of « Suivi », the queue of tasks and the alerts (src-tauri/src/wrap_up.rs). What
// writes, launches or merges is called after a click or ↩ only.
import { invoke } from "@tauri-apps/api/core";
import type {
  AlertView,
  LinearIssueDraft,
  MergeView,
  PullRequestsView,
  QueuedTaskView,
  TaskProposalView,
  ValidationGroupView,
  WorkLeftView,
} from "./types";

export const wrapUpApi = {
  // « Suivi »
  validations: () => invoke<ValidationGroupView[]>("validations"),
  /** Mirador alone remembers it: the STATUS.md is not written. */
  setValidated: (folder: string, text: string, validated: boolean) =>
    invoke<void>("set_validated", { folder, text, validated }),
  /** The start of a message that quotes the item. */
  replyDraft: (text: string) => invoke<string>("validation_reply_draft", { text }),
  /** Runs git in every project. */
  workLeft: () => invoke<WorkLeftView[]>("work_left"),
  /** Asks GitHub, through the user's `gh`. */
  pullRequests: () => invoke<PullRequestsView>("pull_requests"),
  /** « Fusionner », once the user said yes to `merge.question`. */
  mergePullRequest: (merge: MergeView) => invoke<void>("merge_pull_request", { merge }),
  /** « Supprimer la copie » : what was done, in a sentence. */
  removeMergedCopy: (folder: string) => invoke<string>("remove_merged_copy", { folder }),

  // The queue of tasks
  queuedTasks: () => invoke<QueuedTaskView[]>("queued_tasks"),
  proposedTasks: () => invoke<TaskProposalView[]>("proposed_tasks"),
  editQueuedTask: (id: number, text: string) => invoke<void>("edit_queued_task", { id, text }),
  /** To `index` in its workspace's queue (0 is first). */
  moveQueuedTask: (id: number, index: number) => invoke<void>("move_queued_task", { id, index }),
  removeQueuedTask: (id: number) => invoke<void>("remove_queued_task", { id }),
  /** « Lancer » : the id of the session Mirador started; null when the editor opened instead. */
  launchQueuedTask: (id: number) => invoke<string | null>("launch_queued_task", { id }),

  // The alerts
  alerts: () => invoke<AlertView[]>("alerts"),
  dismissAlert: (alert: AlertView) => invoke<void>("dismiss_alert", { alert }),

  // « Créer une issue »
  writesIssues: () => invoke<boolean>("wrapup_writes_issues"),
  draftFromValidation: (text: string, project: string) =>
    invoke<LinearIssueDraft>("linear_draft_from_validation", { text, project }),
  draftFromAlert: (sentence: string, session: string) =>
    invoke<LinearIssueDraft>("linear_draft_from_alert", { sentence, session }),
};

/**
 * « Mettre en file » : after the workspace's other tasks; nothing starts. The new state that
 * follows shows it. Rejects with the core's sentence (an empty text, a workspace gone).
 */
export const queueTask = (workspaceId: number, text: string) => invoke<void>("queue_task", { workspaceId, text });
