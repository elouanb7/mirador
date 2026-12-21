// What the window shows of Linear outside its page.
import { useEffect } from "react";
import type { AppState } from "../types";
import { reloadLinear, useLinear } from "./store";

/**
 * The issues assigned to the user and not launched yet, next to « Linear » in the sidebar. The
 * sidebar is always there: from here, Linear is read again with every new state of the core.
 */
export function useLinearCount(state: AppState): number {
  useEffect(() => {
    void reloadLinear();
  }, [state]);
  return useLinear((linear) => linear.page?.board.toLaunchCount ?? 0);
}

/** A Linear workspace is read: « Créer une issue » can be offered, on any page. */
export function useWritesIssues(): boolean {
  return useLinear((linear) => Boolean(linear.page?.board.connected && linear.page.connections.length > 0));
}
