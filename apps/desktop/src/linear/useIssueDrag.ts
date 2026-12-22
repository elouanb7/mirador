// An issue carried to another state, by the pointer (HTML's own drag and drop is unreliable in
// WebKitGTK). Its place stays, dashed; a copy of it follows the pointer; the page scrolls near its
// edges; the column under it lights up when the issue's team has that state. Let go there, the core
// moves it at once and the copy flies to its new place; elsewhere, or on Échap, it flies back.
import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from "react";
import type { LinearIssueView } from "./types";

export interface IssueDrag {
  issueId: string;
  /** The key of the column under the pointer, its own left out. */
  over: string | null;
  /** The issue's team has that state. */
  accepted: boolean;
}

/** Past this, a press is a drag. */
const STARTS_AT = 5;
/** Near an edge, the page scrolls. */
const EDGE = 56;
const SCROLL_STEP = 12;
const FLIGHT = 240;

export function useIssueDrag(options: {
  scroller: RefObject<HTMLElement | null>;
  /** The way the columns follow each other, and the page scrolls. */
  axis: "x" | "y";
  onMove: (issue: LinearIssueView, column: string) => Promise<unknown>;
}): { drag: IssueDrag | null; onPress: (event: ReactPointerEvent<HTMLElement>, issue: LinearIssueView) => void } {
  const [drag, setDrag] = useState<IssueDrag | null>(null);
  const latest = useRef(options);
  latest.current = options;
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);

  const onPress = useCallback((event: ReactPointerEvent<HTMLElement>, issue: LinearIssueView) => {
    if (event.button !== 0 || event.pointerType === "touch" || stop.current) return;
    if ((event.target as Element).closest("button, a, input")) return;
    const source = event.currentTarget;
    const start = { x: event.clientX, y: event.clientY };
    const { pointerId } = event;
    let pointer = start;
    let copy: HTMLElement | null = null;
    let grip = { x: 0, y: 0 };
    let over: string | null = null;
    let accepted = false;
    let frame = 0;

    const listening = new AbortController();
    let ended = false;
    const end = () => {
      if (ended) return;
      ended = true;
      cancelAnimationFrame(frame);
      copy?.remove();
      document.documentElement.classList.remove("is-linear-dragging");
      stop.current = null;
      setDrag(null);
    };
    stop.current = () => {
      listening.abort();
      end();
    };

    const lift = () => {
      const box = source.getBoundingClientRect();
      grip = { x: start.x - box.left, y: start.y - box.top };
      copy = document.createElement("div");
      copy.className = "mi-root mi-linear-carried";
      copy.setAttribute("aria-hidden", "true");
      copy.style.width = `${box.width}px`;
      copy.style.height = `${box.height}px`;
      // A row is too wide to tilt.
      if (box.width < 480) copy.classList.add("is-tilted");
      const picture = source.cloneNode(true) as HTMLElement;
      for (const node of [picture, ...picture.querySelectorAll("[data-issue], [title], [tabindex]")])
        for (const name of ["data-issue", "title", "tabindex"]) node.removeAttribute(name);
      copy.append(picture);
      document.body.append(copy);
      document.documentElement.classList.add("is-linear-dragging");
      window.getSelection()?.removeAllRanges();
      setDrag({ issueId: issue.id, over: null, accepted: false });
      frame = requestAnimationFrame(scroll);
    };
    const follow = () => {
      if (copy) copy.style.translate = `${pointer.x - grip.x}px ${pointer.y - grip.y}px`;
      const found = columnAt(latest.current.scroller.current, latest.current.axis, pointer);
      const next = found === issue.column ? null : found;
      if (next === over) return;
      over = next;
      accepted = next !== null && issue.columns.includes(next);
      setDrag({ issueId: issue.id, over, accepted });
    };
    const scroll = () => {
      frame = requestAnimationFrame(scroll);
      const { scroller, axis } = latest.current;
      if (scroller.current && scrollNearEdge(scroller.current, axis, pointer)) follow();
    };

    const onMove = (move: PointerEvent) => {
      if (move.pointerId !== pointerId) return;
      pointer = { x: move.clientX, y: move.clientY };
      if (!copy) {
        if (Math.hypot(pointer.x - start.x, pointer.y - start.y) < STARTS_AT) return;
        lift();
      }
      follow();
    };
    const onUp = (up: PointerEvent) => {
      if (up.pointerId !== pointerId) return;
      listening.abort();
      if (!copy) {
        stop.current = null;
        return;
      }
      ignoreNextClick();
      if (over !== null && accepted) void land(over);
      else void back();
    };
    const onCancel = () => {
      listening.abort();
      if (copy) void back();
      else stop.current = null;
    };
    const onKey = (key: KeyboardEvent) => {
      if (key.key !== "Escape" || !copy) return;
      key.preventDefault();
      key.stopPropagation();
      // The button is still down.
      window.addEventListener("pointerup", ignoreNextClick, { capture: true, once: true });
      onCancel();
    };

    /** The core moves it at once: the copy flies to where the new state draws it. */
    const land = async (column: string) => {
      cancelAnimationFrame(frame);
      void latest.current.onMove(issue, column);
      setDrag({ issueId: issue.id, over: null, accepted: false });
      const place = await newPlace(issue.id, column);
      if (ended || !copy) return;
      await fly(copy, place && isSeen(place, latest.current.scroller.current) ? place.getBoundingClientRect() : null);
      end();
    };
    const back = async () => {
      cancelAnimationFrame(frame);
      setDrag({ issueId: issue.id, over: null, accepted: false });
      if (copy) await fly(copy, source.isConnected ? source.getBoundingClientRect() : null);
      end();
    };
    const { signal } = listening;
    window.addEventListener("pointermove", onMove, { signal });
    window.addEventListener("pointerup", onUp, { signal });
    window.addEventListener("pointercancel", onCancel, { signal });
    window.addEventListener("blur", onCancel, { signal });
    window.addEventListener("keydown", onKey, { signal, capture: true });
  }, []);

  return { drag, onPress };
}

/** The key of the column at `point`. */
function columnAt(scroller: HTMLElement | null, axis: "x" | "y", point: { x: number; y: number }): string | null {
  if (!scroller) return null;
  const inside = (box: DOMRect) =>
    point.x >= box.left && point.x < box.right && point.y >= box.top && point.y < box.bottom;
  if (!inside(scroller.getBoundingClientRect())) return null;
  for (const column of scroller.querySelectorAll<HTMLElement>("[data-column]")) {
    const box = column.getBoundingClientRect();
    // Under a short column, it is still that column.
    if (axis === "x" ? point.x >= box.left && point.x < box.right : inside(box)) return column.dataset.column ?? null;
  }
  return null;
}

/** True when it scrolled. */
function scrollNearEdge(scroller: HTMLElement, axis: "x" | "y", point: { x: number; y: number }): boolean {
  const box = scroller.getBoundingClientRect();
  const [at, from, to] = axis === "x" ? [point.x, box.left, box.right] : [point.y, box.top, box.bottom];
  const step = at < from + EDGE ? -SCROLL_STEP : at > to - EDGE ? SCROLL_STEP : 0;
  if (step === 0) return false;
  const name = axis === "x" ? "scrollLeft" : "scrollTop";
  const before = scroller[name];
  scroller[name] = before + step;
  return scroller[name] !== before;
}

/** The issue in its new column, once the core's new state is drawn; null when it does not come. */
async function newPlace(id: string, column: string): Promise<HTMLElement | null> {
  const wanted = `[data-column="${CSS.escape(column)}"] [data-issue="${CSS.escape(id)}"]`;
  for (let turn = 0; turn < 20; turn++) {
    const found = document.querySelector<HTMLElement>(wanted);
    if (found) return found;
    await new Promise((done) => setTimeout(done, 40));
  }
  return null;
}

/** Not scrolled out of its column nor of the page. */
function isSeen(place: HTMLElement, scroller: HTMLElement | null): boolean {
  const box = place.getBoundingClientRect();
  const middle = { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  return [place.closest("[data-column]"), scroller].every((view) => {
    const frame = view?.getBoundingClientRect();
    return (
      !frame || (middle.x >= frame.left && middle.x <= frame.right && middle.y >= frame.top && middle.y <= frame.bottom)
    );
  });
}

/** To `place`, or fading where it is. */
async function fly(copy: HTMLElement, place: DOMRect | null): Promise<void> {
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  copy.classList.add("is-landing");
  const to = place ? { translate: `${place.left}px ${place.top}px` } : { opacity: 0 };
  const flight = copy.animate(to, { duration: FLIGHT, easing: "cubic-bezier(0.2, 0, 0, 1)", fill: "forwards" });
  await flight.finished.catch(() => undefined);
}

/** The release of a drag is not a click on what is under it. */
function ignoreNextClick(): void {
  const ignore = (event: Event) => {
    event.preventDefault();
    event.stopPropagation();
  };
  window.addEventListener("click", ignore, { capture: true, once: true });
  setTimeout(() => window.removeEventListener("click", ignore, true), 0);
}
