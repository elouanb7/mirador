// « Lancer » (the Mac's `ChatLayer.launch`, `launchInMirador`, `goOnInCopy`): what the user wrote
// starts a session in Mirador, or opens an editor with the request pre-filled, in the project or in
// a copy made for it. A copy whose project runs commands first waits in the chat meanwhile. Every
// step follows ↩ or a click; a project's own commands are read by the user before the first run.
import { useRef, useState } from "react";
import { api, errorText } from "../../api";
import type { Confirmation } from "../../components/Dialog";
import { t } from "../../i18n";
import type { LinearIssueTask } from "../../linear/types";
import type { ChatTarget } from "../../types";
import type { LaunchedRequest } from "../model";
import { launchApi } from "./api";
import type { CopyLaunchActions } from "./CopyLaunchLine";
import type { CopyForTask, LaunchedCopy, TaskDraft } from "./types";
import type { NewTask } from "./useNewTask";

/** Between two reads of a copy's preparation. */
const WATCH_INTERVAL = 400;

export interface LaunchContext {
  task: NewTask;
  /** What the field holds, with its project. */
  draft: TaskDraft;
  /** The core's guess of the project, for it to learn from the user's pick. */
  suggestedId: number | null;
  /** Nothing is missing: words or files, a project (or « Sans workspace »), the copy's branch. */
  isComplete: boolean;
  /** « Portail client », « Sans workspace ». */
  projectName: string;
  /** The scratch folder of « Sans workspace » (`~/…`). */
  scratchFolder: () => Promise<string | null>;
  /** The conversations listed: the request's session is a new one. */
  known: () => string[];
  /** The request waiting, as of now: it changes between two renders. */
  launched: () => LaunchedRequest | null;
  setLaunched: (next: LaunchedRequest | null) => void;
  /** The chat on the request launched. */
  showLaunched: () => void;
  /** The chat on a session just started; only if the request is still on screen (`ifShown`). */
  showSession: (sessionId: string, ifShown?: boolean) => Promise<void>;
  /** Empties the field: the task went. */
  clear: () => void;
  /** The task did not go: back in the field, after what was written there meanwhile. */
  giveBack: (draft: TaskDraft) => void;
  setError: (message: string | null) => void;
  confirm: (confirmation: Confirmation) => void;
  toast: (message: string, tone?: "info" | "error") => void;
}

export function useLaunch(context: LaunchContext): {
  launching: boolean;
  canLaunch: boolean;
  launch: () => void;
  copyActions: CopyLaunchActions;
} {
  const [launching, setLaunching] = useState(false);
  const running = useRef(false);
  /** The copies « Annuler » took back: their preparation ends in an error nobody waits for. */
  const dropped = useRef(new Set<string>());
  // What the calls started earlier need now.
  const now = useRef(context);
  now.current = context;

  const canLaunch = context.isComplete && !launching;

  /** The project's commands, read before a copy runs them the first time or once they changed. */
  const commandsAgreed = async (of: { repository: string } | { folder: string }): Promise<boolean> => {
    const commands = await launchApi.commandsToConfirm(of);
    if (commands === null) return true;
    const agreed = await new Promise<boolean>((resolve) =>
      now.current.confirm({
        title: t("Lancer les commandes de ce projet ?"),
        message: commands.sentence,
        action: t("Lancer les commandes"),
        destructive: false,
        run: () => resolve(true),
        cancel: () => resolve(false),
      }),
    );
    if (agreed) await launchApi.confirmCommands(commands);
    return agreed;
  };

  /** The request went, in `session` when Mirador runs it: its issue goes to « In Progress ». */
  const issueLaunched = (
    issue: LinearIssueTask | null,
    workspaceId: number | null,
    session: string | null,
    said?: string,
  ) => {
    if (issue === null) return;
    launchApi
      .issueLaunched(issue.issueId, workspaceId, session)
      .then((sentence) => {
        if (sentence !== null) now.current.toast(said ? `${said} ${sentence}` : sentence);
      })
      .catch((error) => now.current.toast(errorText(error), "error"));
  };

  /** The next session that starts in the workspace is the issue's. */
  const expectSession = async (issue: LinearIssueTask | null, workspaceId: number | null) => {
    if (issue !== null && workspaceId !== null) {
      await launchApi.expectIssueSession(issue.issueId, workspaceId).catch(() => undefined);
    }
  };

  const prefilled = (editorName: string) =>
    t("{0} s’ouvre avec la demande pré-remplie, prête à être envoyée.", editorName);

  const run = async () => {
    const { task, draft, projectName } = now.current;
    const { workspaceId, picks } = draft;
    const { issue } = picks;
    const inMirador = picks.place === "mirador";
    const editorId = inMirador ? null : picks.editorId;
    const editorName = task.editor?.name ?? t("l’éditeur");
    const text = draft.text.trim();
    const mentions = draft.attachments.filter((a) => a.kind === "mention").map((a) => a.path);
    const files = draft.attachments.filter((a) => a.kind !== "mention").map((a) => a.path);
    // An issue's request says nothing of its project: it teaches the picker nothing.
    const suggestedId = issue === null ? now.current.suggestedId : workspaceId;
    const target: ChatTarget = workspaceId === null ? { kind: "scratch" } : { kind: "workspace", workspaceId };
    const { copy, choice } = task;
    const waiting = (request: string, folder: string | null, copied: LaunchedCopy | null): LaunchedRequest => ({
      text: request,
      // In a copy, only its folder tells its session.
      workspaceId: folder === null || workspaceId === null ? workspaceId : null,
      workspaceName: projectName,
      folder,
      editorName,
      at: Date.now(),
      known: now.current.known(),
      copy: copied,
    });

    if (copy !== null && workspaceId !== null) {
      if (!(await commandsAgreed({ repository: copy.repository }))) return;
      const made = await launchApi.makeCopy(
        workspaceId,
        copy,
        { text, mentions, attachments: files, issueId: issue?.issueId ?? null },
        suggestedId,
        inMirador ? { kind: "mirador" } : { kind: "editor", editorId },
      );
      if (made.runsCommands) {
        // It goes once the project's commands are done: the request waits in the chat.
        const copied: LaunchedCopy = {
          made,
          workspaceId,
          draft,
          choice,
          preparation: null,
          failure: null,
          busy: true,
        };
        now.current.setLaunched(waiting(text, made.folderLabel, copied));
        now.current.showLaunched();
        now.current.clear();
        void goOn(copied, true);
        return;
      }
      try {
        if (inMirador) {
          const id = await launchApi.launchHostedInCopy(made, choice, true);
          now.current.clear();
          issueLaunched(issue, workspaceId, id);
          await now.current.showSession(id);
        } else {
          const launch = await launchApi.launchInCopy(workspaceId, made, editorId, true);
          now.current.setLaunched(waiting(made.request, launch.folderLabel, null));
          now.current.showLaunched();
          now.current.clear();
          openedInCopy(launch.editorName, issue, workspaceId);
        }
      } catch (error) {
        await discard(made);
        throw error;
      }
      return;
    }

    const request = draft.attachments.length > 0 ? await api.composeMessage(target, text, mentions, files) : text;
    if (inMirador) {
      const id = await api.launchHosted(target, request, suggestedId, choice);
      now.current.clear();
      issueLaunched(issue, workspaceId, id);
      await now.current.showSession(id);
      return;
    }
    // The editor opens in the project (or the scratch folder) with the request pre-filled; the user
    // sends it there. The chat waits for its session, then shows it.
    const folder = workspaceId === null ? await now.current.scratchFolder() : null;
    now.current.setLaunched(waiting(request, folder, null));
    now.current.showLaunched();
    now.current.clear();
    try {
      await expectSession(issue, workspaceId);
      if (workspaceId === null) await api.launchWithoutWorkspace(request, editorId);
      else await api.launch(workspaceId, request, suggestedId, editorId);
      now.current.toast(prefilled(editorName));
      issueLaunched(issue, workspaceId, null, prefilled(editorName));
    } catch (error) {
      if (issue !== null) void launchApi.forgetIssueLaunch(issue.issueId).catch(() => undefined);
      now.current.setLaunched(null);
      now.current.giveBack(draft);
      throw error;
    }
  };

  const discard = (made: CopyForTask) => launchApi.discardCopy(made.folder).catch(() => undefined);

  /** The copy is open in its editor: from here, its session is waited for as any launch's. */
  const openedInCopy = (editorName: string, issue: LinearIssueTask | null, workspaceId: number) => {
    now.current.toast(prefilled(editorName));
    void expectSession(issue, workspaceId).then(() => issueLaunched(issue, workspaceId, null, prefilled(editorName)));
  };

  const launch = () => {
    if (running.current || !now.current.isComplete) return;
    running.current = true;
    setLaunching(true);
    now.current.setError(null);
    run()
      .catch((error) => now.current.setError(errorText(error)))
      .finally(() => {
        running.current = false;
        setLaunching(false);
      });
  };

  // MARK: A request waiting for its copy

  /** The request waiting for this copy; null once it was dropped. */
  const waitingFor = (folder: string): LaunchedRequest | null => {
    const launched = now.current.launched();
    return launched?.copy?.made.folder === folder ? launched : null;
  };
  const edit = (folder: string, change: Partial<LaunchedCopy>) => {
    const launched = waitingFor(folder);
    if (launched?.copy) now.current.setLaunched({ ...launched, copy: { ...launched.copy, ...change } });
  };

  /**
   * The request goes into its copy once the project's commands are done (at once when not `wait`,
   * « Lancer quand même »); meanwhile the chat shows what runs.
   */
  const goOn = async (copy: LaunchedCopy, wait: boolean) => {
    const { made, workspaceId, draft } = copy;
    const { issue } = draft.picks;
    const watch = () =>
      launchApi
        .copyPreparation(made.folder)
        .then((preparation) => {
          if (JSON.stringify(waitingFor(made.folder)?.copy?.preparation) !== JSON.stringify(preparation)) {
            edit(made.folder, { preparation });
          }
        })
        .catch(() => undefined);
    edit(made.folder, { failure: null, busy: true });
    void watch();
    const timer = window.setInterval(() => void watch(), WATCH_INTERVAL);
    try {
      if (draft.picks.place === "mirador") {
        const id = await launchApi.launchHostedInCopy(made, copy.choice, wait);
        window.clearInterval(timer);
        if (dropped.current.has(made.folder)) return;
        issueLaunched(issue, workspaceId, id);
        // Another request was launched since: its line stays.
        if (waitingFor(made.folder)) await now.current.showSession(id, true);
      } else {
        const launch = await launchApi.launchInCopy(workspaceId, made, draft.picks.editorId, wait);
        window.clearInterval(timer);
        if (dropped.current.has(made.folder)) return;
        const launched = waitingFor(made.folder);
        if (launched) {
          now.current.setLaunched({ ...launched, copy: null, folder: launch.folderLabel, at: Date.now() });
        }
        openedInCopy(launch.editorName, issue, workspaceId);
      }
    } catch (error) {
      window.clearInterval(timer);
      if (dropped.current.has(made.folder)) return;
      await watch();
      if (waitingFor(made.folder)) edit(made.folder, { failure: errorText(error), busy: false });
      else now.current.toast(errorText(error), "error");
    }
  };

  const current = () => now.current.launched()?.copy ?? null;

  return {
    launching,
    canLaunch,
    launch,
    copyActions: {
      drop: () => {
        const copy = current();
        if (!copy) return;
        dropped.current.add(copy.made.folder);
        now.current.setLaunched(null);
        now.current.giveBack(copy.draft);
        void discard(copy.made);
      },
      launchAnyway: () => {
        const copy = current();
        if (copy && !copy.busy) void goOn(copy, false);
      },
      prepareAgain: () => {
        const copy = current();
        if (!copy || copy.busy) return;
        const { folder } = copy.made;
        edit(folder, { busy: true });
        commandsAgreed({ folder })
          .then(async (agreed) => {
            if (!agreed) return edit(folder, { busy: false });
            await launchApi.prepareCopyAgain(folder);
            await goOn(copy, true);
          })
          .catch((error) => edit(folder, { failure: errorText(error), busy: false }));
      },
      openLog: () => {
        const copy = current();
        if (!copy) return;
        launchApi
          .openCopyLog(copy.workspaceId, copy.made.folder)
          .catch((error) => now.current.toast(errorText(error), "error"));
      },
    },
  };
}
