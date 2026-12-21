// What git and GitHub say on « Suivi »: the work not published, the pull requests and those merged
// from here. Kept while another page is open; read only while « Suivi » shows, as on the Mac: git
// every 30 s, GitHub every 5 min.
import { useEffect } from "react";
import { errorText } from "../api";
import { wrapUpApi } from "./api";
import { createStore } from "./hooks";
import type { MergeView, PullRequestsView, PullRequestView, WorkLeftView } from "./types";

const GIT_INTERVAL = 30_000;
const GITHUB_INTERVAL = 300_000;

/** A pull request merged from here: GitHub no longer lists it, its copy is offered to go. */
export interface MergedPullRequest {
  item: PullRequestView;
  /** What became of its copy, once deleted. */
  removed: string | null;
}

interface Unpublished {
  /** Null until git has answered once. */
  work: WorkLeftView[] | null;
  /** Why the last reading failed (no git). */
  workError: string | null;
  /** Null until GitHub has answered once. */
  pullRequests: PullRequestsView | null;
  merged: MergedPullRequest[];
  /** By the page of the pull request: a call under way, why the last one failed. */
  busy: string[];
  errors: Record<string, string>;
}

const store = createStore<Unpublished>({
  work: null,
  workError: null,
  pullRequests: null,
  merged: [],
  busy: [],
  errors: {},
});
const change = (part: Partial<Unpublished>) => store.set({ ...store.get(), ...part });

let readingWork = false;

async function readWork(): Promise<void> {
  if (readingWork) return;
  readingWork = true;
  try {
    change({ work: await wrapUpApi.workLeft(), workError: null });
  } catch (error) {
    change({ workError: errorText(error) });
  } finally {
    readingWork = false;
  }
}

async function readPullRequests(): Promise<void> {
  const read = await wrapUpApi.pullRequests().catch(() => null);
  // Offline for a moment: what was read stays.
  if (!read || (!read.isAvailable && store.get().pullRequests?.isAvailable)) return;
  change({ pullRequests: read });
}

/** A call about a pull request; why it failed shows under it. */
async function callAbout<T>(url: string, call: () => Promise<T>): Promise<{ done: T } | null> {
  if (store.get().busy.includes(url)) return null;
  const { [url]: _before, ...errors } = store.get().errors;
  change({ busy: [...store.get().busy, url], errors });
  try {
    return { done: await call() };
  } catch (error) {
    change({ errors: { ...store.get().errors, [url]: errorText(error) } });
    return null;
  } finally {
    change({ busy: store.get().busy.filter((other) => other !== url) });
  }
}

/** « Fusionner », once confirmed. */
export async function mergePullRequest(item: PullRequestView, merge: MergeView): Promise<void> {
  const answer = await callAbout(item.url, () => wrapUpApi.mergePullRequest(merge));
  await readPullRequests();
  // Still there: its repository waits for something more before it merges it.
  const { pullRequests, merged } = store.get();
  if (answer && pullRequests && !pullRequests.items.some((other) => other.url === item.url)) {
    change({ merged: [...merged, { item, removed: null }] });
  }
}

/** « Supprimer la copie » of a pull request merged from here. */
export async function removeCopy(of: MergedPullRequest): Promise<void> {
  const folder = of.item.copyFolder;
  if (folder === null) return;
  const answer = await callAbout(of.item.url, () => wrapUpApi.removeMergedCopy(folder));
  if (!answer) return;
  const merged = store
    .get()
    .merged.map((other) => (other.item.url === of.item.url ? { ...other, removed: answer.done } : other));
  change({ merged });
}

/** For « Suivi » alone: it reads git and GitHub for as long as it shows. */
export function useUnpublished(): Unpublished {
  useEffect(() => {
    const every = (read: () => Promise<void>, interval: number) => {
      void read();
      // The window closed to the tray keeps its page: nobody looks at it.
      return window.setInterval(() => document.hidden || void read(), interval);
    };
    const timers = [every(readWork, GIT_INTERVAL), every(readPullRequests, GITHUB_INTERVAL)];
    return () => timers.forEach((timer) => window.clearInterval(timer));
  }, []);
  return store.use();
}
