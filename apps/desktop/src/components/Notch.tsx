// The open notch (the mockup « Encoche »), as the floating window shows it on Windows and Linux:
// the notch's black (or light, « Thème de la fenêtre flottante »), Mirador's symbol in the signal color and the pending count, up to « Cartes affichées »
// requests as strips, then « + 2 dans Mirador ». It only shows the requests: each answer
// is a click on a strip. Those of the conversation the chat shows in the focused main window are
// answered there: left out here, and from the count.
//
// It never grows past the screen (the Mac's `NotchView`): when the strips no longer fit one under
// the other, they become a queue (« file »), with one request open (the oldest, or the one
// picked) and the others folded to a row; a click on a row opens it and folds the other. The
// open request, if still too tall, scrolls between its head and its actions.
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { t, tn } from "../i18n";
import type { AppState, RequestAction, RequestView } from "../types";
import { cx } from "./cx";
import { Mark, MarkGlyph } from "./Mark";
import { kindLabel, RequestCard } from "./RequestCard";

/** The window's margins on its screen (`FLOAT_TOP`, above and below) and the frame's bottom padding. */
const WINDOW_MARGINS = 2 * 8 + 22;

export function Notch(props: {
  state: AppState;
  /** « Thème de la fenêtre flottante », resolved. */
  scheme: "light" | "dark";
  error: string | null;
  onAction: (request: RequestView, action: RequestAction) => void;
  onOpenApp: () => void;
  onCollapse: () => void;
}) {
  const { snapshot, focusedConversation } = props.state;
  const pending = focusedConversation
    ? snapshot.pending.filter((r) => r.sessionId !== focusedConversation)
    : snapshot.pending;
  const limit = props.state.settings?.notchCards ?? 3;
  const shown = pending.slice(0, limit);
  const more = pending.length - shown.length;

  // The strips one under the other, measured out of sight: whether they fit decides the queue.
  // Unknown (infinite) until measured: a queue rather than a window past the screen.
  const measure = useRef<HTMLDivElement>(null);
  const [stackedHeight, setStackedHeight] = useState(Number.POSITIVE_INFINITY);
  useLayoutEffect(() => {
    const element = measure.current;
    if (!element) return undefined;
    // The layout height: the drop animation's scale does not count.
    const update = () => setStackedHeight(element.offsetHeight);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  const room = window.screen.availHeight - WINDOW_MARGINS;
  const queued = shown.length > 0 && stackedHeight > room + 0.5;

  // The request open in the queue: the one picked, else the oldest shown.
  const [picked, setPicked] = useState<number | null>(null);
  const oldest = shown.reduce<RequestView | null>(
    (found, request) => (found === null || request.receivedAt < found.receivedAt ? request : found),
    null,
  );
  const openId = picked !== null && shown.some((r) => r.id === picked) ? picked : (oldest?.id ?? null);

  const head = (
    <div className="mi-notch-head" data-tauri-drag-region>
      <span className="mi-notch-title">
        {pending.length > 0 ? (
          <MarkGlyph className="mi-notch-waiting" size={12} />
        ) : (
          <Mark size={18} reverse={props.scheme === "dark"} tone="mono" />
        )}
        {props.state.notchPendingLabel}
      </span>
      <span className="mi-row mi-row--tight">
        <button type="button" className="mi-notch-link" onClick={props.onOpenApp}>
          {t("Ouvrir Mirador")}
        </button>
        <button type="button" className="mi-notch-link" onClick={props.onCollapse}>
          {t("Réduire")}
        </button>
      </span>
    </div>
  );
  const notes = (
    <>
      {more > 0 ? <div className="mi-notch-empty">{t("+ {0} dans Mirador", more)}</div> : null}
      {props.error ? <div className="mi-notch-empty mi-notch-error">{props.error}</div> : null}
    </>
  );
  const card = (request: RequestView, capped: boolean): ReactNode => (
    <RequestCard
      key={request.id}
      request={request}
      tone="notch"
      capped={capped}
      session={snapshot.sessions.find((s) => s.sessionId === request.sessionId)}
      onAction={(action) => props.onAction(request, action)}
    />
  );

  return (
    <>
      <div
        className={cx("mi-notch-open", queued && "is-queued")}
        style={queued ? { maxHeight: room } : undefined}
        role="dialog"
        aria-label={t("Demandes Mirador")}
      >
        {head}
        {props.state.startError ? <div className="mi-notch-empty">{props.state.startError}</div> : null}
        {pending.length === 0 && !props.state.startError ? (
          <div className="mi-notch-empty">{emptyText(snapshot.runningCount)}</div>
        ) : null}
        {shown.map((request) =>
          queued && request.id !== openId ? (
            <QueueRow key={request.id} request={request} onOpen={() => setPicked(request.id)} />
          ) : (
            // The strip in hand stays open if the others have to fold.
            <div
              key={request.id}
              className="mi-notch-open-card"
              onMouseEnter={() => {
                if (!queued) setPicked(request.id);
              }}
            >
              {card(request, queued)}
            </div>
          ),
        )}
        {notes}
      </div>
      {/* Never seen nor reachable: only measured. */}
      <div className="mi-notch-measure" aria-hidden="true" inert>
        <div className="mi-notch-open" ref={measure}>
          {head}
          {shown.map((request) => card(request, false))}
          {notes}
        </div>
      </div>
    </>
  );
}

/** A request folded in the queue: its callsign on the signal tab, the session's title, what it is and since when. */
function QueueRow(props: { request: RequestView; onOpen: () => void }) {
  const { request } = props;
  const kind = kindLabel(request);
  return (
    <button
      type="button"
      className="mi-queue-row"
      aria-label={`${kind}, ${request.label}, ${request.receivedLabel}`}
      title={t("Afficher cette demande")}
      onClick={props.onOpen}
    >
      <span className="mi-queue-row-tab">{request.callsign || request.project.toUpperCase()}</span>
      <span className="mi-queue-row-title">{request.session || request.project}</span>
      <span className="mi-queue-row-meta">
        {kind} · {request.receivedLabel}
      </span>
      <svg width="10" height="10" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        <path
          d="M3.5 6 8 10.5 12.5 6"
          stroke="currentColor"
          strokeWidth="2.2"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </button>
  );
}

function emptyText(running: number): string {
  const sessions =
    running === 0 ? t("Aucune session en cours.") : tn(running, "{0} session en cours.", "{0} sessions en cours.");
  return t("Aucune demande en attente. {0}", sessions);
}
