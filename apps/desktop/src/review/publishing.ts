// « Publier » for one session: the text the user writes before anything goes, where the copy stands,
// how its publication goes (the Mac's `CopyPublishing`). What acts on it is in publish.ts.
import type {
  CopyPublicationView,
  CopyPullRequestView,
  PublishChoiceView,
  PublishProgressView,
  PublishTextView,
} from "./types";

/** What the user writes on « Publier » before anything goes, kept while the page is closed. */
export interface PublishDraft extends PublishTextView {
  /** « Brouillon » : the pull request opens as a draft. */
  isDraft: boolean;
  /** The text put there without the user: only what they left as it was is replaced. */
  filled: PublishTextView;
  /** The agent's last text already seen. */
  proposal: PublishTextView | null;
  /** That text went: nothing of it to take back. */
  isProposalSent: boolean;
}

/** `title`: the copy's request, to start from. */
export function newDraft(title = ""): PublishDraft {
  const text = { commit: title, title, body: "" };
  return { ...text, isDraft: false, filled: text, proposal: null, isProposalSent: false };
}

function sameText(a: PublishTextView, b: PublishTextView): boolean {
  return a.commit === b.commit && a.title === b.title && a.body === b.body;
}

/** The agent's text takes the place of what the user did not write. */
export function receive(draft: PublishDraft, proposal: PublishTextView): PublishDraft {
  if (draft.proposal && sameText(draft.proposal, proposal)) return draft;
  const { filled } = draft;
  return {
    ...draft,
    commit: draft.commit === filled.commit ? proposal.commit : draft.commit,
    title: draft.title === filled.title ? proposal.title : draft.title,
    body: draft.body === filled.body ? proposal.body : draft.body,
    filled: proposal,
    proposal,
    isProposalSent: false,
  };
}

/** The user wrote over the agent's text: « Reprendre le texte de l’agent » is offered. */
export function differsFromProposal(draft: PublishDraft): boolean {
  return draft.proposal !== null && !draft.isProposalSent && !sameText(draft, draft.proposal);
}

export function takeProposal(draft: PublishDraft): PublishDraft {
  return draft.proposal ? { ...draft, ...draft.proposal, filled: draft.proposal } : draft;
}

/** What went leaves its field: the next commit is another work's. */
export function sent(draft: PublishDraft, gone: Partial<PublishTextView>): PublishDraft {
  return { ...draft, ...gone, filled: { ...draft.filled, ...gone }, isProposalSent: true };
}

/** « Publier » for one session. */
export interface CopyPublishing {
  /** Null until git has answered. */
  copy: CopyPublicationView | null;
  /** What can go from `copy`, given `pullRequest`. */
  choices: PublishChoiceView[];
  /** Why the last action did nothing, in the core's words. */
  error: string | null;
  /** The branch's pull request, as GitHub last told. */
  pullRequest: CopyPullRequestView | null;
  /** GitHub did not answer: why. */
  gitHubError: string | null;
  /** GitHub was asked once: until then, the branch may already have its pull request. */
  hasAskedGitHub: boolean;
  draft: PublishDraft;
  /** The publication under way, or how the last one ended. */
  progress: PublishProgressView | null;
  /** The session's last activity when a message asking for the text was written; null: none was, or
   * the agent has answered. */
  askedAt: number | null;
  /** The agent answered without the text. */
  hasNoText: boolean;
  /** A publication, a merge or a removal under way. */
  isBusy: boolean;
  /** What became of the copy, once deleted. */
  removed: string | null;
}

export function newPublishing(): CopyPublishing {
  return {
    copy: null,
    choices: [],
    error: null,
    pullRequest: null,
    gitHubError: null,
    hasAskedGitHub: false,
    draft: newDraft(),
    progress: null,
    askedAt: null,
    hasNoText: false,
    isBusy: false,
    removed: null,
  };
}

/** The page keeps the task while something of its is under way: opening its conversation, or its
 * agent at work on the text, would take it off the list. */
export function holdsTask(state: CopyPublishing | undefined): boolean {
  return state !== undefined && (state.askedAt !== null || state.isBusy || state.progress?.running === true);
}

/** What can go is known, and nothing is going. */
export function canPublish(state: CopyPublishing): boolean {
  const isKnown = state.copy !== null && (!state.copy.onGithub || state.hasAskedGitHub);
  return isKnown && !state.copy?.blocked && !state.isBusy && state.progress?.running !== true;
}
