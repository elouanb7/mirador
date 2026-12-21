// What the user picked for the new conversation being written, besides its words and its project:
// where « Lancer » starts it, with which model and permission mode, in a copy or in the project,
// about which Linear issue. Every pick is for this task alone: the next one starts in Mirador,
// with Claude Code's own settings.
import { useCallback, useEffect, useState } from "react";
import type { LinearIssueTask } from "../../linear/types";
import type { EditorView, PermissionMode } from "../../types";
import { launchApi } from "./api";
import {
  UNCHANGED,
  type CopyChoice,
  type CopySettings,
  type CopySource,
  type FolderChoice,
  type LaunchPlace,
  type LinearAgentTools,
  type PermissionModeOption,
  type SessionChoice,
  type TaskPicks,
} from "./types";

/** Between two reads of what the user may be changing beside Mirador (a settings file, a command). */
const SLOW_READ = 5000;

const IN_PROJECT: FolderChoice = { isolated: false, repository: null, base: null };
const NOTHING: TaskPicks = { place: "mirador", editorId: null, choice: UNCHANGED, folder: null, issue: null };

/** The copy asked for, among what the project allows. */
export interface FolderPick {
  /** The project's repositories; empty when it has none, null while they are read. */
  sources: CopySource[] | null;
  choice: FolderChoice;
  /** The repository a copy would be made from, and the branch it would start from. */
  source: CopySource | null;
  base: string | null;
  /** The copy was asked for, and the project may have one. */
  isolated: boolean;
  /** What the settings of that repository ask, once read. */
  settings: CopySettings | null;
  /** Why the copy is there without the user asking; null once the user chose. */
  reason: string | null;
}

export interface NewTask {
  /** As picked, to give back if the task does not go. */
  picks: TaskPicks;
  place: LaunchPlace;
  editors: EditorView[];
  /** The editor « Lancer dans … » opens: the one picked, else the project's. */
  editor: EditorView | null;
  modes: PermissionModeOption[];
  /** The mode picked, when it applies: an editor's sessions go by the editor's setting. */
  mode: PermissionModeOption | null;
  folder: FolderPick;
  /** What the core needs to make the copy; null in the project. */
  copy: CopyChoice | null;
  /** The model, the effort, Ultracode and the mode picked, as they apply. */
  choice: SessionChoice;
  issue: LinearIssueTask | null;
  /** Said with an issue when Claude Code cannot read it. */
  missingIssueTools: LinearAgentTools | null;

  chooseMirador: () => void;
  chooseEditor: (id: string) => void;
  chooseMode: (mode: PermissionMode | null) => void;
  /** null: back to what the project does by default. */
  chooseFolder: (choice: FolderChoice | null) => void;
  choose: (edit: Partial<SessionChoice>) => void;
  attachIssue: (issue: LinearIssueTask | null) => void;
  /** The settings file may have just been written. */
  readSettings: (repository: string) => void;
  /** The task went: the next one starts from nothing. */
  reset: () => void;
  restore: (picks: TaskPicks) => void;
}

export function useNewTask(props: {
  /** The chat is open: the permission modes, for a session Mirador runs too. */
  open: boolean;
  /** The new conversation is on screen. */
  active: boolean;
  /** Its project; null while there is none, or with « Sans workspace ». */
  workspaceId: number | null;
}): NewTask {
  const { open, active, workspaceId } = props;
  const [picks, setPicks] = useState<TaskPicks>(NOTHING);
  const [editors, setEditors] = useState<EditorView[]>([]);
  const [modes, setModes] = useState<PermissionModeOption[]>([]);
  const [sources, setSources] = useState<Record<number, CopySource[]>>({});
  const [defaults, setDefaults] = useState<Record<number, string | null>>({});
  const [settings, setSettings] = useState<Record<string, CopySettings>>({});
  const [issueTools, setIssueTools] = useState<LinearAgentTools | null>(null);

  // Read again when the project changes: its editor comes first.
  useEffect(() => {
    if (!active) return undefined;
    let alive = true;
    launchApi
      .editors(workspaceId)
      .then((list) => alive && setEditors(list))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [active, workspaceId]);

  useEffect(() => {
    if (!open) return undefined;
    let alive = true;
    launchApi
      .permissionModes()
      .then((list) => alive && setModes(list))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [open]);

  const { place, issue } = picks;
  // An editor's session goes by the editor's own settings.
  const choice = place === "mirador" ? picks.choice : UNCHANGED;
  const mode = choice.permissionMode;
  const reason = workspaceId === null || picks.folder !== null ? null : (defaults[workspaceId] ?? null);
  const folderChoice = picks.folder ?? { ...IN_PROJECT, isolated: reason !== null };
  const known = workspaceId === null ? null : (sources[workspaceId] ?? null);
  const source = known?.find((s) => s.repository === folderChoice.repository) ?? known?.[0] ?? null;
  const base =
    source === null
      ? null
      : folderChoice.base !== null && source.branches.includes(folderChoice.base)
        ? folderChoice.base
        : source.branch;
  const isolated = folderChoice.isolated && workspaceId !== null && known?.length !== 0;

  // Again when a copy is asked for (the branch, the files not committed) and with « Accès complet »,
  // which starts in a copy unless the user says otherwise.
  useEffect(() => {
    if (!active || workspaceId === null) return undefined;
    let alive = true;
    launchApi
      .copySources(workspaceId)
      .catch(() => [])
      .then(async (list) => {
        if (!alive) return;
        setSources((previous) => ({ ...previous, [workspaceId]: list }));
        const why = await launchApi.copyByDefault(workspaceId, mode).catch(() => null);
        if (alive) setDefaults((previous) => ({ ...previous, [workspaceId]: why }));
      });
    return () => {
      alive = false;
    };
  }, [active, workspaceId, isolated, mode]);

  const readSettings = useCallback((repository: string) => {
    launchApi
      .copySettings(repository)
      .then((read) =>
        setSettings((previous) =>
          JSON.stringify(previous[repository]) === JSON.stringify(read)
            ? previous
            : { ...previous, [repository]: read },
        ),
      )
      .catch(() => undefined);
  }, []);

  // While the copy's line shows, the user may be writing its settings.
  const shownRepository = active && isolated ? (source?.repository ?? null) : null;
  useEffect(() => {
    if (shownRepository === null) return undefined;
    readSettings(shownRepository);
    const timer = window.setInterval(() => readSettings(shownRepository), SLOW_READ);
    return () => window.clearInterval(timer);
  }, [shownRepository, readSettings]);

  // Until Claude Code can read the issue: the user may be running the command.
  const asksForTools = active && issue !== null && issueTools?.installed !== true;
  useEffect(() => {
    if (!asksForTools) return undefined;
    const read = () => {
      launchApi
        .issueTools()
        .then((tools) => setIssueTools((was) => (JSON.stringify(was) === JSON.stringify(tools) ? was : tools)))
        .catch(() => undefined);
    };
    read();
    const timer = window.setInterval(read, SLOW_READ);
    return () => window.clearInterval(timer);
  }, [asksForTools]);

  const pick = useCallback((edit: Partial<TaskPicks>) => setPicks((previous) => ({ ...previous, ...edit })), []);
  const choose = useCallback(
    (edit: Partial<SessionChoice>) =>
      setPicks((previous) => ({ ...previous, choice: { ...previous.choice, ...edit } })),
    [],
  );
  const attachIssue = useCallback((next: LinearIssueTask | null) => pick({ issue: next }), [pick]);
  const reset = useCallback(() => setPicks(NOTHING), []);

  return {
    picks,
    place,
    editors,
    editor: editors.find((e) => e.id === picks.editorId) ?? editors[0] ?? null,
    modes,
    mode: mode === null ? null : (modes.find((m) => m.mode === mode) ?? null),
    folder: {
      sources: known,
      choice: folderChoice,
      source,
      base,
      isolated,
      settings: source ? (settings[source.repository] ?? null) : null,
      reason,
    },
    copy: isolated && source && base !== null ? { repository: source.repository, base } : null,
    choice,
    issue,
    missingIssueTools: issue !== null && issueTools?.installed === false ? issueTools : null,

    chooseMirador: () => pick({ place: "mirador", editorId: null }),
    chooseEditor: (editorId) => pick({ place: "editor", editorId }),
    chooseMode: (permissionMode) => choose({ permissionMode }),
    chooseFolder: (folder) => pick({ folder }),
    choose,
    attachIssue,
    readSettings,
    reset,
    restore: setPicks,
  };
}
