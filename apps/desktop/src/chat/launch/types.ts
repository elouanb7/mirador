// A new task's own data, as the bridge gives it (ffi/src/{chat_tools,isolation}.rs): camelCase,
// words already in the interface's language.
import type { LinearIssueTask } from "../../linear/types";
import type { PermissionMode } from "../../types";
import type { ChatAttachment } from "../model";

/** Where « Lancer » starts a new conversation: Mirador, or an editor. */
export type LaunchPlace = "mirador" | "editor";

/** A line of « Autorisations ». */
export interface PermissionModeOption {
  /** null: Claude Code's own setting, the first line. */
  mode: PermissionMode | null;
  label: string;
  detail: string;
  /** Why it cannot be picked. */
  unavailable: string | null;
}

/** What was picked for the session; null: left as Claude Code has it. */
export interface SessionChoice {
  /** `opus`. */
  model: string | null;
  /** `xhigh`. */
  effort: string | null;
  ultracode: boolean | null;
  /** Who pays: a provider's account (`deepseek`) or `subscription`; null: « Compte par défaut ». */
  account: string | null;
  permissionMode: PermissionMode | null;
}

export const UNCHANGED: SessionChoice = {
  model: null,
  effort: null,
  ultracode: null,
  account: null,
  permissionMode: null,
};

/** A repository of the project, where a copy can be made. */
export interface CopySource {
  repository: string;
  /** Its folder's name. */
  name: string;
  /** The branch checked out; null when it is on none. */
  branch: string | null;
  branches: string[];
  /** « 3 fichiers non commités du projet ne seront pas dans la copie. » */
  leftBehind: string | null;
}

export interface CopyChoice {
  repository: string;
  base: string | null;
}

/** What a repository's settings ask of its copies. */
export interface CopySettings {
  /** « Préparée par pnpm install ». */
  summary: string;
  detail: string;
  error: string | null;
  hasProjectFile: boolean;
  hasPersonalFile: boolean;
}

/** The commands a file of the repository asks its copies to run; handed back to confirm them. */
export interface CopyCommands {
  repository: string;
  sentence: string;
  setup: string[];
  teardown: string[];
}

export interface CopyTask {
  text: string;
  mentions: string[];
  attachments: string[];
  issueId: string | null;
}

export type CopyPlace = { kind: "mirador" } | { kind: "editor"; editorId: string | null };

/** A copy made for a task, being prepared; handed back to launch in it. */
export interface CopyForTask {
  folder: string;
  /** `~/…`, as the conversations name theirs. */
  folderLabel: string;
  request: string;
  /** The project's commands run before the request goes: worth showing while they do. */
  runsCommands: boolean;
}

export interface CopyLaunch {
  folder: string;
  folderLabel: string;
  request: string;
  editorName: string;
}

export interface CopyPreparation {
  state: "ready" | "running" | "runningElsewhere" | "failed" | "stopped";
  /** « Préparation : pnpm install »; empty when ready. */
  sentence: string;
  /** What the command running said last. */
  lastLine: string;
  /** Its log, when there is one. */
  log: string | null;
}

/** Whether Claude Code can read a Linear issue itself, and the command that adds what it lacks. */
export interface LinearAgentTools {
  installed: boolean;
  label: string;
  command: string;
}

/** Where a new conversation works: in the project, or in a copy of its own. */
export interface FolderChoice {
  isolated: boolean;
  /** Picked by hand; null: the first repository, on its current branch. */
  repository: string | null;
  base: string | null;
}

/** What the user picked for a task, besides its words and its project. */
export interface TaskPicks {
  place: LaunchPlace;
  /** Picked in « Lancer »'s menu; null: the project's editor. */
  editorId: string | null;
  choice: SessionChoice;
  /** null: what the project does by default. */
  folder: FolderChoice | null;
  issue: LinearIssueTask | null;
}

/** A new conversation as it was written, given back to the field when it did not go. */
export interface TaskDraft {
  text: string;
  attachments: ChatAttachment[];
  /** null: « Sans workspace ». */
  workspaceId: number | null;
  picks: TaskPicks;
}

/**
 * A request launched in a copy whose project runs commands first: it waits in the chat while they
 * run, then goes to its session or its editor.
 */
export interface LaunchedCopy {
  made: CopyForTask;
  workspaceId: number;
  draft: TaskDraft;
  /** What the session starts with. */
  choice: SessionChoice;
  preparation: CopyPreparation | null;
  /** Why the request did not go: the preparation failed or stopped, or the launch after it. */
  failure: string | null;
  /** A button's action is under way. */
  busy: boolean;
}
