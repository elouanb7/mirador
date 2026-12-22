// The calls of « Copies isolées » (src-tauri/src/launching.rs), each after a click but `list`. Those
// of a copy's preparation are the launch's (chat/launch/api.ts).
import { invoke } from "@tauri-apps/api/core";
import type { CopyLoss, CopyView } from "./types";

export const copiesApi = {
  /** The newest first. */
  list: (workspaceId: number) => invoke<CopyView[]>("workspace_copies", { workspaceId }),
  /** In the workspace's editor. */
  open: (workspaceId: number, folder: string) => invoke<void>("open_copy", { workspaceId, folder }),
  /** Its commits go to its starting branch. What was done, in a sentence. */
  integrate: (folder: string) => invoke<string>("integrate_copy", { folder }),
  /** `accepted`: the loss the user read and confirmed. What was done, in a sentence. */
  remove: (folder: string, accepted: CopyLoss | null, skipTeardown: boolean) =>
    invoke<string>("remove_copy", { folder, accepted, skipTeardown }),
};
