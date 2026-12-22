// A button that opens a short menu under it (« Toujours autoriser » with several rules, « Plus
// d’actions »). A click outside or Escape closes it; each item acts only when clicked.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { cx } from "./cx";
import { Icon } from "./Icon";

export interface MenuItem {
  label: string;
  /** What it means, or why it cannot be chosen: a second line, smaller. */
  detail?: string | null;
  icon?: ReactNode;
  /** On hover. */
  help?: string;
  /** The choice of the moment: ✓. Give it (true or false) to every item of the same choice. */
  checked?: boolean;
  disabled?: boolean;
  /** Mono: a rule, a command. */
  code?: boolean;
  destructive?: boolean;
  onSelect: () => void;
}

/** More than its words on one line. */
function isRich(item: MenuItem): boolean {
  return Boolean(item.detail || item.icon) || item.checked !== undefined;
}

/** A title over the items that follow, or a line between two groups. */
export type MenuEntry = MenuItem | { heading: string } | "rule";

export function MenuButton(props: {
  items: MenuEntry[];
  /** Draws the button; `open` toggles the menu. */
  trigger: (open: boolean, toggle: () => void) => ReactNode;
  align?: "start" | "end";
  /** Above the button, for one at the foot of the window. */
  above?: boolean;
  /** The floating window's black version. */
  notch?: boolean;
  className?: string;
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
        <div
          className={cx(
            "mi-menu",
            props.align === "end" && "is-end",
            props.above && "is-above",
            props.notch && "is-notch",
            props.className,
          )}
          role="menu"
        >
          {props.items.map((item, index) =>
            item === "rule" ? (
              <div key={index} className="mi-menu-rule" role="separator" />
            ) : "heading" in item ? (
              <div key={index} className="mi-menu-heading">
                {item.heading}
              </div>
            ) : (
              <button
                key={index}
                type="button"
                role={item.checked === undefined ? "menuitem" : "menuitemradio"}
                aria-checked={item.checked}
                disabled={item.disabled}
                title={item.help}
                className={cx(
                  "mi-menu-item",
                  isRich(item) && "is-rich",
                  item.code && "is-code",
                  item.destructive && "is-destructive",
                )}
                onClick={() => {
                  setOpen(false);
                  item.onSelect();
                }}
              >
                {isRich(item) ? (
                  <>
                    {item.icon ? <span className="mi-menu-icon">{item.icon}</span> : null}
                    <span className="mi-menu-words">
                      <span className="mi-menu-label">{item.label}</span>
                      {item.detail ? <span className="mi-menu-detail">{item.detail}</span> : null}
                    </span>
                    {item.checked !== undefined ? (
                      <Icon name="check" size={12} w={2} className={cx("mi-menu-check", item.checked && "is-on")} />
                    ) : null}
                  </>
                ) : (
                  item.label
                )}
              </button>
            ),
          )}
        </div>
      ) : null}
    </span>
  );
}
