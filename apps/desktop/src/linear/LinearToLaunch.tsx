// The issues assigned to the user that go to a workspace, under its queued tasks (the Mac's
// `LinearToLaunchRows`): each launches on a click, never by itself. Nothing without any. It draws the
// line above each row; the panel around is the queue's.
import { useState } from "react";
import { Button } from "../components/Button";
import { t } from "../i18n";
import type { Shell } from "../shell";
import { useIssueActions } from "./actions";
import { launchHelp } from "./IssueCard";
import { DueMark, PriorityMark } from "./marks";
import { openIssue, useLinear } from "./store";
import "../styles/linear.css";

/** Past this, the Linear page shows them better. */
const SHOWN = 5;

/** How many it would show, for the title over them. */
export function useLinearToLaunchCount(workspaceId: number): number {
  return useLinear((linear) => linear.page?.assigned.filter((issue) => issue.workspaceId === workspaceId).length ?? 0);
}

export function LinearToLaunch(props: { shell: Shell; workspaceId: number }) {
  const { shell } = props;
  const assigned = useLinear((linear) => linear.page?.assigned);
  const actions = useIssueActions(shell);
  const [showsAll, setShowsAll] = useState(false);
  const issues = assigned?.filter((issue) => issue.workspaceId === props.workspaceId) ?? [];
  if (issues.length === 0) return null;
  // One more alone shows rather than a button for it.
  const shown = showsAll || issues.length <= SHOWN + 1 ? issues : issues.slice(0, SHOWN);
  return (
    <div className="mi-linear-queue">
      {shown.map((issue) => (
        <div key={issue.id} className="mi-linear-queue-row">
          <PriorityMark priority={issue.priority} label={issue.priorityLabel} />
          <button
            type="button"
            className="mi-linear-queue-issue"
            title={t("Voir l’issue dans la page Linear")}
            onClick={() => {
              openIssue(issue.id);
              shell.navigate({ page: "linear" });
            }}
          >
            <span className="mi-linear-id">{issue.identifier}</span>
            <span className="mi-linear-queue-title mi-linear-cut">{issue.title}</span>
            {issue.dueLabel !== null ? <DueMark label={issue.dueLabel} overdue={issue.overdue} /> : null}
          </button>
          <Button size="sm" title={launchHelp()} onClick={() => actions.launch(issue)}>
            {t("Lancer")}
          </Button>
        </div>
      ))}
      {issues.length > shown.length ? (
        <div className="mi-linear-queue-more">
          <Button size="sm" variant="quiet" onClick={() => setShowsAll(true)}>
            {t("Voir les {0} autres", issues.length - shown.length)}
          </Button>
        </div>
      ) : null}
    </div>
  );
}
