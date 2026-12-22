// What « À relire » holds between two visits (the Mac's `ReviewState`): the task shown, the comments
// not sent yet, each copy's text being written and its publication under way. Out of the page's
// components, so that closing the page loses nothing and stops nothing.
import { useSyncExternalStore } from "react";
import { errorText } from "../api";
import type { SessionView } from "../types";
import { reviewApi } from "./api";
import { newPublishing, type CopyPublishing } from "./publishing";
import type { ReviewCommentView, ReviewLineView, ReviewScope, ReviewSheetView, ReviewSummaryView } from "./types";

/** A line of a diff, found again by its number and its words when the sheet is read again. */
export interface NoteAnchor {
  number: number | null;
  kind: ReviewLineView["kind"];
  code: string;
}

/** What the user noted on a file, or on one of its lines. Kept until it becomes a message. */
export interface ReviewNote {
  id: string;
  /** The file as the sheet names it. */
  file: string;
  /** Null: the whole file. */
  anchor: NoteAnchor | null;
  text: string;
}

/** What a sheet is read for: it is read again when the session goes on. */
export interface ReviewKey {
  sessionId: string;
  scope: ReviewScope;
  lastActivityAt: number;
}

export interface ReviewState {
  /** The task shown; null: the first of the list. */
  selected: string | null;
  /** The part of the work picked; null: a copy's whole work, else the last request's. */
  scope: ReviewScope | null;
  /** The comments not sent yet, by session. */
  notes: Readonly<Record<string, ReviewNote[]>>;
  /** The line of each task in the list, by session. */
  summaries: Readonly<Record<string, ReviewSummaryView>>;
  /** The sheet shown, and what it was read for. */
  sheet: ReviewSheetView | null;
  shown: ReviewKey | null;
  /** Why the sheet could not be read, in the core's words. */
  error: string | null;
  /** « Publier », by session working in a copy. */
  publishing: Readonly<Record<string, CopyPublishing>>;
}

let current: ReviewState = {
  selected: null,
  scope: null,
  notes: {},
  summaries: {},
  sheet: null,
  shown: null,
  error: null,
  publishing: {},
};
const listeners = new Set<() => void>();

export function reviewState(): ReviewState {
  return current;
}

export function updateReview(edit: Partial<ReviewState>): void {
  current = { ...current, ...edit };
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useReviewState(): ReviewState {
  return useSyncExternalStore(subscribe, reviewState);
}

export function changePublishing(sessionId: string, edit: (now: CopyPublishing) => Partial<CopyPublishing>): void {
  const now = current.publishing[sessionId] ?? newPublishing();
  updateReview({ publishing: { ...current.publishing, [sessionId]: { ...now, ...edit(now) } } });
}

export function dropPublishing(sessionId: string): void {
  if (!(sessionId in current.publishing)) return;
  const { [sessionId]: _, ...publishing } = current.publishing;
  updateReview({ publishing });
}

export function setNotes(sessionId: string, notes: ReviewNote[]): void {
  const { [sessionId]: _, ...others } = current.notes;
  updateReview({ notes: notes.length > 0 ? { ...others, [sessionId]: notes } : others });
}

export function comment(note: ReviewNote): ReviewCommentView {
  return { file: note.file, line: note.anchor?.number ?? null, code: note.anchor?.code ?? null, text: note.text };
}

/** The part of the work shown for a session, from the one picked. */
export function scopeOf(session: SessionView, picked: ReviewScope | null): ReviewScope {
  if (!session.inCopy) return picked === "conversation" ? "conversation" : "lastRequest";
  return picked ?? "copy";
}

/** The one read last wins: another task may be chosen meanwhile. */
let sheetReads = 0;

export async function readSheet(key: ReviewKey): Promise<void> {
  sheetReads += 1;
  const read = sheetReads;
  if (current.shown?.sessionId !== key.sessionId) updateReview({ error: null });
  let sheet: ReviewSheetView | null = null;
  let error: string | null = null;
  try {
    sheet = await reviewApi.sheet(key.sessionId, key.scope);
  } catch (reason) {
    error = errorText(reason);
  }
  if (read === sheetReads) updateReview({ shown: key, sheet, error });
}

/** The line of each task, one after the other, until `isStale`. */
export async function readSummaries(sessions: SessionView[], isStale: () => boolean): Promise<void> {
  for (const { sessionId } of sessions) {
    const summary = await reviewApi.summary(sessionId).catch(() => null);
    if (isStale()) return;
    if (summary) updateReview({ summaries: { ...current.summaries, [sessionId]: summary } });
  }
}
