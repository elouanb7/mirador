// The commands of « À relire » and « Publier » (src-tauri/src/review.rs). What writes (a commit, a
// push, a pull request, a merge, a copy removed) is called after its click only.
import { invoke } from "@tauri-apps/api/core";
import type {
  CopyPublicationView,
  CopyPullRequestView,
  MergeView,
  PublishChoiceView,
  PublishOrder,
  PublishProgressView,
  ReviewCommentView,
  ReviewIssueDraft,
  ReviewScope,
  ReviewSheetView,
  ReviewSummaryView,
} from "./types";

export const reviewApi = {
  sheet: (sessionId: string, scope: ReviewScope) => invoke<ReviewSheetView>("review_sheet", { sessionId, scope }),
  summary: (sessionId: string) => invoke<ReviewSummaryView>("review_summary", { sessionId }),
  /** In its editor, on a line of the new file when given; `text`: its words, to find it again. */
  openFile: (sessionId: string, path: string, position: number | null, text: string | null) =>
    invoke<void>("open_session_file", { sessionId, path, position, text }),

  /** `request`: what the work was about, for a message that goes to a new conversation. */
  commentsMessage: (comments: ReviewCommentView[], request: string | null) =>
    invoke<string>("review_comments_message", { comments, request }),
  /** A Linear key is saved. */
  writesIssues: () => invoke<boolean>("review_writes_issues"),
  issueDraft: (comments: ReviewCommentView[], session: string, request: string | null) =>
    invoke<ReviewIssueDraft>("review_issue_draft", { comments, session, request }),

  /** Null when the session works in no copy. Runs git. */
  publication: (sessionId: string) => invoke<CopyPublicationView | null>("session_publication", { sessionId }),
  /** Asks GitHub. */
  pullRequest: (folder: string) => invoke<CopyPullRequestView | null>("copy_pull_request", { folder }),
  choices: (publication: CopyPublicationView, pullRequest: CopyPullRequestView | null) =>
    invoke<PublishChoiceView[]>("publish_choices", { publication, pullRequest }),
  textRequest: (base: string) => invoke<string>("publish_text_request", { base }),
  /** Lasts as long as the project's hooks; the pull request's page when one was opened. */
  publish: (folder: string, order: PublishOrder) => invoke<string | null>("publish_copy", { folder, order }),
  progress: (folder: string) => invoke<PublishProgressView | null>("publish_progress", { folder }),
  cancel: (folder: string) => invoke<void>("cancel_publish", { folder }),
  merge: (merge: MergeView) => invoke<void>("merge_copy_pull_request", { merge }),
  /** What was done, in a sentence. */
  removeCopy: (folder: string) => invoke<string>("remove_merged_copy", { folder }),
};
