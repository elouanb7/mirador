// « Renommer… » and « Épingler » on a session, wherever a session has a row (the Mac's
// SessionNaming): the right-click menu, the field that renames in place (↩ keeps the name, Échap
// or a click elsewhere leaves it as it was), and the row's small grey marks. The core does the
// work: the name goes into the session's transcript as Claude Code writes it, so Claude Code
// shows it too; the pin is Mirador's own.
import { useCallback, useEffect, useRef, useState, type MouseEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { api, errorText } from "../api";
import { t } from "../i18n";
import "../styles/session-naming.css";

/** What a row needs to offer « Renommer… » and « Épingler ». */
export interface SessionNaming {
  /** The session whose title is a field now. */
  renaming: string | null;
  /** The title to show: the name just typed until the lists carry it. */
  title: (sessionId: string, title: string) => string;
  /** The row's right-click: its menu, where the pointer is (or under the row from the keyboard). */
  openMenu: (event: MouseEvent<HTMLElement>, session: { sessionId: string; pinned: boolean }) => void;
  /** The field in place of the row's title (`title`: the list's, as given to `title`). */
  field: (sessionId: string, title: string) => ReactNode;
  /** The open menu, to put once in the page. */
  menu: ReactNode;
}

/** A typed name, shown while the lists still carry `was`. */
interface Typed {
  name: string;
  was: string;
}

/** How long a written name waits for the lists to carry it before the lists alone count. */
const TYPED_KEPT_MS = 5000;

export function useSessionNaming(onError: (message: string) => void): SessionNaming {
  const [renaming, setRenaming] = useState<string | null>(null);
  const [typed, setTyped] = useState<Record<string, Typed>>({});
  const [menu, setMenu] = useState<{ sessionId: string; pinned: boolean; x: number; y: number } | null>(null);

  const title = useCallback(
    (sessionId: string, current: string) => {
      const name = typed[sessionId];
      return name && name.was === current ? name.name : current;
    },
    [typed],
  );

  const forget = (sessionId: string, name: string) =>
    setTyped((all) => {
      if (all[sessionId]?.name !== name) return all;
      const { [sessionId]: _forgotten, ...rest } = all;
      return rest;
    });

  const rename = (sessionId: string, was: string, name: string) => {
    setRenaming(null);
    setTyped((all) => ({ ...all, [sessionId]: { name, was } }));
    api
      .renameSession(sessionId, name)
      .then((written) => {
        setTyped((all) => ({ ...all, [sessionId]: { name: written, was } }));
        window.setTimeout(() => forget(sessionId, written), TYPED_KEPT_MS);
      })
      .catch((error) => {
        forget(sessionId, name);
        onError(errorText(error));
      });
  };

  const closeMenu = useCallback(() => setMenu(null), []);

  const setPinned = (sessionId: string, pinned: boolean) => {
    api.setSessionPinned(sessionId, pinned).catch((error) => onError(errorText(error)));
  };

  return {
    renaming,
    title,
    openMenu: (event, session) => {
      event.preventDefault();
      // From the keyboard (the menu key, ⇧F10) the event has no pointer: under the row.
      let { clientX: x, clientY: y } = event;
      if (x === 0 && y === 0) {
        const box = event.currentTarget.getBoundingClientRect();
        x = box.left + 24;
        y = box.bottom;
      }
      setMenu({ sessionId: session.sessionId, pinned: session.pinned, x, y });
    },
    field: (sessionId, listed) => (
      <SessionRenameField
        key={sessionId}
        title={title(sessionId, listed)}
        onCommit={(name) => rename(sessionId, listed, name)}
        onCancel={() => setRenaming(null)}
      />
    ),
    menu: menu ? (
      <SessionMenu
        {...menu}
        onClose={closeMenu}
        onRename={() => setRenaming(menu.sessionId)}
        onSetPinned={(pinned) => setPinned(menu.sessionId, pinned)}
      />
    ) : null,
  };
}

/** « Renommer… », then « Épingler » or « Retirer l’épingle ». */
function SessionMenu(props: {
  pinned: boolean;
  x: number;
  y: number;
  onClose: () => void;
  onRename: () => void;
  onSetPinned: (pinned: boolean) => void;
}) {
  const { onClose } = props;
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const outside = (event: globalThis.MouseEvent) => {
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
    box.current?.querySelector<HTMLButtonElement>(".mi-menu-item")?.focus();
    return () => {
      window.removeEventListener("mousedown", outside);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", onClose);
    };
  }, [onClose]);
  const items: Array<{ label: string; run: () => void }> = [
    { label: t("Renommer…"), run: props.onRename },
    props.pinned
      ? { label: t("Retirer l’épingle"), run: () => props.onSetPinned(false) }
      : { label: t("Épingler"), run: () => props.onSetPinned(true) },
  ];
  return createPortal(
    <div
      ref={box}
      className="mi-root mi-menu mi-session-menu"
      role="menu"
      style={{ left: Math.min(props.x, window.innerWidth - 200), top: Math.min(props.y, window.innerHeight - 80) }}
    >
      {items.map((item) => (
        <button
          key={item.label}
          type="button"
          role="menuitem"
          className="mi-menu-item"
          onClick={() => {
            onClose();
            item.run();
          }}
        >
          {item.label}
        </button>
      ))}
    </div>,
    document.body,
  );
}

/**
 * The title as a field, all of it selected: ↩ keeps the name (spaces around taken off), Échap or
 * a click elsewhere leaves the title as it was. An empty or unchanged name changes nothing.
 */
export function SessionRenameField(props: { title: string; onCommit: (name: string) => void; onCancel: () => void }) {
  const [text, setText] = useState(props.title);
  const input = useRef<HTMLInputElement>(null);
  const done = useRef(false);
  useEffect(() => {
    input.current?.focus();
    input.current?.select();
  }, []);
  const finish = (keep: boolean) => {
    if (done.current) return;
    done.current = true;
    const name = text.trim();
    if (keep && name.length > 0 && name !== props.title.trim()) props.onCommit(name);
    else props.onCancel();
  };
  return (
    <input
      ref={input}
      className="mi-session-rename"
      type="text"
      value={text}
      aria-label={t("Nom de la session")}
      spellCheck={false}
      autoComplete="off"
      onChange={(event) => setText(event.target.value)}
      onBlur={() => finish(false)}
      // Inside a row: a click or a key here is the field's, not the row's (nor the chat's Échap).
      onClick={(event) => event.stopPropagation()}
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.nativeEvent.isComposing) return;
        if (event.key === "Enter") {
          event.preventDefault();
          finish(true);
        } else if (event.key === "Escape") {
          event.preventDefault();
          finish(false);
        }
      }}
    />
  );
}

/** A pinned session's pin and Claude Code's bookmark, small and grey, never in the signal color. */
export function SessionMarks(props: { pinned: boolean; bookmarked: boolean; size?: number }) {
  if (!props.pinned && !props.bookmarked) return null;
  const size = props.size ?? 11;
  return (
    <span className="mi-session-marks">
      {props.pinned ? (
        <span className="mi-session-mark" title={t("Épinglée dans Mirador")} role="img" aria-label={t("Épinglée")}>
          <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
            <path d="M5.2 1.5h5.6v1.3l-1 .6v3.1l2.4 2.4v1.4H3.8V8.9l2.4-2.4V3.4l-1-.6Z" fill="currentColor" />
            <path d="M8 10.3v4.2" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
          </svg>
        </span>
      ) : null}
      {props.bookmarked ? (
        <span
          className="mi-session-mark"
          title={t("Des réponses sont marquées dans Claude Code")}
          role="img"
          aria-label={t("Réponses marquées dans Claude Code")}
        >
          <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
            <path d="M4.5 1.5h7a.5.5 0 0 1 .5.5v12.3l-4-2.9-4 2.9V2a.5.5 0 0 1 .5-.5Z" fill="currentColor" />
          </svg>
        </span>
      ) : null}
    </span>
  );
}
