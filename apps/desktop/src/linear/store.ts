// What the interface knows of Linear, kept while Mirador runs (the Mac's `LinearState`): the core's
// last page, the filters and the layout (also kept between launches), the workspaces picked, the
// issue whose detail is open. Every view reads it here; the sidebar has it read again at each new
// state (hooks.ts).
import { useSyncExternalStore } from "react";
import { errorText } from "../api";
import { linearApi } from "./api";
import type {
  LinearColumnOption,
  LinearFacetKind,
  LinearIssueChoices,
  LinearIssueDetail,
  LinearIssueView,
  LinearPageView,
  LinearShown,
  LinearSort,
} from "./types";

export type LinearLayout = "board" | "list";

export interface LinearStore {
  /** null until the core has answered. */
  page: LinearPageView | null;
  shown: LinearShown;
  layout: LinearLayout;
  /** Issue id → the workspace the user chose for it, over the core's route. */
  picks: Readonly<Record<string, number>>;
  /** The issue whose detail is open, last; those it was opened from, before. */
  opened: readonly string[];
  /** The details read: shown at once when opened again, then read again. */
  details: Readonly<Record<string, LinearIssueDetail>>;
  detailErrors: Readonly<Record<string, string>>;
  choices: Readonly<Record<string, LinearIssueChoices>>;
}

// MARK: - Kept between launches

const SHOWN_KEY = "mirador.linear.shown";
const LAYOUT_KEY = "mirador.linear.layout";
const SORTS: readonly LinearSort[] = ["updated", "priority", "dueDate", "team"];

const EVERYTHING: LinearShown = {
  organizations: [],
  teams: [],
  projects: [],
  labels: [],
  assignees: [],
  sort: "updated",
  search: "",
  hiddenColumns: [],
};

function readShown(): LinearShown {
  try {
    const kept = JSON.parse(localStorage.getItem(SHOWN_KEY) ?? "{}") as Record<string, unknown>;
    const ids = (value: unknown) =>
      Array.isArray(value) ? value.filter((id): id is string => typeof id === "string") : [];
    return {
      organizations: ids(kept.organizations),
      teams: ids(kept.teams),
      projects: ids(kept.projects),
      labels: ids(kept.labels),
      assignees: ids(kept.assignees),
      sort: SORTS.find((sort) => sort === kept.sort) ?? "updated",
      search: "",
      hiddenColumns: ids(kept.hiddenColumns),
    };
  } catch {
    return EVERYTHING;
  }
}

/** A preference only: nothing is lost when the storage refuses it. */
function keep(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // The page keeps it until Mirador quits.
  }
}

function readLayout(): LinearLayout {
  try {
    return localStorage.getItem(LAYOUT_KEY) === "list" ? "list" : "board";
  } catch {
    return "board";
  }
}

// MARK: - The store

let store: LinearStore = {
  page: null,
  shown: readShown(),
  layout: readLayout(),
  picks: {},
  opened: [],
  details: {},
  detailErrors: {},
  choices: {},
};
const listeners = new Set<() => void>();

function set(change: Partial<LinearStore>): void {
  store = { ...store, ...change };
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** `select` returns what is in the store as it is: a value it makes would draw again each time. */
export function useLinear<T>(select: (store: LinearStore) => T): T {
  return useSyncExternalStore(subscribe, () => select(store));
}

/** `next`, with the parts of `last` that did not change: the cards they belong to are not drawn again. */
function sharing<T>(last: unknown, next: T): T {
  if (Object.is(last, next)) return next;
  if (typeof last !== "object" || last === null || typeof next !== "object" || next === null) return next;
  if (Array.isArray(last) !== Array.isArray(next)) return next;
  const [before, after] = [last as Record<string, unknown>, next as Record<string, unknown>];
  const names = Object.keys(after);
  let same = names.length === Object.keys(before).length;
  for (const name of names) {
    after[name] = sharing(before[name], after[name]);
    same &&= name in before && Object.is(before[name], after[name]);
  }
  return same ? (last as T) : next;
}

// MARK: - Reading

let reading: Promise<void> | null = null;
let readAgain = false;

/**
 * Reads what the core has, without the network. Asked again meanwhile (the states come in bursts,
 * a filter is ticked): once more at the end, with what is wanted then.
 */
export function reloadLinear(): Promise<void> {
  if (reading) {
    readAgain = true;
    return reading;
  }
  reading = (async () => {
    do {
      readAgain = false;
      try {
        const { shown } = store;
        const page = await linearApi.page(shown);
        if (shown === store.shown) set({ page: sharing(store.page, page) });
        await readChoices();
      } catch {
        // The core did not start, or its database is busy: the next state asks again.
      }
    } while (readAgain);
    reading = null;
  })();
  return reading;
}

/** The menus of the issues opened, from the core's last reading. */
async function readChoices(): Promise<void> {
  for (const id of store.opened) {
    const choices = await linearApi.choices(id).catch(() => null);
    if (choices) set({ choices: { ...store.choices, [id]: sharing(store.choices[id], choices) } });
  }
}

const detailReadings = new Map<string, number>();

/** Reads an issue in full, in Linear; what was read before stays when it fails. */
export async function readDetail(id: string): Promise<void> {
  const reading = (detailReadings.get(id) ?? 0) + 1;
  detailReadings.set(id, reading);
  const isLast = () => detailReadings.get(id) === reading;
  void readChoices();
  try {
    const detail = await linearApi.detail(id);
    if (!isLast()) return;
    const { [id]: _solved, ...detailErrors } = store.detailErrors;
    set({ details: { ...store.details, [id]: sharing(store.details[id], detail) }, detailErrors });
    void readChoices();
  } catch (error) {
    if (isLast()) set({ detailErrors: { ...store.detailErrors, [id]: errorText(error) } });
  }
}

// MARK: - What the page shows

export function show(change: Partial<LinearShown>): void {
  const shown = { ...store.shown, ...change };
  set({ shown });
  // A search does not outlive the app.
  keep(SHOWN_KEY, JSON.stringify({ ...shown, search: undefined }));
  void reloadLinear();
}

const LISTS = {
  organization: "organizations",
  team: "teams",
  project: "projects",
  label: "labels",
  assignee: "assignees",
} as const satisfies Record<LinearFacetKind, keyof LinearShown>;

/** Ticks or unticks an option of a filter. */
export function toggleOption(kind: LinearFacetKind, id: string): void {
  show({ [LISTS[kind]]: toggled(store.shown[LISTS[kind]], id) });
}

export function clearFacet(kind: LinearFacetKind): void {
  show({ [LISTS[kind]]: [] });
}

/** The order, the search and the columns stay. */
export function clearFilters(): void {
  show({ organizations: [], teams: [], projects: [], labels: [], assignees: [] });
}

export function toggleColumn(key: string): void {
  show({ hiddenColumns: toggled(store.shown.hiddenColumns, key) });
}

function toggled(ids: string[], id: string): string[] {
  return ids.includes(id) ? ids.filter((other) => other !== id) : [...ids, id];
}

export function setLayout(layout: LinearLayout): void {
  set({ layout });
  keep(LAYOUT_KEY, layout);
}

export function pickWorkspace(issueId: string, workspaceId: number): void {
  set({ picks: { ...store.picks, [issueId]: workspaceId } });
}

// MARK: - The issue in full

/** From the detail of its parent or of a sub-issue, « Issue précédente » returns there. */
export function openIssue(id: string): void {
  const last = store.opened.at(-1);
  const from = last === undefined ? undefined : store.details[last];
  const within = from?.parent?.id === id || from?.children.some((child) => child.id === id);
  if (last !== id) set({ opened: within ? [...store.opened, id] : [id] });
  void readDetail(id);
}

export function openPreviousIssue(): void {
  if (store.opened.length > 1) set({ opened: store.opened.slice(0, -1) });
}

export function closeIssue(): void {
  if (store.opened.length > 0) set({ opened: [], choices: {} });
}

// MARK: - Changing an issue

/**
 * The core shows the change at once, tells Linear, and puts the issue back when it refuses: the
 * error, to show. The board and the open detail are read again either way.
 */
async function change(id: string, call: Promise<void>): Promise<void> {
  try {
    await call;
  } finally {
    void reloadLinear();
    if (store.opened.includes(id)) void readDetail(id);
  }
}

export const moveIssue = (id: string, column: string) => change(id, linearApi.move(id, column));
export const setPriority = (id: string, priority: string) => change(id, linearApi.setPriority(id, priority));
export const assignIssue = (id: string, assignee: string) => change(id, linearApi.assign(id, assignee));

// MARK: - Finding

/** The workspace the user chose for an issue; once launched, it is where its session is. */
export function pickedOf(issue: LinearIssueView, picks = store.picks): number | undefined {
  return issue.canLaunch ? picks[issue.id] : undefined;
}

export function issueOf(page: LinearPageView | null, id: string): LinearIssueView | undefined {
  if (!page) return undefined;
  for (const column of page.board.columns) {
    const found = column.issues.find((issue) => issue.id === id);
    if (found) return found;
  }
  return undefined;
}

/** The states `issue` can go to, in the board's order: those of the columns not shown too. */
export function movesOf(options: LinearColumnOption[], issue: LinearIssueView): LinearColumnOption[] {
  return options.filter((option) => option.key !== issue.column && issue.columns.includes(option.key));
}
