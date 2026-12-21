// Linear's marks, drawn: a state, a priority, who has an issue, when it is due, its labels, its
// project (the Mac's Linear/LinearCard.swift). Linear's colours come with its data, as `--tint`.
import type { CSSProperties } from "react";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { t } from "../i18n";
import type { LinearIssueView, LinearLabel, LinearPerson, LinearPriority, LinearStateKind } from "./types";

const HEX = /^#[0-9a-f]{6}$/i;

/** The colour as a style; anything but `#rrggbb` stays the ink the CSS falls back to. */
export function tint(color: string | null): CSSProperties | undefined {
  return color && HEX.test(color) ? ({ "--tint": color } as CSSProperties) : undefined;
}

/** Linear's pale greys and yellows barely show on white: the CSS darkens them there. */
function isPale(color: string): boolean {
  if (!HEX.test(color)) return false;
  const [red, green, blue] = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16) / 255);
  return 0.299 * red + 0.587 * green + 0.114 * blue > 0.62;
}

/**
 * A kind of state: dashed for the backlog, empty to do, half full under way, a check once done, a
 * cross when canceled.
 */
export function StateMark(props: { kind: LinearStateKind; color: string; size?: number }) {
  const { kind } = props;
  const size = props.size ?? 14;
  const isFull = kind === "completed" || kind === "canceled";
  return (
    <svg
      className={cx("mi-linear-state", isPale(props.color) && "is-pale")}
      style={tint(props.color)}
      width={size}
      height={size}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {isFull ? (
        <circle cx="8" cy="8" r="6.9" fill="currentColor" stroke="none" />
      ) : (
        <circle cx="8" cy="8" r="6" strokeDasharray={kind === "backlog" ? "1.6 3.112" : undefined} />
      )}
      {kind === "started" ? <path d="M8 2a6 6 0 0 0 0 12Z" fill="currentColor" stroke="none" /> : null}
      {kind === "completed" ? <path className="mi-linear-state-cut" d="M5 8.3 7.2 10.5 11 5.9" /> : null}
      {kind === "canceled" ? <path className="mi-linear-state-cut" d="M5.8 5.8l4.4 4.4M10.2 5.8l-4.4 4.4" /> : null}
      {kind === "triage" ? <path d="M5.2 8h5.6M9 6.2 10.8 8 9 9.8M7 6.2 5.2 8 7 9.8" strokeWidth="1.3" /> : null}
    </svg>
  );
}

const LEVELS: Record<LinearPriority, number> = { none: 0, urgent: 0, low: 1, medium: 2, high: 3 };

/** As Linear draws it: bars, « ! » when urgent, dashes without one. */
export function PriorityMark(props: { priority: LinearPriority; label: string | null; quiet?: boolean }) {
  const { priority } = props;
  const words = props.label ? t("Priorité {0}", props.label) : t("Sans priorité");
  return (
    <span
      className={cx("mi-linear-priority", `is-${priority}`)}
      role={props.quiet ? undefined : "img"}
      aria-hidden={props.quiet || undefined}
      aria-label={props.quiet ? undefined : words}
      title={props.quiet ? undefined : words}
    >
      <svg width="14" height="14" viewBox="0 0 14 14" fill="currentColor" aria-hidden="true">
        {priority === "urgent" ? (
          <>
            <rect width="14" height="14" rx="3.5" />
            <path className="mi-linear-priority-cut" d="M6 3h2l-.35 5h-1.3ZM7 9.2a1 1 0 1 1 0 2a1 1 0 1 1 0-2Z" />
          </>
        ) : priority === "none" ? (
          [1, 5.5, 10].map((x) => <rect key={x} x={x} y="6.25" width="3" height="1.5" rx="0.75" opacity="0.6" />)
        ) : (
          [0, 1, 2].map((bar) => (
            <rect
              key={bar}
              className={bar < LEVELS[priority] ? undefined : "is-off"}
              x={1 + bar * 4.5}
              y={9 - bar * 3}
              width="3"
              height={4 + bar * 3}
              rx="1"
            />
          ))
        )}
      </svg>
    </span>
  );
}

/** Their initials on grey: Linear's colours for people say nothing. */
export function Initials(props: { initials: string; size: number }) {
  return (
    <span
      className="mi-linear-initials"
      style={{ width: props.size, height: props.size, fontSize: props.size * 0.42 }}
      aria-hidden="true"
    >
      {props.initials}
    </span>
  );
}

/** Who an issue is assigned to; an empty ring for nobody. */
export function AssigneeMark(props: { person: LinearPerson | null; size?: number; quiet?: boolean }) {
  const { person } = props;
  const size = props.size ?? 20;
  const words = person ? t("Assignée à {0}", person.name) : t("Sans assignation");
  return (
    <span
      className="mi-linear-assignee"
      role={props.quiet ? undefined : "img"}
      aria-hidden={props.quiet || undefined}
      aria-label={props.quiet ? undefined : words}
      title={props.quiet ? undefined : words}
    >
      {person ? (
        <Initials initials={person.initials} size={size} />
      ) : (
        <span className="mi-linear-nobody" style={{ width: size, height: size }}>
          <Icon name="person" size={Math.round(size * 0.56)} w={1.8} />
        </span>
      )}
    </span>
  );
}

/** When an issue is due; late, in red. */
export function DueMark(props: { label: string; overdue: boolean }) {
  return (
    <span className={cx("mi-linear-due", props.overdue && "is-late")} title={props.label}>
      <Icon name="calendar" size={12} w={1.5} />
      <span className="mi-linear-cut">{props.label}</span>
    </span>
  );
}

export function LabelChip(props: { label: LinearLabel; large?: boolean }) {
  return (
    <span className={cx("mi-linear-label", props.large && "is-large")} style={tint(props.label.color)}>
      <span className="mi-linear-dot" />
      <span className="mi-linear-cut">{props.label.name}</span>
    </span>
  );
}

let ruler: CanvasRenderingContext2D | null | undefined;

/** The width of a chip, without laying it out: a board has hundreds of them. */
function chipWidth(name: string): number {
  ruler ??= document.createElement("canvas").getContext("2d");
  if (!ruler) return name.length * 6 + 24;
  ruler.font = "500 11px system-ui, sans-serif";
  return ruler.measureText(name).width + 25;
}

/** How many of the first `most` labels hold in `room`, with « +2 » after them; one at least. */
function fitting(labels: LinearLabel[], most: number, room: number): number {
  const gap = 4;
  let used = 0;
  let count = 0;
  for (const label of labels.slice(0, most)) {
    used += chipWidth(label.name) + (count > 0 ? gap : 0);
    const rest = labels.length - count - 1;
    if (used + (rest > 0 ? gap + 18 : 0) > room) break;
    count += 1;
  }
  return Math.max(1, count);
}

/** At most `most` labels on one line (those that hold in `room` pixels), then « +2 ». */
export function LabelLine(props: { labels: LinearLabel[]; most: number; room?: number }) {
  const most = props.room ? fitting(props.labels, props.most, props.room) : props.most;
  const left = props.labels.length - most;
  return (
    <span className="mi-linear-labels" title={props.labels.map((label) => label.name).join(", ")}>
      {props.labels.slice(0, most).map((label) => (
        <LabelChip key={label.name} label={label} />
      ))}
      {left > 0 ? <span className="mi-linear-more-labels">+{left}</span> : null}
    </span>
  );
}

/** The project of an issue; its team without one. */
export function PlaceMark(props: { issue: LinearIssueView }) {
  const { issue } = props;
  const [name, color] = issue.projectName ? [issue.projectName, issue.projectColor] : [issue.teamName, issue.teamColor];
  return (
    <span className="mi-linear-place" title={name}>
      <span className="mi-linear-dot" style={tint(color)} />
      <span className="mi-linear-cut">{name}</span>
    </span>
  );
}
