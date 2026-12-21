// The Linear page's data, as the bridge gives it (ffi/src/linear.rs, linear_edit.rs): camelCase,
// words already in the interface's language.

/** An issue about to be launched: what the new task's field starts with. */
export interface LinearIssueTask {
  issueId: string;
  /** « ELO-142 ». */
  identifier: string;
  title: string;
  /** The request, for the user to change and send. */
  request: string;
  /** The workspace it goes to; null: the user picks. */
  workspaceId: number | null;
  /** The branch of its copy: Linear then follows the pull request by itself. */
  branch: string | null;
}

/** What « Nouvelle issue » starts with. */
export interface LinearNewIssueSeed {
  title: string;
  /** Markdown. */
  description: string;
  workspaceId: number | null;
}
