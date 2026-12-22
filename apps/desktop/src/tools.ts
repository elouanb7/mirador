// The versions of the AI tools' command lines, as the core last read them: Réglages › Outils
// d’IA shows them, « Réglages » has a dot while a newer one waits (the Mac's `ToolVersionsState`).
import { useEffect, useState } from "react";
import { api } from "./api";
import type { AppState, ToolVersionView } from "./types";

/** Read again on each new state: the core tells when a version is read, an update starts or ends. */
export function useToolVersions(state: AppState): ToolVersionView[] {
  const [versions, setVersions] = useState<ToolVersionView[]>([]);
  useEffect(() => {
    let alive = true;
    api
      .toolVersions()
      .then((read) => {
        if (alive) setVersions(read);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [state]);
  return versions;
}

/** A newer version is known and only a click is missing. */
export function toolWaits(versions: ToolVersionView[]): boolean {
  return versions.some((v) => v.canUpdate && (v.state === "available" || v.state === "failed"));
}
