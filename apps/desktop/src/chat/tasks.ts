// How « Agents et tâches » reads the core (src-tauri/src/session_tasks.rs): the count of what is at
// work from its memory as it announces a change, the list and one item's content from files, one
// read at a time, every 3 s and only while they are on screen. What did not change between two reads
// keeps the same object, so that nothing of it is drawn again.
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorText } from "../api";
import type { AppState, TasksAtWorkView } from "../types";

/** Between two reads of what is on screen. */
const READ_INTERVAL = 3000;

type Fields = Record<string, unknown>;

function isFields(value: unknown): value is Fields {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** `next`, with what it has in common with `previous` being `previous`'s own objects. */
export function sharing<T>(previous: unknown, next: T): T {
  if (Object.is(previous, next)) return next;
  if (Array.isArray(previous) && Array.isArray(next)) {
    // Messages and tasks move in their list as others come: found by their id.
    const byId = new Map<unknown, unknown>(previous.map((item, index) => [isFields(item) ? item.id : index, item]));
    const shared = next.map((item: unknown, index) => sharing(byId.get(isFields(item) ? item.id : index), item));
    const isSame = shared.length === previous.length && shared.every((item, index) => Object.is(item, previous[index]));
    return (isSame ? previous : shared) as T;
  }
  if (isFields(previous) && isFields(next)) {
    const keys = Object.keys(next);
    const shared: Fields = {};
    for (const key of keys) shared[key] = sharing(previous[key], next[key]);
    const isSame =
      keys.length === Object.keys(previous).length && keys.every((key) => Object.is(shared[key], previous[key]));
    return (isSame ? previous : shared) as T;
  }
  return next;
}

let lastRead: Promise<unknown> = Promise.resolve();

/** One read of a session's files at a time: the next one waits. */
function inTurn<T>(read: () => Promise<T>): Promise<T> {
  const next = lastRead.then(read);
  lastRead = next.catch(() => undefined);
  return next;
}

export interface Reading<T> {
  /** The last answer; null until the first one. */
  value: T | null;
  /** Why there is none, in the core's words. */
  error: string | null;
}

const NOTHING_READ = { value: null, error: null };

/**
 * What `read` answers, read again every 3 s while `active`, the page is visible and `goesOn` says so
 * (then once more). Another `key` forgets the answer, and one that comes late; another `nudge` reads
 * again at once and keeps it.
 */
export function useReading<T>(options: {
  key: string;
  active: boolean;
  nudge?: string;
  read: () => Promise<T>;
  goesOn: (value: T) => boolean;
}): Reading<T> {
  const { key, active, nudge } = options;
  const [held, setHeld] = useState<{ key: string } & Reading<T>>({ key, ...NOTHING_READ });
  const latest = useRef(options);
  latest.current = options;
  /** What was still going on when last read: its end is read twice, its last words may come after. */
  const goingOn = useRef<string | null>(null);

  useEffect(() => {
    if (!active) return undefined;
    let alive = true;
    let isReading = false;
    let timer = 0;
    const read = async () => {
      window.clearTimeout(timer);
      if (isReading || document.hidden) return;
      isReading = true;
      let again = true;
      try {
        const value = await inTurn(() => (alive ? latest.current.read() : Promise.reject(new Error("left"))));
        if (!alive) return;
        const goesOn = latest.current.goesOn(value);
        again = goesOn || goingOn.current === key;
        goingOn.current = goesOn ? key : null;
        setHeld((previous) =>
          sharing(previous, { key, value: sharing(previous.key === key ? previous.value : null, value), error: null }),
        );
      } catch (error) {
        if (!alive) return;
        // What was read stays: the next read may work.
        setHeld((previous) =>
          previous.key === key && previous.value !== null
            ? previous
            : sharing(previous, { key, value: null, error: errorText(error) }),
        );
      }
      isReading = false;
      if (again) timer = window.setTimeout(() => void read(), READ_INTERVAL);
    };
    const onVisible = () => void read();
    void read();
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      alive = false;
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [key, active, nudge]);

  return held.key === key ? held : NOTHING_READ;
}

/** What each live session has at work, asked again as the core announces a change (`state`). */
export function useTasksAtWork(state: AppState, open: boolean): Record<string, TasksAtWorkView> {
  const [atWork, setAtWork] = useState<Record<string, TasksAtWorkView>>({});
  useEffect(() => {
    if (!open) return undefined;
    let alive = true;
    api
      .tasksAtWork()
      .then((next) => {
        if (alive) setAtWork((previous) => sharing(previous, next));
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [state, open]);
  return atWork;
}

/**
 * The session has an agent or a task, at work or ended: once known, it stays so. Its files are read
 * for it when the conversation opens, then as Claude's turn starts and ends (`turn`).
 */
export function useHasTasks(sessionId: string | null, open: boolean, isAtWork: boolean, turn: string): boolean {
  const [known, setKnown] = useState<ReadonlySet<string>>(() => new Set());
  const add = useCallback((id: string) => setKnown((ids) => (ids.has(id) ? ids : new Set(ids).add(id))), []);
  const isKnown = sessionId !== null && known.has(sessionId);
  useEffect(() => {
    if (!open || sessionId === null || isKnown) return;
    if (isAtWork) {
      add(sessionId);
      return;
    }
    inTurn(() => api.tasks(sessionId))
      .then((tasks) => {
        if (tasks.items.length > 0) add(sessionId);
      })
      .catch(() => undefined);
  }, [open, sessionId, isKnown, isAtWork, turn, add]);
  return isKnown || isAtWork;
}
