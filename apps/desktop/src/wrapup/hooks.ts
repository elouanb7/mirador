// What the window shows of « Suivi », of the queue of tasks and of the alerts outside its page: the
// core's lists, read again with every new state as on the Mac, once however many components show
// them.
import { useEffect, useSyncExternalStore } from "react";
import { t } from "../i18n";
import type { Shell } from "../shell";
import type { AppState } from "../types";
import { wrapUpApi } from "./api";
import type { AlertView, QueuedTaskView, TaskProposalView, ValidationGroupView } from "./types";

/** A value several components show, kept while none of them does. */
export function createStore<T>(initial: T) {
  let value = initial;
  const listeners = new Set<() => void>();
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => void listeners.delete(listener);
  };
  return {
    get: () => value,
    /** The same content changes nothing: no new render. */
    set: (next: T) => {
      if (JSON.stringify(next) === JSON.stringify(value)) return;
      value = next;
      for (const listener of listeners) listener();
    },
    use: () => useSyncExternalStore(subscribe, () => value),
  };
}

/** A list of the core's that changes with its state. */
function listOf<T>(read: () => Promise<T>, empty: T) {
  const store = createStore(empty);
  let seen: AppState | null = null;
  let asked = 0;
  let shown = 0;
  /** What could not be read stays as it was; an answer older than the one shown is left. */
  const reload = async () => {
    const turn = ++asked;
    const next = await read().catch(() => undefined);
    if (next === undefined || turn < shown) return;
    shown = turn;
    store.set(next);
  };
  const use = (state: AppState): T => {
    useEffect(() => {
      if (seen === state || state.startError) return;
      seen = state;
      void reload();
    }, [state]);
    return store.use();
  };
  return { use, reload };
}

const validations = listOf<ValidationGroupView[]>(wrapUpApi.validations, []);
const queue = listOf<QueuedTaskView[]>(wrapUpApi.queuedTasks, []);
const proposals = listOf<TaskProposalView[]>(wrapUpApi.proposedTasks, []);
const alerts = listOf<AlertView[]>(wrapUpApi.alerts, []);
const writesIssues = listOf<boolean>(wrapUpApi.writesIssues, false);

/** « À valider » of every project, the file last written first. */
export const useValidations = validations.use;

/** The « À valider » items not ticked yet, next to « Suivi » in the sidebar. */
export function useValidationCount(state: AppState): number {
  return validations.use(state).reduce((sum, group) => sum + group.leftCount, 0);
}

/** Ticks or unticks an item, and shows it at once. */
export async function setValidated(group: ValidationGroupView, text: string, validated: boolean): Promise<void> {
  await wrapUpApi.setValidated(group.folder, text, validated);
  await validations.reload();
}

/** Every workspace's queue, each in order. */
export const useQueuedTasks = queue.use;

/** After a click in the queue: what it changed, without waiting for the next state. */
export const reloadQueue = async () => {
  await Promise.all([queue.reload(), proposals.reload()]);
};

/** The next task of each workspace whose session just finished. */
export const useTaskProposals = proposals.use;

/** What stands out now, without what was dismissed. */
export const useAlerts = alerts.use;

/** « Ignorer » : this alert no longer shows, even if it goes on. */
export async function dismissAlert(alert: AlertView): Promise<void> {
  await wrapUpApi.dismissAlert(alert);
  await alerts.reload();
}

/** A Linear key is saved: « Créer une issue » shows. */
export const useWritesIssues = writesIssues.use;

const launching = createStore<number[]>([]);

/** The tasks being launched, by id. */
export const useLaunchingTasks = launching.use;

/**
 * « Lancer » on a queued task: its conversation shows when Mirador runs the session; else the
 * editor opened with the task filled in, and a line says so.
 */
export async function launchTask(shell: Shell, task: QueuedTaskView): Promise<void> {
  if (launching.get().includes(task.id)) return;
  launching.set([...launching.get(), task.id]);
  try {
    const session = await wrapUpApi.launchQueuedTask(task.id);
    if (session !== null) {
      shell.openConversation(session);
    } else {
      const workspace = shell.state.workspaces.find((w) => w.id === task.workspaceId);
      shell.toast(t("Tâche ouverte dans {0}, prête à être envoyée.", workspace?.launchEditorName ?? t("l’éditeur")));
    }
  } catch (error) {
    shell.fail(error);
  } finally {
    launching.set(launching.get().filter((id) => id !== task.id));
    await reloadQueue();
  }
}
