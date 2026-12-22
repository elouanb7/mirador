// The project of a new conversation, guessed from the request: from 4 characters, after a pause
// in the typing, the core's keywords at once, then, when they are not clear, the steps of
// « Choix du projet » (Jev, Claude Haiku, Ollama, as switched on). Up to three choices, its guess
// first; the user's pick wins.
import { useEffect, useMemo, useState } from "react";
import { api } from "../api";
import { compareNames, currentLanguage } from "../i18n";
import type { ProjectSuggestion, SettingsView, WorkspaceChoice, WorkspaceView } from "../types";

/** Below this many characters, no project is looked for. */
export const SUGGESTION_THRESHOLD = 4;

export interface ProjectPick {
  /** Up to three projects, most likely first (the user's pick in front). */
  choices: WorkspaceChoice[];
  /** Every workspace shown, by name, for « Autre projet ». */
  all: WorkspaceChoice[];
  /** The project ↩ launches in. */
  selected: number | null;
  /** The user picked it (otherwise the core did). */
  isPicked: boolean;
  isSearching: boolean;
  /** The request is long enough to look for a project. */
  hasQuery: boolean;
  /** The core's guess, as it goes with the launch. */
  suggested: number | null;
}

/** The steps switched on: a change of « Choix du projet » asks again. */
export function pickerKey(settings: SettingsView | null): string {
  return settings ? [settings.pickerJev, settings.pickerHaiku, settings.pickerOllama].join() : "";
}

export function useProjectSuggestion(
  text: string,
  picked: number | null,
  workspaces: WorkspaceView[],
  /** `pickerKey`. */
  steps: string,
): ProjectPick {
  const trimmed = text.trim();
  const [suggestion, setSuggestion] = useState<ProjectSuggestion | null>(null);
  const [searching, setSearching] = useState(false);

  useEffect(() => {
    if (trimmed.length < SUGGESTION_THRESHOLD) {
      setSuggestion(null);
      setSearching(false);
      return undefined;
    }
    let current = true;
    setSearching(true);
    const timer = window.setTimeout(async () => {
      try {
        const first = await api.suggestProject(trimmed);
        if (!current) return;
        if (first.choices.length === 0 || first.chosen !== null) {
          setSuggestion(first.choices.length === 0 ? null : first);
        } else {
          setSuggestion(first);
          const next = await api.pickProject(trimmed);
          if (!current) return;
          setSuggestion(next);
        }
      } catch {
        if (current) setSuggestion(null);
      } finally {
        if (current) setSearching(false);
      }
    }, 300);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [trimmed, steps]);

  const choices = useMemo(() => {
    const list = [...(suggestion?.choices ?? [])];
    if (picked !== null && !list.some((c) => c.id === picked)) {
      const workspace = workspaces.find((w) => w.id === picked);
      if (workspace) list.unshift({ id: workspace.id, name: workspace.name, client: workspace.client });
    }
    return list.slice(0, 3);
  }, [suggestion, picked, workspaces]);

  // Sorted the way the interface's language sorts: again when it changes.
  const language = currentLanguage();
  const all = useMemo(
    () =>
      workspaces
        .map((w) => ({ id: w.id, name: w.name, client: w.client }))
        .sort((a, b) => compareNames(a.name, b.name, { numeric: true, sensitivity: "base" })),
    [workspaces, language],
  );

  return {
    choices,
    all,
    selected: picked ?? suggestion?.chosen ?? null,
    isPicked: picked !== null,
    isSearching: searching,
    hasQuery: trimmed.length >= SUGGESTION_THRESHOLD,
    suggested: suggestion?.chosen ?? null,
  };
}
