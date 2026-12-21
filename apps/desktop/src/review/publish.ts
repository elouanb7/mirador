// What « Publier » reads and calls (the Mac's `PublishModel`). Everything that writes follows a click.
import { api, errorText } from "../api";
import type { SessionView } from "../types";
import { reviewApi } from "./api";
import { canPublish, newDraft, receive, sent } from "./publishing";
import { changePublishing, dropPublishing, reviewState } from "./state";
import type { CopyPublicationView, MergeView, PublishChoiceView } from "./types";

/** Where the session's copy stands. Runs git. */
export async function readPublication(sessionId: string): Promise<void> {
  if (reviewState().publishing[sessionId]?.removed) return;
  let copy: CopyPublicationView | null = null;
  let choices: PublishChoiceView[] = [];
  try {
    copy = await reviewApi.publication(sessionId);
    if (!copy) return dropPublishing(sessionId);
    choices = await reviewApi.choices(copy, reviewState().publishing[sessionId]?.pullRequest ?? null);
  } catch (reason) {
    changePublishing(sessionId, () => ({ error: errorText(reason) }));
    return;
  }
  const { title } = copy;
  changePublishing(sessionId, (now) => ({
    copy,
    choices,
    draft: now.copy === null && now.draft.proposal === null ? newDraft(title) : now.draft,
  }));
}

/** The branch's pull request. Asks GitHub. */
export async function readPullRequest(sessionId: string): Promise<void> {
  const copy = reviewState().publishing[sessionId]?.copy;
  if (!copy?.onGithub) return;
  try {
    const pullRequest = await reviewApi.pullRequest(copy.folder);
    const latest = reviewState().publishing[sessionId]?.copy ?? copy;
    const choices = await reviewApi.choices(latest, pullRequest);
    changePublishing(sessionId, () => ({ pullRequest, choices, gitHubError: null, hasAskedGitHub: true }));
  } catch (reason) {
    // Offline, the last answer stays.
    changePublishing(sessionId, () => ({ gitHubError: errorText(reason), hasAskedGitHub: true }));
  }
}

/** Puts the text the agent wrote, read in the session's sheet, in the fields. */
export function receiveText(session: SessionView): void {
  const { publishing, shown, sheet } = reviewState();
  const { sessionId } = session;
  if (!publishing[sessionId] || shown?.sessionId !== sessionId || !sheet) return;
  const { proposed } = sheet;
  changePublishing(sessionId, (now) => {
    const isOver = session.state !== "running" && session.state !== "waiting";
    const answered = now.askedAt !== null && isOver && shown.lastActivityAt > now.askedAt;
    return {
      draft: proposed ? receive(now.draft, proposed) : now.draft,
      ...(answered ? { askedAt: null, hasNoText: proposed === null } : {}),
    };
  });
}

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** Commits, pushes, opens the pull request: what the choice says, with the text written. On its
 * click. */
export async function publish(choice: PublishChoiceView, sessionId: string): Promise<void> {
  const now = reviewState().publishing[sessionId];
  if (!now?.copy || !canPublish(now)) return;
  const { folder } = now.copy;
  const { draft } = now;
  changePublishing(sessionId, () => ({ error: null, progress: null, isBusy: true, askedAt: null }));
  let isOver = false;
  const work = reviewApi
    .publish(folder, {
      commit: choice.commits ? draft.commit : null,
      push: choice.pushes,
      opensPullRequest: choice.opensPullRequest,
      title: draft.title,
      body: draft.body,
      draft: draft.isDraft,
    })
    .then(() => null, errorText)
    .finally(() => {
      isOver = true;
    });
  // What git and the hooks say, as they say it.
  const watch = async () => {
    while (!isOver) {
      const progress = await reviewApi.progress(folder).catch(() => null);
      if (isOver) return;
      if (progress?.running) changePublishing(sessionId, () => ({ progress }));
      await pause(300);
    }
  };
  void watch();
  const failure = await work;
  const last = await reviewApi.progress(folder).catch(() => null);
  await readPublication(sessionId);
  changePublishing(sessionId, (after) => {
    let text = after.draft;
    if (choice.commits && after.copy?.hasUncommitted === false) text = sent(text, { commit: "" });
    if (choice.opensPullRequest && failure === null) text = sent(text, { title: "", body: "" });
    return {
      draft: text,
      progress: last,
      isBusy: false,
      // Refused before it started: the steps say nothing.
      error: (last?.failure ?? null) === failure ? null : failure,
    };
  });
  if (choice.pushes) await readPullRequest(sessionId);
}

/** « Arrêter » : the command under way stops, what is done stays. */
export function cancelPublish(sessionId: string): void {
  const folder = reviewState().publishing[sessionId]?.copy?.folder;
  if (folder) reviewApi.cancel(folder).catch(() => undefined);
}

/** « Fusionner », once confirmed. */
export async function mergePullRequest(merge: MergeView, sessionId: string): Promise<void> {
  await busy(sessionId, () => reviewApi.merge(merge));
  await readPullRequest(sessionId);
}

/** « Supprimer la copie », once merged. The session Mirador still runs there is stopped first, as the
 * button says. */
export async function removeMergedCopy(session: SessionView): Promise<void> {
  const { sessionId } = session;
  const folder = reviewState().publishing[sessionId]?.copy?.folder;
  if (!folder) return;
  await busy(sessionId, async () => {
    if (session.hosted) await api.stopHosted(sessionId);
    const removed = await reviewApi.removeCopy(folder);
    changePublishing(sessionId, () => ({ removed }));
  });
}

/** A call on the session's copy; why it failed is shown. */
async function busy(sessionId: string, call: () => Promise<void>): Promise<void> {
  if (reviewState().publishing[sessionId]?.isBusy !== false) return;
  changePublishing(sessionId, () => ({ isBusy: true, error: null }));
  let error: string | null = null;
  try {
    await call();
  } catch (reason) {
    error = errorText(reason);
  }
  changePublishing(sessionId, () => ({ isBusy: false, error }));
}
