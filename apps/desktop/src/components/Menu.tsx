// A button that opens a short menu under it (« Toujours autoriser » with several rules, « Plus
// d’actions »). A click outside or Escape closes it; each item acts only when clicked.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { cx } from "./cx";

export interface MenuItem {
  label: string;
  /** Mono: a rule, a command. */
  code?: boolean;
  destructive?: boolean;
  onSelect: () => void;
}

export function MenuButton(props: {
  items: MenuItem[];
  /** Draws the button; `open` toggles the menu. */
  trigger: (open: boolean, toggle: () => void) => ReactNode;
  align?: "start" | "end";
  /** The floating window's black version. */
  notch?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return undefined;
    const close = (event: MouseEvent) => {
      if (box.current && !box.current.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", close);
    window.addEventListener("keydown", escape);
    return () => {
      window.removeEventListener("mousedown", close);
      window.removeEventListener("keydown", escape);
    };
  }, [open]);

  return (
    <span className="mi-menu-anchor" ref={box}>
      {props.trigger(open, () => setOpen(!open))}
      {open ? (
        <div className={cx("mi-menu", props.align === "end" && "is-end", props.notch && "is-notch")} role="menu">
          {props.items.map((item, index) => (
            <button
              key={index}
              type="button"
              role="menuitem"
              className={cx("mi-menu-item", item.code && "is-code", item.destructive && "is-destructive")}
              onClick={() => {
                setOpen(false);
                item.onSelect();
              }}
            >
              {item.label}
            </button>
          ))}
        </div>
      ) : null}
    </span>
  );
}
