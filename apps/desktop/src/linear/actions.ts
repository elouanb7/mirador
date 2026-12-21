// What an issue offers, wherever it shows (the board, the list, its detail, its menu, a
// workspace's queue). Each follows a click.
import { useMemo, useRef } from "react";
import { api } from "../api";
import type { Shell } from "../shell";
import { linearApi } from "./api";
import { assignIssue, moveIssue, openIssue, pickedOf, setPriority } from "./store";
import type { LinearIssueView } from "./types";

export interface IssueActions {
  /** Its detail, on the Linear page. */
  open: (id: string) => void;
  /** « Lancer avec Claude » : its request in the field of a new task, for the user to send. */
  launch: (issue: LinearIssueView) => void;
  /** Done once Linear has answered; false when it refused (the error is shown). */
  move: (issue: LinearIssueView, column: string) => Promise<boolean>;
  setPriority: (issue: LinearIssueView, priority: string) => void;
  assign: (issue: LinearIssueView, assignee: string) => void;
  openSession: (sessionId: string) => void;
  openLink: (url: string) => void;
  copy: (text: string) => void;
}

/** The same ones for as long as the view lives: a new state of the core draws no card again. */
export function useIssueActions(shell: Shell): IssueActions {
  const now = useRef(shell);
  now.current = shell;
  return useMemo(() => {
    const fail = (error: unknown) => now.current.fail(error);
    const run = (call: Promise<unknown>) => void call.catch(fail);
    return {
      open: (id) => openIssue(id),
      launch: (issue) =>
        run(
          linearApi.task(issue.id).then((task) =>
            now.current.startTask({
              workspaceId: pickedOf(issue) ?? issue.workspaceId ?? task.workspaceId,
              issue: task,
            }),
          ),
        ),
      move: (issue, column) =>
        moveIssue(issue.id, column).then(
          () => true,
          (error: unknown) => {
            fail(error);
            return false;
          },
        ),
      setPriority: (issue, priority) => run(setPriority(issue.id, priority)),
      assign: (issue, assignee) => run(assignIssue(issue.id, assignee)),
      openSession: (sessionId) => now.current.openConversation(sessionId),
      openLink: (url) => run(api.openLink(url)),
      copy: (text) => run(navigator.clipboard.writeText(text)),
    };
  }, []);
}
