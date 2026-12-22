// A list of choices under a button (the Mac's ChoiceMenu.swift): the filters of the Linear page
// (several at once), an issue's workspace, priority or person, the account and the models of
// « Clés API ». Its field, when there is much to choose from, filters them; ↑ ↓ move, ↩ picks,
// Échap closes.
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Button } from "./Button";
import { cx } from "./cx";
import { Icon } from "./Icon";
import { useAnchoredPopover } from "./TagPicker";
import { t } from "../i18n";
import "../styles/choices.css";

export interface Choice {
  id: string;
  title: string;
  /** Under the title. */
  note?: string;
  /** At the right, quiet: a team's key, when a workspace was last used. */
  detail?: string | null;
  mono?: boolean;
  mark?: ReactNode;
  selected?: boolean;
}

export interface ChoiceSection {
  title?: string | null;
  choices: Choice[];
}

/** More than this, and a field finds one. */
const SEARCHES_FROM = 8;

function folded(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

/** `words` is in `text`, case and accents aside. */
export function holds(text: string | null | undefined, words: string): boolean {
  return Boolean(text) && folded(text ?? "").includes(folded(words.trim()));
}

/** The choices holding `words`; a section left empty goes. */
function matching(sections: ChoiceSection[], words: string): ChoiceSection[] {
  if (words.trim() === "") return sections;
  // « openai mini »: each word, wherever the row says it.
  const each = words.split(/\s+/).filter(Boolean);
  return sections
    .map((section) => ({
      ...section,
      choices: section.choices.filter((c) =>
        each.every((word) => holds(c.title, word) || holds(c.detail, word) || holds(section.title, word)),
      ),
    }))
    .filter((section) => section.choices.length > 0);
}

export function ChoicesButton(props: {
  /** Draws the button. */
  trigger: (open: boolean, toggle: () => void) => ReactNode;
  /** The bubble's title; also its name when `titled` is false. */
  title: string;
  titled?: boolean;
  /** « Tout afficher », at the right of the title: shown while it undoes something. */
  clear?: { label: string; enabled: boolean; run: () => void };
  sections: ChoiceSection[];
  /** In place of the list: it is asked for, or did not come. */
  notice?: ReactNode;
  /** Filters `sections` itself, instead of by their words. */
  find?: (words: string) => ChoiceSection[];
  /** The field's words; « Rechercher » by default, shown from eight choices. */
  placeholder?: string;
  /** Under an empty search. */
  nothing?: (words: string) => string;
  /** Ticks several: checkboxes, and the bubble stays. */
  several?: boolean;
  width?: number;
  align?: "start" | "end";
  className?: string;
  onChoose: (id: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLSpanElement>(null);
  const toggle = () => setOpen(!open);
  // In a card, whose own click opens it: a click here (or in the bubble, a portal) is not the card's.
  const own = (event: { stopPropagation: () => void }) => event.stopPropagation();
  return (
    <>
      <span ref={anchor} className={cx("mi-choices", props.className)} onClick={own} onPointerDown={own}>
        {props.trigger(open, toggle)}
      </span>
      {open ? (
        <div onClick={own} onPointerDown={own} onContextMenu={own} style={{ display: "contents" }}>
          <Choices {...props} anchor={anchor} onClose={() => setOpen(false)} />
        </div>
      ) : null}
    </>
  );
}

function Choices(
  props: Parameters<typeof ChoicesButton>[0] & { anchor: React.RefObject<HTMLSpanElement | null>; onClose: () => void },
) {
  const { anchor, onClose, several = false } = props;
  const [words, setWords] = useState("");
  const [at, setAt] = useState<number | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const listId = useId();
  const place = useAnchoredPopover(true, anchor, box, onClose, props.align);

  const total = props.sections.reduce((count, section) => count + section.choices.length, 0);
  const searches = !props.notice && (Boolean(props.find) || total >= SEARCHES_FROM);
  const sections = props.find ? props.find(words) : matching(props.sections, words);
  const flat = useMemo(() => sections.flatMap((section) => section.choices), [sections]);
  // At rest, the one chosen; nothing in a list of boxes, until ↓ or a search.
  const rest = words
    ? 0
    : several
      ? null
      : Math.max(
          0,
          flat.findIndex((choice) => choice.selected),
        );
  const active = at === null ? rest : Math.min(at, flat.length - 1);

  // Placed first: focused before, the field would scroll the page to where the bubble is not yet.
  const isPlaced = place !== null;
  useEffect(() => {
    if (isPlaced) (field.current ?? list.current)?.focus({ preventScroll: true });
    // Again once a list asked for has come, with its field.
  }, [isPlaced, searches]);
  useEffect(() => {
    list.current?.querySelector(".is-active")?.scrollIntoView({ block: "nearest" });
  }, [active, isPlaced]);

  const choose = (choice: Choice) => {
    if (!several) {
      onClose();
      anchor.current?.querySelector<HTMLElement>("button")?.focus({ preventScroll: true });
    }
    props.onChoose(choice.id);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing || (event.target as HTMLElement).closest("button")) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      if (flat.length === 0) return;
      const step = event.key === "ArrowDown" ? 1 : -1;
      setAt(active === null ? (step > 0 ? 0 : flat.length - 1) : (active + step + flat.length) % flat.length);
    } else if (event.key === "Enter" || (event.key === " " && event.target === list.current)) {
      event.preventDefault();
      if (active !== null && flat[active]) choose(flat[active]);
    } else if (event.key === "Tab") {
      onClose();
    }
  };

  let index = -1;
  return createPortal(
    <div
      ref={box}
      className="mi-root mi-popover mi-choices-bubble"
      role="dialog"
      aria-label={props.title}
      style={{
        width: props.width ?? 280,
        visibility: isPlaced ? undefined : "hidden",
        ...(place ?? { top: 0, left: 0 }),
      }}
      onKeyDown={onKeyDown}
    >
      {props.titled === false ? null : (
        <div className="mi-choices-bubble-head">
          <span className="mi-choices-bubble-title">{props.title}</span>
          {props.clear?.enabled ? (
            <Button size="sm" variant="quiet" onClick={props.clear.run}>
              {props.clear.label}
            </Button>
          ) : null}
        </div>
      )}
      {searches ? (
        <label className="mi-tag-search mi-choices-bubble-field">
          <Icon name="search" size={12} />
          <input
            ref={field}
            value={words}
            placeholder={props.placeholder ?? t("Rechercher")}
            aria-label={props.placeholder ?? t("Rechercher")}
            role="combobox"
            aria-expanded="true"
            aria-controls={listId}
            aria-activedescendant={active === null ? undefined : `${listId}-${active}`}
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => {
              setWords(event.target.value);
              setAt(null);
            }}
          />
        </label>
      ) : null}
      <div
        ref={list}
        id={listId}
        className="mi-choices-bubble-list"
        role="listbox"
        aria-label={props.title}
        aria-multiselectable={several || undefined}
        aria-activedescendant={active === null ? undefined : `${listId}-${active}`}
        tabIndex={searches ? undefined : -1}
      >
        {props.notice ? (
          <div className="mi-choices-bubble-notice">{props.notice}</div>
        ) : flat.length === 0 ? (
          <div className="mi-choices-bubble-nothing">{props.nothing?.(words) ?? t("Aucun résultat")}</div>
        ) : null}
        {sections.map((section, sectionIndex) => (
          <div key={sectionIndex} role="group" aria-label={section.title ?? undefined}>
            {section.title ? <div className="mi-choices-bubble-section">{section.title}</div> : null}
            {section.choices.map((choice) => {
              index += 1;
              const own = index;
              return (
                <div
                  key={choice.id}
                  id={`${listId}-${own}`}
                  role="option"
                  aria-selected={Boolean(choice.selected)}
                  className={cx("mi-choice", own === active && "is-active")}
                  onMouseMove={() => (own === active ? undefined : setAt(own))}
                  // The field keeps the keyboard.
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => choose(choice)}
                >
                  {several ? (
                    <span className={cx("mi-choice-box", choice.selected && "is-on")}>
                      {choice.selected ? <Icon name="check" size={10} w={2.4} /> : null}
                    </span>
                  ) : null}
                  {choice.mark ? <span className="mi-choice-mark">{choice.mark}</span> : null}
                  <span className="mi-choice-words">
                    <span className="mi-choice-cut">{choice.title}</span>
                    {choice.note ? <span className="mi-choice-note mi-choice-cut">{choice.note}</span> : null}
                  </span>
                  {!several && choice.selected ? (
                    <Icon name="check" size={12} w={2} className="mi-choice-check" />
                  ) : choice.detail ? (
                    <span className={cx("mi-choice-detail", choice.mono && "is-mono")}>{choice.detail}</span>
                  ) : null}
                </div>
              );
            })}
          </div>
        ))}
      </div>
    </div>,
    document.body,
  );
}
