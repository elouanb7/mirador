// A form over the window (« Nouvelle issue », a key to save): its title, what it holds, its
// buttons at the foot. Échap or a click outside leaves it.
import { useEffect, useRef, type ReactNode } from "react";
import { cx } from "./cx";

export function Sheet(props: {
  title: string;
  /** Under the title, in a quiet line. */
  note?: ReactNode;
  wide?: boolean;
  actions: ReactNode;
  onClose: () => void;
  children: ReactNode;
}) {
  const { onClose } = props;
  const panel = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // A menu open in the sheet closes first.
      if (event.key !== "Escape" || panel.current?.querySelector(".mi-menu")) return;
      event.preventDefault();
      close.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  return (
    <div className="mi-scrim" onMouseDown={onClose}>
      <div
        ref={panel}
        className={cx("mi-dialog", "mi-sheet", props.wide && "is-wide")}
        role="dialog"
        aria-modal="true"
        aria-label={props.title}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <h2 className="mi-dialog-title">{props.title}</h2>
        {props.note ? <p className="mi-dialog-text">{props.note}</p> : null}
        <div className="mi-sheet-body">{props.children}</div>
        <div className="mi-row mi-dialog-actions">{props.actions}</div>
      </div>
    </div>
  );
}
