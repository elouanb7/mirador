// The copies of a workspace while its page shows, and what the user does to them (the Mac's
// `CopiesSection`): one action at a time on a copy, then what it changed is read. What a removal would
// lose is asked first; what went wrong is said on the copy's own row.
import { useCallback, useEffect, useRef, useState } from "react";
import { errorText } from "../api";
import { launchApi } from "../chat/launch/api";
import { commandsAgreed } from "../chat/launch/commands";
import type { Shell } from "../shell";
import type { SessionView } from "../types";
import { copiesApi } from "./api";
import type { CopyView } from "./types";

/** Between two reads: an agent commits without telling. */
const READ_INTERVAL = 15_000;
/** While a copy is prepared: its command and what it says. */
const PREPARING_INTERVAL = 1_000;

export interface CopyActions {
  /** In the editor. */
  open: (copy: CopyView) => void;
  integrate: (copy: CopyView) => void;
  /** At once when nothing would be lost nor stopped, else the question. */
  askToRemove: (copy: CopyView) => void;
  /** « Supprimer définitivement ». */
  remove: (copy: CopyView) => void;
  removeWithoutTeardown: (copy: CopyView) => void;
  cancelRemoval: () => void;
  prepareAgain: (copy: CopyView) => void;
  /** What its commands said, in the editor. */
  openLog: (copy: CopyView) => void;
}

export interface Copies {
  copies: CopyView[];
  /** The folder of the copy whose removal waits for a yes. */
  confirming: string | null;
  /** The folders an action is under way on. */
  busy: readonly string[];
  /** Why the last action did nothing, by folder. */
  errors: Readonly<Record<string, string>>;
  /** What the last one did. */
  notice: string | null;
  actions: CopyActions;
}

/** What goes with a copy: the work lost, the commands stopped; empty when nothing does. */
export function removalSentence(copy: CopyView): string {
  return [copy.loss?.sentence, copy.runningSentence].filter(Boolean).join(" ");
}

export function useCopies(shell: Shell, workspaceId: number, sessions: SessionView[]): Copies {
  const [copies, setCopies] = useState<CopyView[]>([]);
  const [confirming, setConfirming] = useState<string | null>(null);
  const [busy, setBusy] = useState<readonly string[]>([]);
  const [errors, setErrors] = useState<Readonly<Record<string, string>>>({});
  const [notice, setNotice] = useState<string | null>(null);
  const running = useRef(new Set<string>());
  const reads = useRef(0);

  const read = useCallback(async () => {
    reads.current += 1;
    const own = reads.current;
    const list = await copiesApi.list(workspaceId).catch(() => null);
    // A later read has started: this one may be from before an action.
    if (list === null || own !== reads.current) return;
    setCopies((shown) => (JSON.stringify(shown) === JSON.stringify(list) ? shown : list));
  }, [workspaceId]);

  // Again when a session changes state: a turn that ends changes what its copy holds.
  const states = sessions.map((session) => `${session.sessionId} ${session.state}`).join();
  const isPreparing = copies.some((copy) => copy.preparation.state === "running");
  useEffect(() => {
    let timer: number | undefined;
    let isCurrent = true;
    const readOn = async () => {
      if (!document.hidden) await read();
      if (isCurrent) timer = window.setTimeout(readOn, isPreparing ? PREPARING_INTERVAL : READ_INTERVAL);
    };
    void readOn();
    return () => {
      isCurrent = false;
      window.clearTimeout(timer);
    };
  }, [read, states, isPreparing]);

  const says = (folder: string, error: string | null) =>
    setErrors(({ [folder]: _solved, ...others }) => (error === null ? others : { ...others, [folder]: error }));

  const run = async ({ folder }: CopyView, action: () => Promise<void>) => {
    if (running.current.has(folder)) return;
    running.current.add(folder);
    setBusy([...running.current]);
    says(folder, null);
    setNotice(null);
    try {
      await action();
    } catch (error) {
      says(folder, errorText(error));
    }
    await read();
    running.current.delete(folder);
    setBusy([...running.current]);
  };

  /** Refused, the question stays, with what would be lost now. */
  const remove = (copy: CopyView, skipTeardown = false) =>
    void run(copy, async () => {
      setNotice(await copiesApi.remove(copy.folder, copy.loss, skipTeardown));
      setConfirming(null);
    });

  return {
    copies,
    confirming,
    busy,
    errors,
    notice,
    actions: {
      open: (copy) => void run(copy, () => copiesApi.open(workspaceId, copy.folder)),
      integrate: (copy) => void run(copy, async () => setNotice(await copiesApi.integrate(copy.folder))),
      askToRemove: (copy) => {
        if (removalSentence(copy) === "") return remove(copy);
        says(copy.folder, null);
        setConfirming(copy.folder);
      },
      remove,
      removeWithoutTeardown: (copy) => remove(copy, true),
      cancelRemoval: () => setConfirming(null),
      prepareAgain: (copy) =>
        void commandsAgreed({ folder: copy.folder }, shell.confirm).then(
          (agreed) => (agreed ? run(copy, () => launchApi.prepareCopyAgain(copy.folder)) : undefined),
          (error: unknown) => says(copy.folder, errorText(error)),
        ),
      openLog: (copy) => void run(copy, () => launchApi.openCopyLog(workspaceId, copy.folder)),
    },
  };
}
