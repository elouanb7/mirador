// The menu a right click opens on a row, where the pointer is (or under the row from the keyboard):
// `usePointerMenu` gives the row its handler, and the menu to put once in the page. Closed by a
// choice, a click elsewhere, Échap or the window losing the keyboard.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { cx } from "./cx";
import type { MenuItem } from "./Menu";

export type PointerMenuEntry = Pick<MenuItem, "label" | "disabled" | "destructive" | "onSelect"> | "rule";

interface OpenMenu {
  items: PointerMenuEntry[];
  x: number;
  y: number;
}

/** Between the menu and the window's edge. */
const MARGIN = 8;

export function usePointerMenu(): {
  open: (event: MouseEvent<HTMLElement>, items: PointerMenuEntry[]) => void;
  menu: ReactNode;
} {
  const [shown, setShown] = useState<OpenMenu | null>(null);
  const close = useCallback(() => setShown(null), []);
  return {
    open: (event, items) => {
      event.preventDefault();
      event.stopPropagation();
      let { clientX: x, clientY: y } = event;
      // From the keyboard (the menu key, ⇧F10) the event has no pointer.
      if (x === 0 && y === 0) {
        const box = event.currentTarget.getBoundingClientRect();
        x = box.left + 24;
        y = box.bottom;
      }
      setShown({ items, x, y });
    },
    menu: shown ? <PointerMenu {...shown} onClose={close} /> : null,
  };
}

function PointerMenu(props: OpenMenu & { onClose: () => void }) {
  const { onClose, x, y } = props;
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState({ left: x, top: y });
  useLayoutEffect(() => {
    const { offsetWidth, offsetHeight } = box.current ?? { offsetWidth: 0, offsetHeight: 0 };
    setPlace({
      left: Math.max(MARGIN, Math.min(x, window.innerWidth - offsetWidth - MARGIN)),
      top: Math.max(MARGIN, Math.min(y, window.innerHeight - offsetHeight - MARGIN)),
    });
  }, [x, y]);
  useEffect(() => {
    const outside = (event: globalThis.MouseEvent) => {
      if (!box.current?.contains(event.target as Node)) onClose();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      onClose();
    };
    window.addEventListener("mousedown", outside);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("blur", onClose);
    box.current?.querySelector<HTMLButtonElement>(".mi-menu-item:enabled")?.focus();
    return () => {
      window.removeEventListener("mousedown", outside);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);
  return createPortal(
    <div ref={box} className="mi-root mi-menu mi-pointer-menu" role="menu" style={place}>
      {props.items.map((item, index) =>
        item === "rule" ? (
          <div key={index} className="mi-menu-rule" role="separator" />
        ) : (
          <button
            key={index}
            type="button"
            role="menuitem"
            disabled={item.disabled}
            className={cx("mi-menu-item", item.destructive && "is-destructive")}
            onClick={() => {
              onClose();
              item.onSelect();
            }}
          >
            {item.label}
          </button>
        ),
      )}
    </div>,
    document.body,
  );
}
