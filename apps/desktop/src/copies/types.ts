// A workspace's isolated copies, as the bridge gives them (ffi/src/isolation.rs): camelCase, words
// already in the interface's language.
import type { CopyPreparation } from "../chat/launch/types";
import type { SessionState } from "../types";

/** What removing a copy would destroy; handed back as it is to confirm. */
export interface CopyLoss {
  files: number;
  commits: number;
  /** « 3 fichiers non commités et 2 commits absents de main seront perdus. » */
  sentence: string;
}

/** The session last active in a copy. */
export interface CopySession {
  sessionId: string;
  title: string;
  state: SessionState;
  stateLabel: string;
}

export interface CopyView {
  /** What the commands take. */
  folder: string;
  /** `~/.mirador/copies/atelier/export-pdf`. */
  folderLabel: string;
  /** The request it was made for. */
  title: string;
  /** The branch checked out in it. */
  branch: string;
  /** The branch it goes back to. */
  base: string;
  /** « 3 fichiers non commités · 2 commits à intégrer ». */
  stateLabel: string;
  /** Why « Intégrer » cannot be used now. */
  cannotIntegrate: string | null;
  /** null: nothing would be lost. */
  loss: CopyLoss | null;
  session: CopySession | null;
  /** Milliseconds. */
  createdAt: number;
  /** « Ports 41020 à 41029 ». */
  portsLabel: string | null;
  preparation: CopyPreparation;
  /** Why its cleanup failed the last time: « Supprimer sans le script de fin » is then offered. */
  teardownFailed: string | null;
  /** « pnpm dev s’arrêtera avec son terminal. »; null when nothing runs there. */
  runningSentence: string | null;
}
