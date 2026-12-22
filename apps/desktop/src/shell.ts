// What a page may ask of the window around it (MainWindow): another page, the chat, a dialog, a
// message at the foot. A page never sends anything to Claude itself: `startTask` and `writeIn`
// only write a draft, that the user reads and sends.
import type { Confirmation } from "./components/Dialog";
import type { Destination } from "./components/Sidebar";
import type { LinearIssueTask, LinearNewIssueSeed } from "./linear/types";
import type { SettingsTab } from "./pages/SettingsPage";
import type { SettingsAnchor } from "./pages/SettingsSearch";
import type { AppState } from "./types";

export interface Shell {
  state: AppState;
  navigate: (destination: Destination) => void;
  openSettings: (tab: SettingsTab, anchor?: SettingsAnchor) => void;
  /** The chat on this conversation. */
  openConversation: (sessionId: string) => void;
  /** The conversation takes a message from here (Mirador runs it): `writeIn` can be offered. */
  canReceiveMessage: (sessionId: string) => boolean;
  /** Adds to the conversation's draft, and shows it. */
  writeIn: (sessionId: string, draft: string) => void;
  /** The chat on a new conversation, this written after what is already in its field. */
  startTask: (task: { workspaceId: number | null; draft?: string; issue?: LinearIssueTask }) => void;
  /** « Nouvelle issue » (Linear), at the right of any page. */
  newIssue: (seed: LinearNewIssueSeed) => void;
  confirm: (confirmation: Confirmation) => void;
  toast: (message: string, tone?: "info" | "error") => void;
  /** A command's error, as the core words it. */
  fail: (error: unknown) => void;
}
