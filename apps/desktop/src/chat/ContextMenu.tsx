// The menu a right click opens in the chat (a link, a changed file, a tool): its actions, closed by
// a choice, a click elsewhere, Échap or the window losing the keyboard.
import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { errorText } from "../api";

export interface ContextMenuItem {
  label: string;
  run: () => Promise<void> | void;
}

/** Where a right click asked for a menu. */
export interface MenuPlace {
  x: number;
  y: number;
}

export function ContextMenu(props: {
  items: ContextMenuItem[];
  x: number;
  y: number;
  onClose: () => void;
  onError?: (message: string) => void;
}) {
  const { onClose } = props;
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const outside = (event: MouseEvent) => {
      if (!box.current?.contains(event.target as Node)) onClose();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("mousedown", outside);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("blur", onClose);
    return () => {
      window.removeEventListener("mousedown", outside);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);
  return createPortal(
    <div
      ref={box}
      className="mi-root mi-menu mi-chat-context-menu"
      role="menu"
      style={{
        left: Math.min(props.x, window.innerWidth - 200),
        top: Math.min(props.y, window.innerHeight - 16 - 32 * props.items.length),
      }}
    >
      {props.items.map((item) => (
        <button
          key={item.label}
          type="button"
          role="menuitem"
          className="mi-menu-item"
          onClick={() => {
            onClose();
            Promise.resolve(item.run()).catch((error) => props.onError?.(errorText(error)));
          }}
        >
          {item.label}
        </button>
      ))}
    </div>,
    document.body,
  );
}
