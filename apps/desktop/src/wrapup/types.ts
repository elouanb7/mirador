// « Suivi », the queue of tasks and the alerts, as the bridge gives them (ffi/src/wrap_up.rs,
// publish.rs, task_queue.rs, alerts.rs): camelCase, words already in the interface's language,
// dates in milliseconds.

export interface ValidationItemView {
  text: string;
  isValidated: boolean;
}

/** The « À valider » of one folder's STATUS.md. */
export interface ValidationGroupView {
  workspaceId: number;
  /** « Atelier · portail ». */
  title: string;
  /** As `setValidated` takes it. */
  folder: string;
  /** `~/Code/atelier/portail`. */
  folderLabel: string;
  /** When the file was last written. */
  updatedAt: number | null;
  items: ValidationItemView[];
  leftCount: number;
  /** The conversation last active in this folder, where an answer goes. */
  replySessionId: string | null;
}

/** Files not committed, or a branch to push. */
export interface WorkLineView {
  /** The branch, or « Sans branche ». */
  branch: string;
  /** « 3 fichiers modifiés · 1 nouveau », « 2 commits à pousser ». */
  detail: string;
  /** The worktree's folder; null in the repository's own and for a branch. */
  worktreeLabel: string | null;
  at: number | null;
}

/** The work left in one repository: the files not committed first, then the branches to push. */
export interface WorkLeftView {
  workspaceId: number;
  title: string;
  folderLabel: string;
  lines: WorkLineView[];
  at: number | null;
}

/** What « Fusionner » asks GitHub: this pull request, as it was shown. */
export interface MergeView {
  repository: string;
  number: number;
  head: string;
  method: "merge" | "squash" | "rebase";
  /** The question before it goes. */
  question: string;
  detail: string;
}

/** An open pull request of the user's. */
export interface PullRequestView {
  workspaceId: number;
  project: string;
  number: number;
  title: string;
  url: string;
  /** « Vérifications en échec », « Brouillon ». */
  stateLabel: string;
  /** It waits for a fix: checks that fail, a conflict, changes asked for. */
  isBlocked: boolean;
  at: number | null;
  /** Null: something holds it back. */
  merge: MergeView | null;
  /** The isolated copy its branch was made in: offered to go once it is merged. */
  copyFolder: string | null;
}

export interface PullRequestsView {
  /** False when GitHub could not be asked: no `gh`, signed out, offline. */
  isAvailable: boolean;
  items: PullRequestView[];
}

/** A task written ahead for a workspace. */
export interface QueuedTaskView {
  id: number;
  workspaceId: number;
  /** The request as it will be handed over. */
  text: string;
  createdAt: number;
}

/** The next task of a workspace, beside its session that just finished. */
export interface TaskProposalView {
  sessionId: string;
  task: QueuedTaskView;
  /** The tasks after this one. */
  then: number;
}

/** Something worth a look. It informs only: nothing was interrupted or sent. */
export interface AlertView {
  /** Null: the plan's, no session's alone. */
  sessionId: string | null;
  /** What tells it from the others, with `since`. */
  kind: string;
  since: number;
  sentence: string;
}

/** An issue proposed from an item or an alert, for the user to read again. */
export interface LinearIssueDraft {
  title: string;
  description: string;
}
