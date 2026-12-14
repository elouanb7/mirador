// Mirador's updates (src-tauri/src/updates.rs): the status the shell pushes on each change.
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { UpdateStatus } from "./types";

/** Each change of the status, to both windows. */
export const UPDATE_EVENT = "update-status";
/** The tray's « Rechercher une mise à jour… » : Réglages › Général, at « Mises à jour ». */
export const OPEN_UPDATES_EVENT = "open-updates";
/** The row of « Mises à jour » a search or the tray leads to. */
export const UPDATES_ANCHOR = "updates";

/** The updater's status, read once, then replaced on every « update-status » event. */
export function useUpdateStatus(): UpdateStatus | null {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  useEffect(() => {
    let alive = true;
    const unlisten = listen<UpdateStatus>(UPDATE_EVENT, (event) => {
      if (alive) setStatus(event.payload);
    });
    api
      .updateStatus()
      .then((initial) => {
        if (alive) setStatus((current) => current ?? initial);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      void unlisten.then((stop) => stop());
    };
  }, []);
  return status;
}
