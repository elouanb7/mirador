// The chat's state, as the Mac's `ChatModel.swift` holds it: what is selected, the request just
// launched, the files going with a draft, the list open above the composer. What a message
// becomes, which session a launch became and what can reach Claude Code are the core's
// (chat_tools); this file only keeps what the screen shows.
import type { LinearIssueTask } from "../linear/types";
import type {
  ChatTarget,
  ComposerInfoView,
  ModelOptionView,
  SlashCommandView,
  WorkspaceChoice,
  WorkspaceFileView,
} from "../types";
import type { LaunchedCopy, SessionChoice } from "./launch/types";

/** What the chat shows on its right side. */
export type ChatSelection =
  /** « Nouvelle conversation »: the request opens the editor in the chosen project. */
  | { kind: "new" }
  /** A request just launched from the chat, pre-filled in the editor; no session yet. */
  | { kind: "launched" }
  | { kind: "session"; sessionId: string };

export const NEW_SELECTION: ChatSelection = { kind: "new" };

export function sessionOf(selection: ChatSelection): string | null {
  return selection.kind === "session" ? selection.sessionId : null;
}

export function sameSelection(a: ChatSelection, b: ChatSelection): boolean {
  return a.kind === b.kind && sessionOf(a) === sessionOf(b);
}

/** A request launched from the chat, waiting for its session to appear (the core follows it). */
export interface LaunchedRequest {
  text: string;
  /** null for « Sans workspace ». */
  workspaceId: number | null;
  /** « Portail client », « Sans workspace ». */
  workspaceName: string;
  /** The scratch folder (`~/…`) of « Sans workspace », or the copy it works in. */
  folder: string | null;
  /** The editor the request opened in (« Cursor », « Kiro »). */
  editorName: string;
  /** Milliseconds since 1970. */
  at: number;
  /** The conversations listed at launch: the request's session is a new one. */
  known: string[];
  /** The project's commands prepare the copy it goes to: not gone yet. */
  copy: LaunchedCopy | null;
}

/**
 * A file going with the next message: a project file picked with `@` (`path` relative to the
 * project), or a file dropped, pasted or picked (`path` absolute; the core copies it into the
 * project when it is outside). Sent as `@path` after the text (core, `compose`).
 */
export interface ChatAttachment {
  id: string;
  kind: "mention" | "file" | "image";
  path: string;
  /** What the chip shows: the mention's path, the joined file's name. */
  name: string;
  /** An image's « 1462×682 », when known. */
  sizeLabel?: string | null;
}

let nextAttachment = 0;
export function attachmentId(): string {
  nextAttachment += 1;
  return `a${nextAttachment}`;
}

/** The draft of a new conversation; a session's draft is keyed by its id. */
export const NEW_DRAFT = "new";

/** `projects`: `@` before a project is chosen; the files of the one picked follow. */
export type PopupKind = "files" | "projects" | "commands" | "model" | "effort";

/** « Ultracode », under the efforts. */
export const ULTRACODE = "ultracode";

/** The typed `@…` or `/…` the choice replaces, in UTF-16 units of the draft. */
export interface TokenRange {
  start: number;
  end: number;
}

/** The list open above the composer: what it completes, its rows, the row ↩ chooses. */
export interface ChatPopup {
  kind: PopupKind;
  /** What was typed after the `@` or the `/`. */
  query: string;
  /** Null when the list was opened with its button. */
  token: TokenRange | null;
  files: WorkspaceFileView[];
  commands: SlashCommandView[];
  projects: WorkspaceChoice[];
  /** The models that can be picked here; empty when they are only shown. */
  models: ModelOptionView[];
  /** The same for the efforts. */
  options: string[];
  /** The rows were read for `query` at least once. */
  hasLoaded: boolean;
  selected: number;
}

export function newPopup(kind: PopupKind, query = "", token: TokenRange | null = null): ChatPopup {
  return {
    kind,
    query,
    token,
    files: [],
    commands: [],
    projects: [],
    models: [],
    options: [],
    hasLoaded: false,
    selected: 0,
  };
}

export function rowCount(popup: ChatPopup): number {
  switch (popup.kind) {
    case "files":
      return popup.files.length;
    case "commands":
      return popup.commands.length;
    case "projects":
      return popup.projects.length;
    case "model":
      return popup.models.length;
    default:
      return popup.options.length;
  }
}

/** The models of the list: for a launch in Mirador, those of each key saved as well. */
export function offeredModels(info: ComposerInfoView, launches: boolean): ModelOptionView[] {
  return launches && info.launchModels.length > 0 ? info.launchModels : info.models;
}

/** The same alias twice: the account tells who pays. */
export function sameModel(a: ModelOptionView, b: ModelOptionView | null): boolean {
  return b !== null && a.alias === b.alias && a.account === b.account;
}

/**
 * The model the session will have: the one picked, else the session's, else the one of « Compte par
 * défaut » when that is a key; null when nothing tells.
 */
export function currentModel(info: ComposerInfoView, choice: SessionChoice, launches: boolean): ModelOptionView | null {
  const offered = offeredModels(info, launches);
  if (choice.model !== null)
    return offered.find((m) => m.alias === choice.model && m.account === choice.account) ?? null;
  if (launches) return info.launchDefault;
  return offered.find((m) => m.alias === info.currentModelAlias) ?? null;
}

/** A row ↩ can choose (a command the route cannot carry cannot be). */
export function isChoosable(popup: ChatPopup, index: number): boolean {
  if (index < 0 || index >= rowCount(popup)) return false;
  return popup.kind !== "commands" || popup.commands[index].unavailable === null;
}

/** The next choosable row from `selected`, `delta` rows away, wrapping around. */
export function moved(popup: ChatPopup, delta: number): number {
  const count = rowCount(popup);
  if (count === 0) return 0;
  let index = popup.selected;
  for (let step = 0; step < count; step += 1) {
    index = (index + delta + count) % count;
    if (isChoosable(popup, index)) return index;
  }
  return popup.selected;
}

/** A target as a key, for what is kept by target (the composer's models and efforts). */
export function targetKey(target: ChatTarget): string {
  switch (target.kind) {
    case "session":
      return `s:${target.sessionId}`;
    case "workspace":
      return `w:${target.workspaceId}`;
    case "scratch":
      return "scratch";
  }
}

/** Messages read per conversation: a page at first, one more each time the thread reaches its top. */
export const MESSAGE_PAGE = 60;

/** How many messages to read for the thread to hold one `fromEnd` up: whole pages, and one more above for its context. */
export function pagesHolding(fromEnd: number): number {
  return (Math.floor(fromEnd / MESSAGE_PAGE) + 1) * MESSAGE_PAGE;
}

/** Scroll the thread to a message (a search's, a change's); `serial` tells two requests for the same one apart. */
export interface ScrollRequest {
  messageId: string;
  /** The message is a tool's whose card opens: a change picked in « Modifications ». */
  opensTool: boolean;
  serial: number;
}

/** Go to the user's message above (-1) or below (1); `serial` tells two requests apart. */
export interface PromptStep {
  delta: number;
  serial: number;
}

/** The keys of the conversation shown, as their buttons name them. */
export interface ReadingShortcuts {
  find: string;
  focusView: string;
  previous: string;
  next: string;
}

/** « Images et liens ». */
export const LINKS_WIDTH = 300;

/**
 * The chat's size in the window: about 960 × 640, more in a large window (mostly in height: more
 * of the conversation in view; the reading column stays narrow), less in a small one; with room
 * for « Images et liens » always: the panel slides in and out beside the thread, the chat keeping
 * its size and place (its header does not move).
 */
export function panelSize(width: number, height: number): { width: number; height: number } {
  const base = Math.min(Math.max(960, width * 0.72), 1200);
  return {
    width: Math.max(0, Math.min(width - 32, base + LINKS_WIDTH + 1)),
    height: Math.max(0, Math.min(height - 28, Math.min(Math.max(640, height * 0.86), 1080))),
  };
}

/** The open/closed state of « Images et liens », kept across launches (a display preference). */
const LINKS_PANEL_KEY = "chat.linksPanelOpen";

export function storedLinksPanelOpen(): boolean {
  return storedChoice(LINKS_PANEL_KEY, true);
}

export function storeLinksPanelOpen(open: boolean): void {
  storeChoice(LINKS_PANEL_KEY, open);
}

/** « Vue concentrée », kept across launches too. */
const FOCUS_VIEW_KEY = "chat.focusView";

export function storedFocusView(): boolean {
  return storedChoice(FOCUS_VIEW_KEY, false);
}

export function storeFocusView(on: boolean): void {
  storeChoice(FOCUS_VIEW_KEY, on);
}

function storedChoice(key: string, fallback: boolean): boolean {
  try {
    const value = window.localStorage.getItem(key);
    return value === null ? fallback : value === "true";
  } catch {
    return fallback;
  }
}

function storeChoice(key: string, value: boolean): void {
  try {
    window.localStorage.setItem(key, String(value));
  } catch {
    // Private mode or a full storage: the choice holds until the window closes.
  }
}

/** Opens the chat from elsewhere in the window: on a conversation, or on a new one in a project. */
export type ChatOpenRequest =
  | { kind: "toggle" }
  | { kind: "open" }
  /** `draft`: written after what its field holds, for the user to read and send. */
  | { kind: "conversation"; sessionId: string; draft?: string }
  | { kind: "new"; workspaceId: number | null; draft?: string; issue?: LinearIssueTask };
