// What stands for the Tauri shell on the bench (scripts/bench): each command goes to the bench's
// server (src-tauri/src/bench.rs, the real core on invented data), each of its events comes back
// here. What would touch a window, the updates or the system is answered by the page.
//
//   ?window=float    the floating window instead of the main one
//   ?os=windows      the platform drawn (linux by default)
//   ?scheme=light    the theme of the moment (dark by default), whatever the settings say
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { AppState, UpdateStatus } from "../types";
import { STATE_EVENT } from "../state";

type Answer = (args: Record<string, unknown>) => unknown;

declare global {
  interface Window {
    /** Answers a scene puts in place of the server's (what would need Linear or GitHub). */
    benchAnswers: Record<string, unknown>;
    /** What the page would have asked of the system, in order: `["open_link", {...}]`. */
    benchCalls: Array<[string, unknown]>;
  }
}

const HEADERS = { "x-mirador-bench": "1", "content-type": "application/json" };

const NO_UPDATE: UpdateStatus = {
  current: "0.3.2",
  checking: false,
  downloading: null,
  ready: null,
  notesUrl: null,
  installing: false,
  upToDate: false,
  error: null,
};

/** The commands the server leaves out: noted, and nothing happens. */
const LOCAL: Record<string, Answer> = {
  open_in_editor: () => null,
  reveal_folder: () => null,
  open_session: () => null,
  // An editor would open.
  launch: () => null,
  launch_without_workspace: () => null,
  launch_in_copy: ({ made }) => ({ ...(made as object), editorName: "Cursor" }),
  resume_hosted_in_editor: () => null,
  open_copy: () => null,
  open_copy_settings: () => null,
  open_copy_log: () => null,
  open_session_file: () => null,
  show_main: () => null,
  hide_float: () => null,
  fit_float: () => null,
  refresh: () => null,
  open_link: () => null,
  uninstall: () => null,
  clear_chat_images: () => null,
  clear_webview_cache: () => null,
  storage_report: () => ({ items: [], totalLabel: "0 o" }),
  update_status: () => NO_UPDATE,
  check_for_update: () => null,
  install_update: () => null,
  // They would start the tools of this computer.
  check_tool_updates: () => null,
  update_tool: () => null,
  quit: () => null,
};

export function connectBench(): void {
  const query = new URLSearchParams(window.location.search);
  const platform = query.get("os") === "windows" ? "windows" : "linux";
  const scheme = query.get("scheme") === "light" ? "light" : "dark";
  window.benchAnswers ??= {};
  window.benchCalls = [];

  /** The state as this page's system and theme would give it. */
  const shown = (state: AppState): AppState => ({
    ...state,
    platform,
    settings: state.settings ? { ...state.settings, appearance: scheme, notchAppearance: scheme } : null,
  });

  mockWindows(query.get("window") === "float" ? "float" : "main");
  mockIPC(
    async (command, payload) => {
      const args = (payload ?? {}) as Record<string, unknown>;
      if (command.startsWith("plugin:")) return command.endsWith("|is_focused") ? true : null;
      if (command in window.benchAnswers) {
        window.benchCalls.push([command, args]);
        const answer = window.benchAnswers[command];
        return typeof answer === "function" ? (answer as Answer)(args) : answer;
      }
      const local = LOCAL[command];
      if (local) {
        window.benchCalls.push([command, args]);
        return local(args);
      }
      const response = await fetch(`/bench/invoke/${command}`, {
        method: "POST",
        headers: HEADERS,
        body: JSON.stringify(args),
      });
      if (response.headers.get("content-type") === "application/octet-stream") return response.arrayBuffer();
      const value: unknown = await response.json();
      if (!response.ok) throw value;
      return command === "get_state" ? shown(value as AppState) : value;
    },
    { shouldMockEvents: true },
  );
  void follow(shown);
}

/** The server's events, for as long as the page is open. */
async function follow(shown: (state: AppState) => AppState): Promise<void> {
  let seen = 0;
  for (;;) {
    try {
      const response = await fetch(`/bench/events/${seen}`, { headers: HEADERS });
      const news = (await response.json()) as { last: number; events: Array<{ name: string; payload: unknown }> };
      seen = news.last;
      for (const event of news.events) {
        const payload = event.name === STATE_EVENT ? shown(event.payload as AppState) : event.payload;
        await emit(event.name, payload);
      }
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
  }
}
