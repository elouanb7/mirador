// « Nouvelle issue », open or not, and what was left unfinished in it (the Mac's `WindowState.write`,
// `keepDraft`, `finishIssue`). Kept while Mirador runs, never written on the disk.
import { useCallback, useRef, useState } from "react";
import type { LinearNewIssueSeed } from "./types";

type Words = Pick<LinearNewIssueSeed, "title" | "description">;

export interface OpenNewIssue {
  id: number;
  seed: LinearNewIssueSeed;
  /** From the Linear page: its words are found again after « Fermer ». */
  isDraft: boolean;
}

const isEmpty = (words: Words) => words.title === "" && words.description === "";

export interface NewIssue {
  open: OpenNewIssue | null;
  /**
   * With nothing in it (the Linear page): what was left unfinished comes back, and one already open
   * stays. With words (« Suivi », « À relire », an alert): those.
   */
  write: (seed: LinearNewIssueSeed) => void;
  /** The words as they are typed. */
  keep: (issue: OpenNewIssue, words: Words) => void;
  close: () => void;
  /** Created: nothing is left to find again. */
  finish: (issue: OpenNewIssue) => void;
}

export function useNewIssue(): NewIssue {
  const [open, setOpen] = useState<OpenNewIssue | null>(null);
  const draft = useRef<Words | null>(null);
  const last = useRef(0);

  const write = useCallback((seed: LinearNewIssueSeed) => {
    last.current += 1;
    const id = last.current;
    const isDraft = isEmpty(seed) && seed.workspaceId === null;
    const next = { id, seed: isDraft ? { ...seed, ...draft.current } : seed, isDraft };
    setOpen((now) => (isDraft && now !== null ? now : next));
  }, []);
  const keep = useCallback((issue: OpenNewIssue, words: Words) => {
    if (issue.isDraft) draft.current = isEmpty(words) ? null : words;
  }, []);
  const close = useCallback(() => setOpen(null), []);
  const finish = useCallback((issue: OpenNewIssue) => {
    if (issue.isDraft) draft.current = null;
    // Another one may have been opened while Linear answered.
    setOpen((now) => (now?.id === issue.id ? null : now));
  }, []);

  return { open, write, keep, close, finish };
}
