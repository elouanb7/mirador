// The app's state as the core pushes it: read once, then replaced on every « state » event.
import { useEffect, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { AppState, Platform } from "./types";

export const STATE_EVENT = "state";
/** Sent with the ids of requests that just arrived (the floating window plays its sound). */
export const ARRIVED_EVENT = "requests-arrived";
/** The global shortcut: the main window focuses its command bar. */
export const COMMAND_BAR_EVENT = "focus-command-bar";
/**
 * « Ouvrir » on a session Mirador runs, or on one of its requests (from the floating window too):
 * sent to the main window with the session id; its chat opens on that conversation.
 */
/** Sessions at work would stop with Mirador: asked before it quits (src-tauri/src/hosted.rs). */
export const QUIT_QUESTION_EVENT = "quit-question";
export const OPEN_CONVERSATION_EVENT = "open-conversation";

export function useAppState(): AppState | null {
  const [state, setState] = useState<AppState | null>(null);
  useEffect(() => {
    let alive = true;
    const unlisten = listen<AppState>(STATE_EVENT, (event) => {
      if (alive) setState(event.payload);
    });
    api
      .state()
      .then((initial) => {
        if (alive) setState((current) => current ?? initial);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      void unlisten.then((stop) => stop());
    };
  }, []);
  return state;
}

/** Follows the system's light or dark appearance, live. */
export function useSystemDark(): boolean {
  const query = "(prefers-color-scheme: dark)";
  const [dark, setDark] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const media = window.matchMedia(query);
    const onChange = (event: MediaQueryListEvent) => setDark(event.matches);
    media.addEventListener("change", onChange);
    return () => media.removeEventListener("change", onChange);
  }, []);
  return dark;
}

/**
 * Applies the charter's theme to the page: `data-theme` from Réglages › Apparence (Auto follows
 * the system), `data-glass` from « Verre » (the system's reduced transparency wins, in the
 * stylesheet), the « Couleur » and its derived colors from the core, ink buttons. The floating
 * window has its own theme (Réglages › Fenêtre flottante), dark unless another is chosen.
 */
export function useTheme(state: AppState | null, isFloat: boolean): "light" | "dark" {
  const systemDark = useSystemDark();
  const appearance = state?.settings?.appearance ?? "auto";
  const appScheme = appearance === "auto" ? (systemDark ? "dark" : "light") : appearance;
  const floatAppearance = state?.settings?.notchAppearance ?? "dark";
  const scheme = isFloat && floatAppearance !== "app" ? floatAppearance : appScheme;
  const palette = state ? state.palettes[scheme] : null;
  const ink = state?.settings?.allowButtonStyle === "ink";
  // « Aussi le contenu » is the core's default, before its settings arrive too.
  const glass = state?.settings?.glassContent === false ? "bars" : "content";
  const accentPair = state?.palettes.accent ?? null;
  const accent = accentPair ? accentPair[scheme === "dark" ? 1 : 0] : null;

  useEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = scheme;
    root.style.colorScheme = scheme;
    root.classList.toggle("is-ink-buttons", ink);
    root.dataset.glass = glass;
    if (palette) {
      root.style.setProperty("--signal", palette.signal);
      root.style.setProperty("--on-signal", palette.onSignal);
      root.style.setProperty("--signal-soft", palette.signalSoft);
      root.style.setProperty("--signal-text", palette.signalText);
      root.style.setProperty("--notch-signal", palette.signal);
      root.style.setProperty("--notch-signal-text", scheme === "dark" ? palette.signal : palette.signalText);
      root.style.setProperty("--on-notch-signal", palette.onSignal);
    }
    // « Couleur d'accent »: buttons, « En cours », switches, focus; else the charter's.
    if (accent) {
      root.style.setProperty("--run", accent.signal);
      root.style.setProperty("--run-soft", accent.signalSoft);
      root.style.setProperty("--on-run", accent.onSignal);
    } else {
      root.style.removeProperty("--run");
      root.style.removeProperty("--run-soft");
      root.style.removeProperty("--on-run");
    }
  }, [scheme, palette, ink, glass, accent]);

  return scheme;
}

export function platformClass(platform: Platform | undefined): string {
  return platform ? `is-${platform}` : "";
}

/**
 * A shortcut as one keycap shows it: « Ctrl K » (a thin space) on Windows and Linux, « ⌘K » on a
 * Mac (development only). One keycap for the whole shortcut: two would read « one, then the
 * other ».
 */
export function shortcutText(platform: Platform | undefined, key: string): string {
  return platform === "macos" ? `⌘${key}` : `Ctrl\u2009${key}`;
}

/** Ctrl (⌘ on a Mac) is down, and only it. */
export function isCommandKey(event: KeyboardEvent | ReactKeyboardEvent, platform: Platform | undefined): boolean {
  const command = platform === "macos" ? event.metaKey : event.ctrlKey;
  return command && !event.altKey && !event.shiftKey;
}
