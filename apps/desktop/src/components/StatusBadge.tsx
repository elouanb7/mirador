// The shape of a state, drawn so the shape alone tells it (« tour de contrôle », the Mac's
// `StateGlyph`): « En attente » Mirador's symbol, « L'objectif », in the signal color (a deliberate
// exception to the charter's monochrome logo), « En cours » a ring with one gap in the accent,
// « À relire » a check, « Au repos » a dash, « Erreur » a triangle. Always next to its word in
// lists: the color never speaks alone. Nothing turns or pulses here.
import type { SessionState, SessionTaskState } from "../types";
import { cx } from "./cx";
import { MarkGlyph } from "./Mark";

export function StateGlyph(props: { state: SessionState; className?: string }) {
  const className = cx("mi-glyph", `mi-glyph--${props.state}`, props.className);
  switch (props.state) {
    case "waiting":
      return <MarkGlyph className={className} size={12} />;
    case "running":
      return (
        <svg className={className} width="12" height="12" viewBox="0 0 12 12" fill="none" aria-hidden="true">
          <circle cx="6" cy="6" r="4.5" stroke="currentColor" strokeWidth="1.5" strokeDasharray="20 8.3" />
        </svg>
      );
    case "review":
      return (
        <svg className={className} width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path
            d="M3.5 8.5l3 3 6-7"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );
    case "idle":
      return (
        <span className={className} aria-hidden="true">
          <span className="mi-glyph-dash" />
        </span>
      );
    case "error":
      return (
        <svg className={className} width="12" height="12" viewBox="0 0 16 16" fill="none" aria-hidden="true">
          <path d="M8 2.5 14 13H2Z" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" />
          <path d="M8 6.5v3" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      );
  }
}

/** The state of an agent or a task, in a session's shapes; stopped: a square, lost: a dash. */
export function TaskStateGlyph(props: { state: SessionTaskState }) {
  switch (props.state) {
    case "atWork":
      return <StateGlyph state="running" />;
    case "done":
      return <StateGlyph state="review" />;
    case "failed":
      return <StateGlyph state="error" />;
    case "stopped":
      return (
        <svg className="mi-glyph mi-glyph--stopped" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
          <rect x="2.5" y="2.5" width="7" height="7" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.4" />
        </svg>
      );
    case "lost":
      return <StateGlyph state="idle" />;
  }
}

/** A state's shape and its word, « En attente », in the state's ink. */
export function StateLabel(props: { state: SessionState; label: string; className?: string }) {
  return (
    <span className={cx("mi-state", `mi-state--${props.state}`, props.className)}>
      <StateGlyph state={props.state} />
      <span className="mi-state-word">{props.label}</span>
    </span>
  );
}

/** The count of what waits, in the sidebar: a figure in `signal-text`, only when something waits. */
export function SignalCount(props: { count: number; label: string }) {
  return (
    <span className="mi-side-signal" aria-label={props.label}>
      {props.count}
    </span>
  );
}
