// An issue on the board (a card, one size for every card of a state) or in the list (a row): its
// marks, its title, its workspace and « Lancer », or the way to its session or its pull request. Its
// click opens its detail, its right click its menu; dragged, it changes state.
import { memo, useState, type MouseEvent, type PointerEvent, type ReactNode } from "react";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { StateGlyph } from "../components/StatusBadge";
import { rowAction } from "../components/Tower";
import { t } from "../i18n";
import type { WorkspaceView } from "../types";
import type { IssueActions } from "./actions";
import { IssueMenu, menuPlace, type MenuPlace } from "./IssueMenu";
import { AssigneeMark, DueMark, LabelLine, PlaceMark, PriorityMark } from "./marks";
import { movesOf } from "./store";
import type { LinearColumnOption, LinearIssueView } from "./types";
import { WorkspaceChip } from "./WorkspaceChip";

export const launchHelp = () =>
  t("La demande s’ouvre dans une nouvelle tâche, à relire et à envoyer. L’issue passe ensuite en In Progress.");

/** Done or canceled: nothing to launch. */
function isClosed(issue: LinearIssueView): boolean {
  return issue.stateKind === "completed" || issue.stateKind === "canceled";
}

export interface IssueProps {
  issue: LinearIssueView;
  workspaces: WorkspaceView[];
  /** Every column, for « Passer en ». */
  options: LinearColumnOption[];
  actions: IssueActions;
  /** Its detail is open. */
  opened: boolean;
  /** Carried by the pointer: its place stays, empty. */
  lifted: boolean;
  onPress: (event: PointerEvent<HTMLElement>, issue: LinearIssueView) => void;
}

/** What a card and a row share: the click, the keys, the menu, the start of a drag. */
function Issue(props: IssueProps & { className: string; children: ReactNode }) {
  const { issue, actions } = props;
  const [menu, setMenu] = useState<MenuPlace | null>(null);
  return (
    <div
      {...rowAction(() => actions.open(issue.id))}
      className={cx(props.className, props.opened && "is-opened", props.lifted && "is-lifted", menu && "has-menu")}
      data-issue={issue.id}
      aria-label={`${issue.identifier}, ${issue.title}`}
      title={issue.title}
      onPointerDown={(event) => props.onPress(event, issue)}
      onContextMenu={(event) => {
        event.preventDefault();
        setMenu(menuPlace(event));
      }}
    >
      {props.children}
      {menu ? (
        <IssueMenu
          issue={issue}
          moves={movesOf(props.options, issue)}
          actions={actions}
          place={menu}
          onClose={() => setMenu(null)}
        />
      ) : null}
    </div>
  );
}

/** The widths left for the labels: a card's at the narrowest column. */
const CARD_ROOM = 252;

export const IssueCard = memo(function IssueCard(props: IssueProps) {
  const { issue } = props;
  const closed = isClosed(issue);
  return (
    <Issue {...props} className={cx("mi-linear-card", closed && "is-closed")}>
      <div className="mi-linear-card-head">
        <PriorityMark priority={issue.priority} label={issue.priorityLabel} />
        <span className="mi-linear-id">{issue.identifier}</span>
        {issue.dueLabel !== null ? <DueMark label={issue.dueLabel} overdue={issue.overdue} /> : null}
        <span className="mi-linear-space" />
        <AssigneeMark person={issue.assignee} />
      </div>
      <div className="mi-linear-card-title">{issue.title}</div>
      <div className="mi-linear-card-marks">
        {issue.labels.length > 0 ? <LabelLine labels={issue.labels} most={3} room={CARD_ROOM} /> : null}
        <PlaceMark issue={issue} />
      </div>
      {closed ? null : (
        <div className="mi-linear-card-foot">
          <WorkspaceChip issue={issue} workspaces={props.workspaces} />
          <span className="mi-linear-space" />
          <IssueAction issue={issue} actions={props.actions} />
        </div>
      )}
    </Issue>
  );
});

/** How much a row can show, by the width of the list. */
export type RowRoom = "tight" | "narrow" | "medium" | "wide";

export const IssueRow = memo(function IssueRow(props: IssueProps & { room: RowRoom }) {
  const { issue, room } = props;
  return (
    <Issue {...props} className={cx("mi-linear-row", isClosed(issue) && "is-closed")}>
      <PriorityMark priority={issue.priority} label={issue.priorityLabel} />
      <span className="mi-linear-id">{issue.identifier}</span>
      <span className="mi-linear-row-title">{issue.title}</span>
      {issue.labels.length > 0 ? (
        <LabelLine labels={issue.labels} most={room === "narrow" || room === "medium" ? 1 : 2} />
      ) : null}
      {room === "wide" ? (
        <span className="mi-linear-row-project">
          <PlaceMark issue={issue} />
        </span>
      ) : null}
      {room === "narrow" || room === "tight" ? null : (
        <span className="mi-linear-row-due">
          {issue.dueLabel !== null ? <DueMark label={issue.dueLabel} overdue={issue.overdue} /> : null}
        </span>
      )}
      <AssigneeMark person={issue.assignee} />
      <span className="mi-linear-row-end">
        <WorkspaceChip issue={issue} workspaces={props.workspaces} />
        <IssueAction issue={issue} actions={props.actions} />
      </span>
    </Issue>
  );
});

/** « Lancer » (in ink under the pointer), or the way to its session or its pull request. */
function IssueAction(props: { issue: LinearIssueView; actions: IssueActions }) {
  const { issue, actions } = props;
  const { sessionId, pullRequestUrl } = issue;
  const own = (run: () => void) => (event: MouseEvent) => {
    event.stopPropagation();
    run();
  };
  if (sessionId !== null)
    return (
      <Button
        size="sm"
        className="mi-linear-action"
        title={t("Ouvrir la session")}
        onClick={own(() => actions.openSession(sessionId))}
      >
        <StateGlyph state={issue.sessionState ?? "idle"} />
        <span className="mi-linear-cut">{issue.statusLabel ?? t("Ouvrir la session")}</span>
      </Button>
    );
  if (pullRequestUrl !== null)
    return (
      <Button
        size="sm"
        className="mi-linear-action"
        title={t("Voir la PR")}
        onClick={own(() => actions.openLink(pullRequestUrl))}
      >
        <StateGlyph state="review" />
        <span className="mi-linear-cut">{issue.statusLabel ?? t("Voir la PR")}</span>
      </Button>
    );
  if (!issue.canLaunch) return null;
  return (
    <Button
      size="sm"
      className="mi-linear-action is-launch"
      title={launchHelp()}
      onClick={own(() => actions.launch(issue))}
    >
      <Icon name="play" size={11} w={1.6} />
      {t("Lancer")}
    </Button>
  );
}
