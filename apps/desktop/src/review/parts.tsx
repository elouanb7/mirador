// The small pieces « À relire » and « Publier » share.
import { useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { rowAction } from "../components/Tower";
import { t } from "../i18n";
import type { CheckResult } from "./types";

/** « +84 −12 ». */
export function DiffCounts(props: { added: number; removed: number }) {
  if (props.added === 0 && props.removed === 0) return null;
  return (
    <span
      className="mi-chat-diff-counts"
      role="img"
      aria-label={t("{0} lignes ajoutées, {1} supprimées", props.added, props.removed)}
    >
      {props.added > 0 ? <span className="is-added">+{props.added}</span> : null}
      {props.removed > 0 ? <span className="is-removed">−{props.removed}</span> : null}
    </span>
  );
}

const CHECK_ICONS = { passed: "check", failed: "close", unknown: "question" } as const;

/** A check's result as a shape: the words say it too, next to it or in `label`. */
export function CheckGlyph(props: { result: CheckResult; label?: string }) {
  return (
    <span
      className={cx("mi-review-glyph", `is-${props.result}`)}
      role={props.label ? "img" : undefined}
      aria-label={props.label}
      aria-hidden={props.label ? undefined : true}
      title={props.label}
    >
      <Icon name={CHECK_ICONS[props.result]} size={13} w={1.9} />
    </span>
  );
}

/** A line that shows or folds what follows it. */
export function FoldLine(props: { title: string; open: boolean; onToggle: () => void }) {
  return (
    <button type="button" className="mi-review-fold" aria-expanded={props.open} onClick={props.onToggle}>
      <FoldChevron open={props.open} />
      {props.title}
    </button>
  );
}

export function FoldChevron(props: { open: boolean }) {
  return (
    <span className={cx("mi-review-chevron", props.open && "is-open")}>
      <Icon name="chevron" size={12} w={1.8} />
    </span>
  );
}

/** A long text cut to its first lines; a click shows it whole. */
export function FoldingText(props: { text: string; lines: number; quiet?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const [isLong, setLong] = useState(false);
  const [open, setOpen] = useState(false);
  // Only a text that is cut asks for a click.
  useLayoutEffect(() => {
    const element = box.current;
    if (!element || open) return undefined;
    const measure = () => setLong(element.scrollHeight > element.clientHeight + 1);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [props.text, open]);
  const toggle = () => {
    // The end of a selection is not a click.
    if (window.getSelection()?.isCollapsed !== false) setOpen(!open);
  };
  return (
    <div
      ref={box}
      className={cx("mi-review-text", props.quiet && "is-quiet", !open && "is-cut", isLong && "is-foldable")}
      style={{ WebkitLineClamp: open ? undefined : props.lines }}
      {...(isLong
        ? { ...rowAction(toggle), "aria-expanded": open, title: open ? t("Replier") : t("Cliquer pour tout lire") }
        : {})}
    >
      {props.text}
    </div>
  );
}

/** A text field that grows with its lines, from `minLines` to `maxLines`. */
export function GrowingField(props: {
  value: string;
  label: string;
  placeholder?: string;
  minLines?: number;
  maxLines: number;
  disabled?: boolean;
  /** Takes the keyboard as it appears, its caret at the end. */
  takesFocus?: boolean;
  className?: string;
  onChange: (value: string) => void;
  onKeyDown?: (event: KeyboardEvent<HTMLTextAreaElement>) => void;
}) {
  const field = useRef<HTMLTextAreaElement>(null);
  const { value, takesFocus, minLines = 1, maxLines } = props;
  useLayoutEffect(() => {
    const element = field.current;
    if (!element) return undefined;
    let width = -1;
    const fit = () => {
      if (element.clientWidth === width) return;
      width = element.clientWidth;
      const style = getComputedStyle(element);
      const edges = parseFloat(style.paddingTop) + parseFloat(style.paddingBottom);
      const line = parseFloat(style.lineHeight);
      element.style.height = "0";
      const text = element.scrollHeight;
      const most = line * maxLines + edges;
      element.style.height = `${Math.min(Math.max(text, line * minLines + edges), most)}px`;
      element.style.overflowY = text > most + 1 ? "auto" : "hidden";
    };
    fit();
    // Narrower, its lines break elsewhere.
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => observer.disconnect();
  }, [value, minLines, maxLines]);
  useLayoutEffect(() => {
    const element = field.current;
    if (!takesFocus || !element) return;
    element.focus();
    element.setSelectionRange(element.value.length, element.value.length);
  }, [takesFocus]);
  return (
    <textarea
      ref={field}
      className={props.className}
      aria-label={props.label}
      placeholder={props.placeholder}
      value={value}
      disabled={props.disabled}
      onChange={(event) => props.onChange(event.target.value)}
      onKeyDown={props.onKeyDown}
    />
  );
}

/** A quiet name above or before a text. */
export function FieldLabel(props: { children: ReactNode }) {
  return <span className="mi-review-label">{props.children}</span>;
}
