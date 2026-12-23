// The alerts (an agent that seems stuck, a conversation or the plan close to its limit) and the next
// task of a workspace, where the Mac shows them: under the row of their session, above the sections
// of « Vue d'ensemble » for the plan's, at the head of their conversation. One sentence each, with
// « Ignorer ». They inform only: nothing is interrupted or sent, no sound, nothing in the floating
// window, and no signal color, which is for what waits for the user.
import type { MouseEvent } from "react";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { usePointerMenu, type PointerMenuEntry } from "../components/PointerMenu";
import { Panel } from "../components/Tower";
import { t, tn } from "../i18n";
import type { Shell } from "../shell";
import { wrapUpApi } from "./api";
import { dismissAlert, launchTask, useAlerts, useLaunchingTasks, useTaskProposals, useWritesIssues } from "./hooks";
import type { AlertView, TaskProposalView } from "./types";
import "../styles/wrapup.css";

/** An alert: its sentence, then « Ignorer ». */
function AlertLine(props: {
  shell: Shell;
  alert: AlertView;
  /**
   * In a row of a table: one line, the whole sentence in its tooltip, and a click on it opens the
   * conversation, as on the row above.
   */
  compact?: boolean;
}) {
  const { shell, alert } = props;
  const writesIssues = useWritesIssues(shell.state);
  const pointerMenu = usePointerMenu();
  // The plan's concerns no project.
  const session = shell.state.snapshot.sessions.find((s) => s.sessionId === alert.sessionId);
  const dismiss = () => void dismissAlert(alert).catch(shell.fail);
  const openMenu = (event: MouseEvent<HTMLElement>) => {
    const items: PointerMenuEntry[] = [{ label: t("Ignorer"), onSelect: dismiss }];
    if (writesIssues && session) {
      items.unshift({
        label: t("Créer une issue Linear…"),
        onSelect: () =>
          void wrapUpApi
            .draftFromAlert(alert.sentence, session.label)
            .then((draft) => shell.newIssue({ ...draft, workspaceId: session.workspaceId }))
            .catch(shell.fail),
      });
    }
    pointerMenu.open(event, items);
  };
  return (
    <div className={cx("mi-note", props.compact && "is-compact")} onContextMenu={openMenu}>
      <Icon name="alert" size={13} w={1.5} />
      {props.compact && alert.sessionId !== null ? (
        <button
          type="button"
          className="mi-note-text"
          aria-label={t("Alerte : {0}", alert.sentence)}
          title={alert.sentence}
          onClick={() => alert.sessionId !== null && shell.openConversation(alert.sessionId)}
        >
          {alert.sentence}
        </button>
      ) : (
        <span className="mi-note-text" role="note" aria-label={t("Alerte : {0}", alert.sentence)}>
          {alert.sentence}
        </span>
      )}
      <Button size="sm" variant="quiet" title={t("Ne plus afficher cette alerte")} onClick={dismiss}>
        {t("Ignorer")}
      </Button>
      {pointerMenu.menu}
    </div>
  );
}

/** Under the session that just finished: the workspace's next task, quiet, with « Lancer ». */
function NextTaskLine(props: { shell: Shell; proposal: TaskProposalView }) {
  const { task, then } = props.proposal;
  const launching = useLaunchingTasks().includes(task.id);
  return (
    <div className="mi-note is-compact">
      <Icon name="next" size={13} w={1.5} />
      <span className="mi-note-text" title={task.text}>
        {t("Tâche suivante : {0}", task.text.split(/\r?\n/).filter(Boolean).join(" "))}
      </span>
      {then > 0 ? <span className="mi-note-more">{tn(then, "puis {0} autre", "puis {0} autres")}</span> : null}
      <Button
        size="sm"
        variant="quiet"
        className="mi-note-end"
        disabled={launching}
        onClick={() => void launchTask(props.shell, task)}
      >
        {launching ? t("Ouverture…") : t("Lancer")}
      </Button>
    </div>
  );
}

/** The plan's alert, above the sections of « Vue d’ensemble »: no session causes it alone. */
export function PlanAlertNote(props: { shell: Shell }) {
  const plan = useAlerts(props.shell.state).filter((alert) => alert.sessionId === null);
  if (plan.length === 0) return null;
  return (
    <Panel className="mi-notes">
      {plan.map((alert) => (
        <AlertLine key={alert.kind} shell={props.shell} alert={alert} />
      ))}
    </Panel>
  );
}

/** The alerts of the conversation shown, between its header and its thread. */
export function ConversationAlerts(props: { shell: Shell; sessionId: string | null }) {
  const { shell, sessionId } = props;
  const shown = useAlerts(shell.state).filter((alert) => sessionId !== null && alert.sessionId === sessionId);
  if (shown.length === 0) return null;
  return (
    <div className="mi-notes-conversation">
      {shown.map((alert) => (
        <AlertLine key={alert.kind} shell={shell} alert={alert} />
      ))}
    </div>
  );
}

/**
 * What goes with a session's row, under it and inside the table: its alert (the latest only), then
 * the next task of its workspace when it just finished.
 */
export function SessionRowNotes(props: {
  shell: Shell;
  sessionId: string;
  /** The first column keeps the color of a session that waits. */
  waiting: boolean;
  /** « Vue d’ensemble » only: a workspace's page shows its whole queue. */
  proposesNextTask?: boolean;
}) {
  const { shell, sessionId } = props;
  const alert = useAlerts(shell.state)
    .filter((a) => a.sessionId === sessionId)
    .reduce<AlertView | null>((latest, a) => (latest && latest.since >= a.since ? latest : a), null);
  const proposals = useTaskProposals(shell.state);
  const proposal = props.proposesNextTask ? proposals.find((p) => p.sessionId === sessionId) : undefined;
  if (!alert && !proposal) return null;
  return (
    <div className="mi-table-notes">
      <span className={cx("mi-table-notes-lead", props.waiting && "is-waiting")} />
      <div className="mi-table-notes-list">
        {alert ? <AlertLine shell={shell} alert={alert} compact /> : null}
        {proposal ? <NextTaskLine shell={shell} proposal={proposal} /> : null}
      </div>
    </div>
  );
}
