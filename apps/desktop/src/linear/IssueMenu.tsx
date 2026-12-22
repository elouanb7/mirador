// The menu of an issue (right click, or the keyboard's menu key, on its card or its row): its
// detail, « Lancer avec Claude », another state, then Linear, its session, its pull request.
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon, type IconName } from "../components/Icon";
import { t } from "../i18n";
import type { IssueActions } from "./actions";
import { StateMark } from "./marks";
import type { LinearColumnOption, LinearIssueView } from "./types";

export interface MenuPlace {
  x: number;
  y: number;
}

/** Where a right click was, or under the start of the element when the keyboard asked. */
export function menuPlace(event: { clientX: number; clientY: number; currentTarget: Element }): MenuPlace {
  if (event.clientX > 0 || event.clientY > 0) return { x: event.clientX, y: event.clientY };
  const box = event.currentTarget.getBoundingClientRect();
  return { x: box.left + 24, y: box.top + 24 };
}

const MARGIN = 8;

export function IssueMenu(props: {
  issue: LinearIssueView;
  moves: LinearColumnOption[];
  actions: IssueActions;
  place: MenuPlace;
  onClose: () => void;
}) {
  const { issue, moves, actions, onClose } = props;
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<MenuPlace | null>(null);

  useLayoutEffect(() => {
    const node = box.current;
    if (!node) return;
    setPlace({
      x: Math.max(MARGIN, Math.min(props.place.x, window.innerWidth - node.offsetWidth - MARGIN)),
      y: Math.max(MARGIN, Math.min(props.place.y, window.innerHeight - node.offsetHeight - MARGIN)),
    });
  }, [props.place.x, props.place.y]);
  const isPlaced = place !== null;
  useEffect(() => {
    if (!isPlaced) return undefined;
    const before = document.activeElement as HTMLElement | null;
    box.current?.focus({ preventScroll: true });
    return () => before?.focus({ preventScroll: true });
  }, [isPlaced]);
  useEffect(() => {
    const outside = (event: Event) => {
      if (!box.current?.contains(event.target as Node)) onClose();
    };
    const escape = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
    };
    window.addEventListener("mousedown", outside, true);
    window.addEventListener("scroll", outside, true);
    window.addEventListener("keydown", escape, true);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("mousedown", outside, true);
      window.removeEventListener("scroll", outside, true);
      window.removeEventListener("keydown", escape, true);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
    };
  }, [onClose]);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Tab") onClose();
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    const items = [...(box.current?.querySelectorAll<HTMLElement>("button") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const step = event.key === "ArrowDown" ? 1 : -1;
    items[at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length]?.focus();
  };

  const item = (label: string, mark: ReactNode, run: () => void) => (
    <button
      key={label}
      type="button"
      role="menuitem"
      className="mi-menu-item is-rich"
      onClick={() => {
        onClose();
        run();
      }}
    >
      <span className="mi-menu-icon">{mark}</span>
      <span className="mi-menu-words">
        <span className="mi-menu-label">{label}</span>
      </span>
    </button>
  );
  const icon = (name: IconName) => <Icon name={name} size={14} w={1.4} />;
  const { sessionId, pullRequestUrl } = issue;

  // In React's tree, still in the card: nothing done here is the card's.
  const own = (event: { stopPropagation: () => void }) => event.stopPropagation();
  return createPortal(
    <div
      ref={box}
      className="mi-root mi-menu mi-linear-menu"
      role="menu"
      aria-label={issue.identifier}
      tabIndex={-1}
      style={{ left: place?.x ?? 0, top: place?.y ?? 0, visibility: isPlaced ? undefined : "hidden" }}
      onKeyDown={(event) => {
        event.stopPropagation();
        onKeyDown(event);
      }}
      onClick={own}
      onPointerDown={own}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
      }}
    >
      {item(t("Voir le détail"), icon("sidebar"), () => actions.open(issue.id))}
      {issue.canLaunch ? item(t("Lancer avec Claude"), icon("play"), () => actions.launch(issue)) : null}
      {moves.length > 0 ? (
        <div role="group" aria-label={t("Passer en")}>
          <div className="mi-menu-heading">{t("Passer en")}</div>
          {moves.map((move) =>
            item(
              move.title,
              <StateMark kind={move.kind} color={move.color} />,
              () => void actions.move(issue, move.key),
            ),
          )}
        </div>
      ) : null}
      <div className="mi-menu-rule" role="separator" />
      {item(t("Ouvrir dans Linear"), icon("out"), () => actions.openLink(issue.url))}
      {sessionId !== null ? item(t("Ouvrir la session"), icon("terminal"), () => actions.openSession(sessionId)) : null}
      {pullRequestUrl !== null ? item(t("Voir la PR"), icon("review"), () => actions.openLink(pullRequestUrl)) : null}
      <div className="mi-menu-rule" role="separator" />
      {item(t("Copier l’identifiant"), icon("copy"), () => actions.copy(issue.identifier))}
      {item(t("Copier le lien"), icon("link"), () => actions.copy(issue.url))}
    </div>,
    document.body,
  );
}
