// The data of « À relire » and « Publier », as the bridge gives it (ffi/src/review_sheet.rs,
// publish.rs): camelCase, words already in the interface's language.
import type { DiffLineView } from "../types";

/** How much of a conversation a review covers; `copy`: the files as git has them in its isolated copy. */
export type ReviewScope = "lastRequest" | "conversation" | "copy";
/** `unknown`: nothing in the conversation proves it passed or failed. */
export type CheckResult = "passed" | "failed" | "unknown";

/** A line of a file's changes. */
export interface ReviewLineView extends DiffLineView {
  /** Where it is in the new file, a removed line included: the editor opens there. */
  position: number | null;
}

/** What a finished task hands over for review. */
export interface ReviewSheetView {
  /** The last request, with what the user added while the agent worked. */
  request: string | null;
  /** The request that started the conversation, when it is another one. */
  firstRequest: string | null;
  /** The agent's last message (Markdown). */
  report: string | null;
  /** Its closing lines, when it wrote them. */
  done: string | null;
  toCheck: string | null;
  next: string | null;
  /** What failed first, then what nothing proves, then what passed. */
  checks: ReviewCheckView[];
  /** Runs made out of date by later ones. */
  olderChecks: ReviewCheckView[];
  /** « 12 fichiers modifiés ». */
  filesLabel: string;
  files: ReviewFileView[];
  added: number;
  removed: number;
  /** What the sheet does not show, in sentences. */
  notes: string[];
  /** The text the agent proposed to publish the work, once asked. */
  proposed: PublishTextView | null;
  /** « Cursor », where the files open; empty when they cannot. */
  editor: string;
}

export interface ReviewCheckView {
  /** « Tests », « Compilation », « Analyse du code ». */
  kindLabel: string;
  /** `cargo test --workspace`. */
  command: string;
  /** Where it ran, when not in the session's folder. */
  folder: string | null;
  result: CheckResult;
  /** « Réussi », « Échec », « Résultat inconnu ». */
  resultLabel: string;
  /** The line of its output that shows the result. */
  proof: string | null;
  /** « 2 fichiers modifiés depuis », « Aucun test exécuté »… */
  notes: string[];
  /** « 17:52 »; empty when unknown. */
  time: string;
}

export interface ReviewFileView {
  /** Relative to the session's folder, else `~/…`. */
  name: string;
  path: string;
  /** « Créé », « Modifié 3 fois », « Supprimé ». */
  label: string;
  added: number;
  removed: number;
  lines: ReviewLineView[];
  /** The conversation does not hold the lines of one of its changes. */
  partial: boolean;
  /** False once it was deleted, or with its copy: it no longer opens. */
  isThere: boolean;
}

/** A task's review in a line, for the list. */
export interface ReviewSummaryView {
  filesLabel: string;
  added: number;
  removed: number;
  /** The worst result among its checks; null when it ran none. */
  checks: CheckResult | null;
  checksLabel: string | null;
}

/** What the user noted on a file, or on one of its lines, as the core puts it in a message. */
export interface ReviewCommentView {
  file: string;
  line: number | null;
  code: string | null;
  text: string;
}

/** An issue proposed from the comments. */
export interface ReviewIssueDraft {
  title: string;
  /** Markdown. */
  description: string;
}

/** Where a session's copy stands on its way to GitHub. */
export interface CopyPublicationView {
  folder: string;
  /** Empty when the copy is on no branch. */
  branch: string;
  base: string;
  /** The commit checked out. */
  head: string;
  /** « 3 fichiers non commités · 2 commits à pousser ». */
  stateLabel: string;
  hasUncommitted: boolean;
  /** Commits of its own, pushed or not. */
  hasCommits: boolean;
  hasUnpushed: boolean;
  canPush: boolean;
  onGithub: boolean;
  /** Why nothing can go now (Claude works there, no branch). */
  blocked: string | null;
  /** What the user should know before it goes, in sentences. */
  warnings: string[];
  /** The request's first line, to start from. */
  title: string;
}

/** The pull request of a copy's branch. */
export interface CopyPullRequestView {
  number: number;
  title: string;
  url: string;
  head: string;
  stage: "open" | "merged" | "closed";
  /** « Vérifications en cours », « Fusionnée ». */
  stateLabel: string;
  isBlocked: boolean;
  /** « Fusionner », when nothing known holds it back. */
  merge: MergeView | null;
}

/** What « Fusionner » asks GitHub, as it was shown: handed back as it is. */
export interface MergeView {
  repository: string;
  number: number;
  head: string;
  method: "merge" | "squash" | "rebase";
  /** The question before it goes. */
  question: string;
  detail: string;
}

/** What one button of « Publier » does. */
export interface PublishChoiceView {
  /** « Commiter, pousser et ouvrir la pull request ». */
  label: string;
  commits: boolean;
  pushes: boolean;
  opensPullRequest: boolean;
}

/** The commit's message and the pull request's text. */
export interface PublishTextView {
  commit: string;
  title: string;
  body: string;
}

/** What one click asks; `commit` null: no commit. */
export interface PublishOrder {
  commit: string | null;
  push: boolean;
  opensPullRequest: boolean;
  title: string;
  body: string;
  draft: boolean;
}

export type PublishStepState = "waiting" | "running" | "done" | "failed";

/** A publication under way, or how the last one ended. */
export interface PublishProgressView {
  /** « Commit », « Push », « Pull request ». */
  steps: Array<{ label: string; state: PublishStepState }>;
  /** What git, the project's hooks and `gh` said. */
  output: string[];
  running: boolean;
  failure: string | null;
}
