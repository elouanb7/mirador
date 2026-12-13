// The pieces of the « tour de contrôle » direction (docs/decisions.md, the Mac's ControlTower):
// strips with a state tab and a callsign at the left, boxes of figures ruled like a flight strip,
// sections with a count, keycaps.
import { Fragment, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { t } from "../i18n";
import type { SessionTokensView } from "../types";
import { cx } from "./cx";

/**
 * A workspace's callsign, « COO·TOURNÉES », in mono. `breakable` (a strip's tab): too long for
 * its width, it breaks after « · »; elsewhere it holds one line.
 */
export function Callsign(props: { text: string; breakable?: boolean; className?: string }) {
  const text = props.text || "—";
  if (!props.breakable) return <span className={cx("mi-callsign", props.className)}>{text}</span>;
  return (
    <span className={cx("mi-callsign", props.className)}>
      {text.split("·").map((part, index) => (
        <Fragment key={index}>
          {index > 0 ? (
            <>
              ·<wbr />
            </>
          ) : null}
          {part}
        </Fragment>
      ))}
    </span>
  );
}

/** A callsign in a small chip: `signal-soft` when its workspace waits, sunken otherwise. */
export function CallsignChip(props: { text: string; waiting?: boolean }) {
  return <span className={cx("mi-callsign-chip", props.waiting && "is-waiting")}>{props.text || "—"}</span>;
}

/**
 * A table row that acts on a click, Enter or Space (a `div`: it holds buttons of its own, which
 * stop their click so the row does not act too).
 */
export function rowAction(onActivate: () => void) {
  return {
    role: "button",
    tabIndex: 0,
    onClick: (event: MouseEvent<HTMLElement>) => {
      if (!event.defaultPrevented) onActivate();
    },
    onKeyDown: (event: KeyboardEvent<HTMLElement>) => {
      if (event.target !== event.currentTarget || (event.key !== "Enter" && event.key !== " ")) return;
      event.preventDefault();
      onActivate();
    },
  } as const;
}

/** Keeps a click inside a row's own button or popover from acting on the row. */
export function stopRow(event: MouseEvent<HTMLElement>) {
  event.stopPropagation();
}

/** A shortcut in one keycap, « Ctrl K » (`shortcutText`): one box for the whole shortcut. */
export function KeyCap(props: { text: string; label?: string }) {
  return (
    <kbd className="mi-keycap" aria-label={props.label} aria-hidden={props.label ? undefined : true}>
      {props.text}
    </kbd>
  );
}

/**
 * A section of the control pages: its title, its count in mono, then at the right a quiet line
 * and its pages (« 1–10 sur 43 ‹ › ») when it holds more than one.
 */
export function ControlSection(props: {
  id?: string;
  title: string;
  count?: number | null;
  trailing?: ReactNode;
  pager?: ReactNode;
  children: ReactNode;
}) {
  const headingId = props.id ? `${props.id}-title` : undefined;
  return (
    <section id={props.id} className="mi-tower-section" aria-labelledby={headingId}>
      <div className="mi-tower-head">
        <h2 id={headingId} className="mi-tower-title">
          {props.title}
        </h2>
        {props.count !== undefined && props.count !== null ? (
          <span className="mi-tower-count">{props.count}</span>
        ) : null}
        {props.trailing || props.pager ? (
          <span className="mi-tower-end">
            {props.trailing ? <span className="mi-tower-trailing">{props.trailing}</span> : null}
            {props.pager}
          </span>
        ) : null}
      </div>
      {props.children}
    </section>
  );
}

/** A panel: `panel` with its edge, or glass (« Verre : Aussi le contenu »). */
export function Panel(props: { className?: string; children: ReactNode }) {
  return <div className={cx("mi-panel", props.className)}>{props.children}</div>;
}

export interface MetaItem {
  label: string;
  value: string;
}

/** A session's figures: model, context, tokens, API cost (what the core read). */
export function metaItems(tokens: SessionTokensView | null | undefined): MetaItem[] {
  if (!tokens) return [];
  const items: MetaItem[] = [];
  if (tokens.model) items.push({ label: t("Modèle"), value: tokens.model });
  if (tokens.contextShort) items.push({ label: t("Contexte"), value: tokens.contextShort });
  items.push({ label: t("Tokens"), value: tokens.totalShort });
  items.push({ label: t("Coût API"), value: tokens.costShort });
  return items;
}

/** Figures in ruled boxes, two by row (the `dl` of the mockups). */
export function MetaBoxes(props: { items: MetaItem[]; className?: string }) {
  if (props.items.length === 0) return null;
  return (
    <dl className={cx("mi-meta", props.className)}>
      {props.items.map((item) => (
        <div key={item.label} className="mi-meta-box">
          <dt>{item.label}</dt>
          <dd>{item.value}</dd>
        </div>
      ))}
    </dl>
  );
}

/**
 * A strip: its tab at the left (the callsign at the top, what the strip is at the bottom; in the
 * signal color when something waits for the user, sunken otherwise), its content, and its boxes
 * of figures at the right when the strip is wide enough (the stylesheet hides them below 760 px).
 */
export function Strip(props: {
  callsign: string;
  word?: string;
  tone: "signal" | "quiet";
  /** The floating window's black version. */
  notch?: boolean;
  compact?: boolean;
  meta?: MetaItem[];
  label?: string;
  className?: string;
  children: ReactNode;
}) {
  return (
    <article
      className={cx("mi-strip", props.notch && "mi-strip--notch", props.compact && "is-compact", props.className)}
      aria-label={props.label}
    >
      <div className={cx("mi-strip-tab", `is-${props.tone}`)}>
        <Callsign text={props.callsign} breakable />
        {props.word ? <span className="mi-strip-word">{props.word}</span> : null}
      </div>
      <div className="mi-strip-body">{props.children}</div>
      {props.meta && props.meta.length > 0 ? <MetaBoxes items={props.meta} className="mi-strip-meta" /> : null}
    </article>
  );
}
