// The raised segment of a segmented control (`.mi-seg`, the links' filter): one element under
// the segments that slides to the one chosen, instead of each segment raising itself. Placed
// once without sliding when the control appears; no slide with reduced motion (the CSS).
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactElement,
  type RefObject,
} from "react";

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/**
 * The track's ref and the raised segment to put first in it. `key` changes with what moves the
 * chosen segment: the value, the labels. The track is `position: relative` and its chosen child
 * carries `is-on`.
 */
export function useRaisedSegment<T extends HTMLElement>(
  key: string,
): { track: RefObject<T | null>; raised: ReactElement | null; hasRaised: boolean } {
  const track = useRef<T | null>(null);
  const [box, setBox] = useState<Box | null>(null);
  const [slides, setSlides] = useState(false);

  useLayoutEffect(() => {
    const element = track.current;
    if (!element) return undefined;
    const measure = () => {
      const on = element.querySelector<HTMLElement>(":scope > .is-on");
      setBox((previous) => {
        if (!on) return null;
        const next = { left: on.offsetLeft, top: on.offsetTop, width: on.offsetWidth, height: on.offsetHeight };
        const same =
          previous &&
          previous.left === next.left &&
          previous.top === next.top &&
          previous.width === next.width &&
          previous.height === next.height;
        return same ? previous : next;
      });
    };
    measure();
    // A label that grows (a count), a track that stretches: the segment follows.
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    for (const child of Array.from(element.children)) observer.observe(child);
    return () => observer.disconnect();
  }, [key]);

  // Slides only once placed: no slide from the corner when the control appears.
  useEffect(() => {
    if (!box || slides) return undefined;
    const frame = requestAnimationFrame(() => setSlides(true));
    return () => cancelAnimationFrame(frame);
  }, [box, slides]);

  const style: CSSProperties | undefined = box
    ? { width: box.width, height: box.height, transform: `translate(${box.left}px, ${box.top}px)` }
    : undefined;
  const raised = box ? (
    <span className={slides ? "mi-seg-raised is-sliding" : "mi-seg-raised"} style={style} aria-hidden="true" />
  ) : null;
  return { track, raised, hasRaised: box !== null };
}
