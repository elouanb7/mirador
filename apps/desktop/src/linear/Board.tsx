// The issues, a column per state: side by side on the board, one under the other in the list. A
// card (or a row) carried over a state its team has changes state; « Passer en », in its menu and in
// its detail, does the same.
import { memo, useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Busy } from "../components/Layout";
import { t } from "../i18n";
import type { WorkspaceView } from "../types";
import type { IssueActions } from "./actions";
import { linearApi } from "./api";
import { IssueCard, IssueRow, type IssueProps, type RowRoom } from "./IssueCard";
import { StateMark, tint } from "./marks";
import { toggleColumn } from "./store";
import type { LinearBoardView, LinearColumnView } from "./types";
import { useIssueDrag, type IssueDrag } from "./useIssueDrag";

interface ViewProps {
  board: LinearBoardView;
  workspaces: WorkspaceView[];
  /** The issue whose detail is open. */
  opened: string | null;
  actions: IssueActions;
}

export function Board(props: ViewProps) {
  const scroller = useRef<HTMLDivElement>(null);
  const { drag, onPress } = useIssueDrag({ scroller, axis: "x", onMove: props.actions.move });
  return (
    <div ref={scroller} className="mi-linear-board">
      {props.board.columns.map((column) => (
        <section
          key={column.key}
          {...dropZone(column, drag)}
          className={cx("mi-linear-column", dropClass(column, drag))}
          aria-label={column.title}
        >
          <ColumnHead column={column} />
          <DropNote column={column} drag={drag} />
          <div className="mi-linear-cards">
            <Issues
              {...props}
              column={column}
              drag={drag}
              onPress={onPress}
              draw={(issue) => <IssueCard key={issue.issue.id} {...issue} />}
            />
          </div>
        </section>
      ))}
    </div>
  );
}

/** The same issues in rows; the page scrolls, its filters (`head`) with them. */
export function List(props: ViewProps & { scroller: RefObject<HTMLElement | null> }) {
  const { drag, onPress } = useIssueDrag({ scroller: props.scroller, axis: "y", onMove: props.actions.move });
  const list = useRef<HTMLDivElement>(null);
  const room = useRoom(list);
  return (
    <div ref={list} className={cx("mi-linear-list", `is-${room}`)}>
      {props.board.columns.map((column) => (
        <section
          key={column.key}
          {...dropZone(column, drag)}
          className={cx("mi-linear-group", dropClass(column, drag))}
          aria-label={column.title}
        >
          <ColumnHead column={column} />
          <DropNote column={column} drag={drag} />
          <Issues
            {...props}
            column={column}
            drag={drag}
            onPress={onPress}
            draw={(issue) => <IssueRow key={issue.issue.id} {...issue} room={room} />}
          />
        </section>
      ))}
    </div>
  );
}

function useRoom(list: RefObject<HTMLElement | null>): RowRoom {
  const [room, setRoom] = useState<RowRoom>("medium");
  useEffect(() => {
    const node = list.current;
    if (!node) return undefined;
    const observer = new ResizeObserver(([entry]) => {
      const { width } = entry.contentRect;
      setRoom(width >= 1080 ? "wide" : width >= 820 ? "medium" : width >= 660 ? "narrow" : "tight");
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [list]);
  return room;
}

// MARK: - What the board and the list share

function dropZone(column: LinearColumnView, drag: IssueDrag | null) {
  return {
    "data-column": column.key,
    style: tint(column.color),
    "aria-dropeffect": drag ? ("move" as const) : undefined,
  };
}

function dropClass(column: LinearColumnView, drag: IssueDrag | null): string | undefined {
  if (drag?.over !== column.key) return undefined;
  return drag.accepted ? "is-over" : "is-refused";
}

/** Over a state the issue's team does not have. */
function DropNote(props: { column: LinearColumnView; drag: IssueDrag | null }) {
  const { drag } = props;
  if (drag?.over !== props.column.key || drag.accepted) return null;
  return <div className="mi-linear-refusal">{t("État absent de cette équipe")}</div>;
}

/** A state's mark, its name, how many issues are read (« 50+ » while Linear has more). */
const ColumnHead = memo(function ColumnHead(props: { column: LinearColumnView }) {
  const { column } = props;
  return (
    <header className="mi-linear-head">
      <StateMark kind={column.kind} color={column.color} size={15} />
      <h2 className="mi-linear-head-title mi-linear-cut">{column.title}</h2>
      <span className="mi-linear-count">
        {column.issues.length}
        {column.more ? "+" : ""}
      </span>
      <button
        type="button"
        className="mi-linear-icon-button mi-linear-hide"
        aria-label={t("Masquer la colonne")}
        title={t("Masquer la colonne")}
        onClick={() => toggleColumn(column.key)}
      >
        <Icon name="hide" size={14} w={1.4} />
      </button>
    </header>
  );
});

function Issues(
  props: ViewProps & {
    column: LinearColumnView;
    drag: IssueDrag | null;
    onPress: IssueProps["onPress"];
    draw: (issue: IssueProps) => ReactNode;
  },
) {
  const { column } = props;
  return (
    <>
      {column.issues.length === 0 ? (
        <div className="mi-linear-empty-column">
          {column.loading ? <Busy /> : null}
          {column.emptyLabel}
        </div>
      ) : null}
      {column.issues.map((issue) =>
        props.draw({
          issue,
          workspaces: props.workspaces,
          options: props.board.columnOptions,
          actions: props.actions,
          opened: props.opened === issue.id,
          lifted: props.drag?.issueId === issue.id,
          onPress: props.onPress,
        }),
      )}
      {column.more && column.issues.length > 0 ? <More column={column} /> : null}
    </>
  );
}

/** The end of a column with more issues in Linear: its next page is read once it shows. */
function More(props: { column: LinearColumnView }) {
  const { key, loading, issues } = props.column;
  const row = useRef<HTMLDivElement>(null);
  // Asked once for each length: Linear unreachable, « Voir plus » asks again.
  const [asked, setAsked] = useState(0);
  const count = issues.length;
  useEffect(() => {
    const node = row.current;
    if (!node || loading || asked === count) return undefined;
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      setAsked(count);
      void linearApi.loadMore(key).catch(() => undefined);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [key, loading, asked, count]);
  return (
    <div ref={row} className="mi-linear-more">
      {loading ? (
        <>
          <Busy />
          {t("Lecture…")}
        </>
      ) : (
        <Button size="sm" variant="quiet" onClick={() => void linearApi.loadMore(key).catch(() => undefined)}>
          {t("Voir plus")}
        </Button>
      )}
    </div>
  );
}
