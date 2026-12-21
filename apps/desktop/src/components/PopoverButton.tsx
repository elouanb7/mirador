// A button that opens a small panel beside it (the project's list): as `MenuButton`, with what one
// wants inside. A click outside or Escape closes it.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { cx } from "./cx";

export function PopoverButton(props: {
  /** Draws the button; `toggle` opens the panel or closes it. */
  trigger: (open: boolean, toggle: () => void) => ReactNode;
  children: (close: () => void) => ReactNode;
  /** The panel, for a screen reader. */
  label: string;
  align?: "start" | "end";
  /** Above the button, for one at the foot of the window. */
  above?: boolean;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return undefined;
    const outside = (event: MouseEvent) => {
      if (box.current && !box.current.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    window.addEventListener("mousedown", outside);
    window.addEventListener("keydown", escape);
    return () => {
      window.removeEventListener("mousedown", outside);
      window.removeEventListener("keydown", escape);
    };
  }, [open]);

  return (
    <span className="mi-menu-anchor" ref={box}>
      {props.trigger(open, () => setOpen(!open))}
      {open ? (
        // `mi-menu`: the look of a menu, and what the chat's Escape leaves to close first.
        <div
          className={cx(
            "mi-menu",
            "is-panel",
            props.align === "end" && "is-end",
            props.above && "is-above",
            props.className,
          )}
          role="dialog"
          aria-label={props.label}
        >
          {props.children(() => setOpen(false))}
        </div>
      ) : null}
    </span>
  );
}
