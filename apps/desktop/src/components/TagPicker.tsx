// The tags of a workspace (the user's own categories: « Freelance », « Perso »): its chips, each
// with a « × », and the tag picker, a bubble under a button. Its field filters the tags in use or
// names a new one; each tag shows a tick when the workspace carries it and how many workspaces
// do; « Créer « X » » adds the name typed when no tag has it. A click or ↩ tags or untags the
// workspace at once; ↑ ↓ move, Échap closes. The core filters and words the list at each key
// (`api.tagQuery`) and writes the tags; its new state brings them back here.
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import { api, errorText } from "../api";
import { t } from "../i18n";
import type { TagQueryView, TagView, WorkspaceView } from "../types";
import { cx } from "./cx";
import { Icon } from "./Icon";
import "../styles/tags.css";

// MARK: - Comparing tags

/** Case and accents aside, as the core compares them. */
function folded(tag: string): string {
  return tag.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().trim();
}

export function sameTag(a: string, b: string): boolean {
  return folded(a) === folded(b);
}

export function hasTag(tags: string[], tag: string): boolean {
  return tags.some((own) => sameTag(own, tag));
}

/** `tags` without `tag`, whatever its case or accents. */
export function withoutTag(tags: string[], tag: string): string[] {
  return tags.filter((own) => !sameTag(own, tag));
}

/** Every tag of the lists, one spelling each (the first met). */
export function mergedTags(...lists: string[][]): string[] {
  const kept: string[] = [];
  for (const tag of lists.flat()) if (!hasTag(kept, tag)) kept.push(tag);
  return kept;
}

// MARK: - A bubble under a button

const MARGIN = 8;

/**
 * A bubble on the body, under `anchor`: its left edge on the anchor's (its right edge with
 * `end`), kept inside the window, above the anchor when there is no room below; placed again
 * when its size changes. A click elsewhere, Escape (returning to the anchor), a scroll outside
 * it or a resize closes it.
 */
export function useAnchoredPopover(
  open: boolean,
  anchor: RefObject<HTMLElement | null>,
  popover: RefObject<HTMLElement | null>,
  onClose: () => void,
  align: "start" | "end" = "start",
): { top: number; left: number } | null {
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);
  const close = useRef(onClose);
  close.current = onClose;

  useLayoutEffect(() => {
    if (!open) {
      setPosition(null);
      return undefined;
    }
    const place = () => {
      const box = anchor.current?.getBoundingClientRect();
      const node = popover.current;
      if (!box || !node) return;
      const width = node.offsetWidth;
      const height = node.offsetHeight;
      const wanted = align === "end" ? box.right - width : box.left;
      const left = Math.max(MARGIN, Math.min(wanted, window.innerWidth - width - MARGIN));
      const below = box.bottom + 6;
      const top = below + height > window.innerHeight - MARGIN ? Math.max(MARGIN, box.top - 6 - height) : below;
      setPosition((now) => (now && now.top === top && now.left === left ? now : { top, left }));
    };
    place();
    const observer = new ResizeObserver(place);
    if (popover.current) observer.observe(popover.current);
    return () => observer.disconnect();
  }, [open, anchor, popover, align]);

  useEffect(() => {
    if (!open) return undefined;
    const outside = (event: MouseEvent) => {
      const target = event.target as Node;
      if (!anchor.current?.contains(target) && !popover.current?.contains(target)) close.current();
    };
    // Before anything else: Escape closes the bubble only (not the chat, not a dialog).
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      event.preventDefault();
      close.current();
      anchor.current?.querySelector<HTMLElement>("button, [tabindex]")?.focus();
    };
    const scroll = (event: Event) => {
      if (!popover.current?.contains(event.target as Node)) close.current();
    };
    const resize = () => close.current();
    window.addEventListener("mousedown", outside);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("scroll", scroll, true);
    window.addEventListener("resize", resize);
    return () => {
      window.removeEventListener("mousedown", outside);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("scroll", scroll, true);
      window.removeEventListener("resize", resize);
    };
  }, [open, anchor, popover]);

  return position;
}

// MARK: - Chips

/**
 * The workspace's tags, small capsules; with `onRemove`, each has its « × ». In a clickable row,
 * the « × » stays its own.
 */
export function TagChips(props: { tags: string[]; onRemove?: (tag: string) => void }) {
  const { onRemove } = props;
  if (props.tags.length === 0) return null;
  return (
    <span className="mi-tag-chips" role="list" aria-label={t("Tags : {0}", props.tags.join(", "))}>
      {props.tags.map((tag) => (
        <span key={tag} className={cx("mi-tag-chip", onRemove && "has-remove")} role="listitem">
          <span className="mi-tag-chip-name">{tag}</span>
          {onRemove ? (
            <button
              type="button"
              className="mi-tag-chip-remove"
              title={t("Retirer le tag")}
              aria-label={t("Retirer {0}", tag)}
              onClick={(event) => {
                event.stopPropagation();
                onRemove(tag);
              }}
            >
              <Icon name="close" size={9} w={2.2} />
            </button>
          ) : null}
        </span>
      ))}
    </span>
  );
}

// MARK: - The picker

/** Wide enough for « Rechercher ou créer un tag » and a long tag. */
const PICKER_WIDTH = 260;

/**
 * A button (drawn by `trigger`) that opens the tag picker of `workspace` under it. In a clickable
 * row (`inRow`), its clicks and keys stay on it and in the bubble: the row does not act.
 */
export function TagPickerButton(props: {
  workspace: WorkspaceView;
  onError: (message: string) => void;
  inRow?: boolean;
  /** Draws the button; `toggle` opens or closes the picker. */
  trigger: (open: boolean, toggle: () => void) => ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const anchor = useRef<HTMLSpanElement>(null);
  const close = useCallback(() => setOpen(false), []);
  const stop = (event: { stopPropagation: () => void }) => {
    if (props.inRow) event.stopPropagation();
  };
  return (
    <>
      <span ref={anchor} className="mi-tag-anchor" onClick={stop} onKeyDown={stop}>
        {props.trigger(open, () => setOpen(!open))}
      </span>
      {open ? <TagPicker workspace={props.workspace} anchor={anchor} onError={props.onError} onClose={close} /> : null}
    </>
  );
}

/** A line of the list: a tag of the workspace or not, or « Créer « X » ». */
type PickerRow =
  | { kind: "tag"; name: string; chosen: boolean; disabled: boolean }
  | { kind: "create"; name: string; label: string; disabled: boolean };

function pickerRows(result: TagQueryView | null): PickerRow[] {
  if (!result) return [];
  const rows: PickerRow[] = result.items.map((item) => ({
    kind: "tag",
    name: item.name,
    chosen: item.chosen,
    // A full workspace can still drop a tag, not take one.
    disabled: result.full && !item.chosen,
  }));
  if (result.create !== null) {
    rows.push({
      kind: "create",
      name: result.create,
      label: result.createLabel ?? result.create,
      disabled: result.full,
    });
  }
  return rows;
}

/** The first row that can act from `from`, going by `step`; -1 when none. */
function nextEnabled(rows: PickerRow[], from: number, step: 1 | -1): number {
  for (let index = from; index >= 0 && index < rows.length; index += step) {
    if (!rows[index].disabled) return index;
  }
  return -1;
}

/** The bubble: the field, the tags, « Créer « X » », and why nothing more can be added. */
export function TagPicker(props: {
  workspace: WorkspaceView;
  anchor: RefObject<HTMLElement | null>;
  onError: (message: string) => void;
  onClose: () => void;
}) {
  const { workspace, onError } = props;
  const popover = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const position = useAnchoredPopover(true, props.anchor, popover, props.onClose);
  const [query, setQuery] = useState("");
  /** The tags in use, with how many workspaces carry each. */
  const [known, setKnown] = useState<TagView[]>([]);
  /** The workspace's tags: those just clicked until the core's state carries them. */
  const [chosen, setChosen] = useState<string[]>(workspace.tags);
  const [result, setResult] = useState<TagQueryView | null>(null);
  const [highlight, setHighlight] = useState(-1);
  /** The text the highlight was placed for: a new one puts it on the first row again. */
  const placedFor = useRef<string | null>(null);
  const tagsKey = JSON.stringify(workspace.tags);

  // The core's state, once it carries the workspace's tags.
  useEffect(() => setChosen(workspace.tags), [tagsKey]);

  // The tags in use: when the bubble opens, again when this workspace's tags change.
  useEffect(() => {
    let current = true;
    api
      .workspaceTags()
      .then((tags) => {
        if (current) setKnown(tags);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [tagsKey]);

  const all = useMemo(
    () =>
      mergedTags(
        known.map((tag) => tag.name),
        chosen,
      ),
    [known, chosen],
  );

  // The core's list for what is typed (quick: at each key).
  useEffect(() => {
    let current = true;
    api
      .tagQuery(query, all, chosen)
      .then((next) => {
        if (!current) return;
        setResult(next);
        if (placedFor.current !== query) {
          placedFor.current = query;
          setHighlight(query.trim() === "" ? -1 : nextEnabled(pickerRows(next), 0, 1));
        }
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [query, all, chosen]);

  const rows = pickerRows(result);
  const active = highlight < rows.length ? highlight : -1;

  // The highlighted row stays in sight as ↑ ↓ move it (the list scrolls, not the page).
  useEffect(() => {
    const box = list.current;
    const row = box?.querySelector<HTMLElement>(`[data-index="${active}"]`);
    if (!box || !row) return;
    if (row.offsetTop < box.scrollTop) box.scrollTop = row.offsetTop;
    else if (row.offsetTop + row.offsetHeight > box.scrollTop + box.clientHeight) {
      box.scrollTop = row.offsetTop + row.offsetHeight - box.clientHeight;
    }
  }, [active]);

  const write = (next: string[]) => {
    setChosen(next);
    api.setWorkspaceTags(workspace.id, next).catch((error) => {
      setChosen(workspace.tags);
      onError(errorText(error));
    });
  };

  const act = (row: PickerRow | undefined) => {
    if (!row || row.disabled) return;
    if (row.kind === "create") {
      write([...chosen, row.name]);
      setQuery("");
    } else {
      write(row.chosen ? withoutTag(chosen, row.name) : [...chosen, row.name]);
    }
  };

  const move = (step: 1 | -1) =>
    setHighlight((now) => {
      const at = now < rows.length ? now : -1;
      const from = at === -1 ? (step === 1 ? 0 : rows.length - 1) : at + step;
      const next = nextEnabled(rows, from, step);
      return next === -1 ? at : next;
    });

  const countOf = (name: string) => known.find((tag) => sameTag(tag.name, name));
  const optionId = (index: number) => `mi-tag-option-${workspace.id}-${index}`;
  const listId = `mi-tag-list-${workspace.id}`;

  return createPortal(
    <div
      ref={popover}
      className="mi-root mi-popover mi-tag-picker"
      role="dialog"
      aria-label={t("Tags du workspace")}
      // React carries a portal's events to the row behind the button: they stop here.
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => event.stopPropagation()}
      style={{
        width: PICKER_WIDTH,
        top: position?.top ?? 0,
        left: position?.left ?? 0,
        visibility: position ? "visible" : "hidden",
      }}
    >
      <label className="mi-tag-search">
        <Icon name="search" size={13} w={1.5} />
        <input
          autoFocus
          value={query}
          placeholder={t("Rechercher ou créer un tag")}
          aria-label={t("Rechercher ou créer un tag")}
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-activedescendant={active === -1 ? undefined : optionId(active)}
          spellCheck={false}
          autoComplete="off"
          onChange={(event) => setQuery(event.target.value)}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (event.key === "ArrowDown") {
              event.preventDefault();
              move(1);
            } else if (event.key === "ArrowUp") {
              event.preventDefault();
              move(-1);
            } else if (event.key === "Enter") {
              event.preventDefault();
              act(rows[active]);
            }
          }}
        />
      </label>
      {rows.length > 0 ? (
        <div ref={list} id={listId} className="mi-tag-list" role="listbox" aria-multiselectable="true">
          {rows.map((row, index) => {
            const common = {
              id: optionId(index),
              "data-index": index,
              role: "option",
              tabIndex: -1,
              "aria-disabled": row.disabled || undefined,
              className: cx(
                "mi-tag-option",
                row.kind === "create" && "is-create",
                index === active && "is-highlighted",
                row.disabled && "is-disabled",
              ),
              // The field keeps the focus: ↑ ↓ and ↩ go on working after a click.
              onMouseDown: (event: { preventDefault: () => void }) => event.preventDefault(),
              onMouseMove: () => {
                if (!row.disabled && index !== active) setHighlight(index);
              },
              onClick: () => act(row),
            } as const;
            if (row.kind === "create") {
              return (
                <div key="create" {...common} aria-selected={false}>
                  <span className="mi-tag-option-mark">
                    <Icon name="plus" size={12} w={1.8} />
                  </span>
                  <span className="mi-tag-option-name">{row.label}</span>
                </div>
              );
            }
            const tag = countOf(row.name);
            return (
              <div key={row.name} {...common} aria-selected={row.chosen}>
                <span className="mi-tag-option-mark">{row.chosen ? <Icon name="check" size={12} w={2} /> : null}</span>
                <span className="mi-tag-option-name">{row.name}</span>
                {tag ? (
                  <span className="mi-tag-option-count" title={tag.countLabel} aria-label={tag.countLabel}>
                    {tag.count}
                  </span>
                ) : null}
              </div>
            );
          })}
        </div>
      ) : result ? (
        <p className="mi-tag-note">{t("Aucun tag pour l’instant. Un nom tapé ici crée le premier.")}</p>
      ) : null}
      {result?.full && result.fullLabel ? <p className="mi-tag-note is-full">{result.fullLabel}</p> : null}
    </div>,
    document.body,
  );
}
