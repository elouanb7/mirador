// The calls of a new task's field (src-tauri/src/launching.rs, hosted.rs): each after a click or ↩.
import { invoke } from "@tauri-apps/api/core";
import type { EditorView, PermissionMode } from "../../types";
import type {
  CopyChoice,
  CopyCommands,
  CopyForTask,
  CopyLaunch,
  CopyPlace,
  CopyPreparation,
  CopySettings,
  CopySource,
  CopyTask,
  LinearAgentTools,
  PermissionModeOption,
  SessionChoice,
} from "./types";

export const launchApi = {
  /** The project's editor first, or the one of Réglages without a project. */
  editors: (workspaceId: number | null) => invoke<EditorView[]>("launch_editors", { workspaceId }),
  permissionModes: () => invoke<PermissionModeOption[]>("permission_modes"),
  fullAccessNotice: (inCopy: boolean) => invoke<string>("full_access_notice", { inCopy }),
  /** The same for a session already open. */
  hostedFullAccessNotice: (sessionId: string) => invoke<string>("hosted_full_access_notice", { sessionId }),
  changeHostedMode: (sessionId: string, mode: PermissionMode) =>
    invoke<void>("change_hosted_mode", { sessionId, mode }),
  changeHostedChoice: (sessionId: string, choice: SessionChoice) =>
    invoke<void>("change_hosted_choice", { sessionId, choice }),

  copySources: (workspaceId: number) => invoke<CopySource[]>("copy_sources", { workspaceId }),
  /** Why a new task of this project starts in a copy unless the user says otherwise. */
  copyByDefault: (workspaceId: number, mode: PermissionMode | null) =>
    invoke<string | null>("copy_by_default", { workspaceId, mode }),
  copySettings: (repository: string) => invoke<CopySettings>("copy_settings", { repository }),
  openCopySettings: (workspaceId: number, repository: string, personal: boolean) =>
    invoke<void>("open_copy_settings", { workspaceId, repository, personal }),
  commandsToConfirm: (of: { repository: string } | { folder: string }) =>
    invoke<CopyCommands | null>("copy_commands_to_confirm", { repository: null, folder: null, ...of }),
  confirmCommands: (commands: CopyCommands) => invoke<void>("confirm_copy_commands", { commands }),
  makeCopy: (workspaceId: number, copy: CopyChoice, task: CopyTask, suggestedId: number | null, place: CopyPlace) =>
    invoke<CopyForTask>("make_copy_for_task", { workspaceId, copy, task, suggestedId, place }),
  /** Waits for the copy to be ready unless not `wait` (« Lancer quand même »). */
  launchInCopy: (workspaceId: number, made: CopyForTask, editorId: string | null, wait: boolean) =>
    invoke<CopyLaunch>("launch_in_copy", { workspaceId, made, editorId, wait }),
  /** The same in Mirador: the new session's id. */
  launchHostedInCopy: (made: CopyForTask, choice: SessionChoice, wait: boolean) =>
    invoke<string>("launch_hosted_in_copy", { made, choice, wait }),
  copyPreparation: (folder: string) => invoke<CopyPreparation>("copy_preparation", { folder }),
  prepareCopyAgain: (folder: string) => invoke<void>("prepare_copy_again", { folder }),
  /** A copy made for a task that did not go: taken back, unless work would be lost. */
  discardCopy: (folder: string) => invoke<void>("discard_copy", { folder }),
  openCopyLog: (workspaceId: number, folder: string) => invoke<void>("open_copy_log", { workspaceId, folder }),

  /** The next session of this workspace is the issue's: said just before its editor opens. */
  expectIssueSession: (issueId: string, workspaceId: number) =>
    invoke<void>("expect_linear_session", { issueId, workspaceId }),
  forgetIssueLaunch: (issueId: string) => invoke<void>("forget_linear_launch", { issueId }),
  /** « ELO-142 passe en In Progress. »; null when nothing changed. */
  issueLaunched: (issueId: string, workspaceId: number | null, sessionId: string | null) =>
    invoke<string | null>("linear_launched", { issueId, workspaceId, sessionId }),
  issueTools: () => invoke<LinearAgentTools>("linear_agent_tools"),
};
