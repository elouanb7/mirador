// « ? » : what a label cannot say, shown on hover or on a click (the Mac's Hint.swift). Only where
// it changes the choice or avoids a surprise: a label clear enough has none.
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { t } from "../i18n";
import { cx } from "./cx";
import { Icon } from "./Icon";
import { useAnchoredPopover } from "./TagPicker";

/** Long enough not to flash as the pointer crosses the row. */
const OPENS_AFTER = 250;
const CLOSES_AFTER = 120;

export function Hint(props: { text: string }) {
  const [hovered, setHovered] = useState(false);
  const [shown, setShown] = useState(false);
  /** Opened by a click: it stays when the pointer leaves. */
  const [held, setHeld] = useState(false);
  const anchor = useRef<HTMLSpanElement>(null);
  const bubble = useRef<HTMLDivElement>(null);
  const close = () => {
    setShown(false);
    setHeld(false);
  };
  const place = useAnchoredPopover(shown, anchor, bubble, close);

  useEffect(() => {
    if (held) return undefined;
    const timer = window.setTimeout(() => setShown(hovered), hovered ? OPENS_AFTER : CLOSES_AFTER);
    return () => window.clearTimeout(timer);
  }, [hovered, held]);

  return (
    <span ref={anchor} className="mi-hint">
      <button
        type="button"
        className={cx("mi-hint-btn", shown && "is-open")}
        aria-label={t("Aide")}
        aria-description={props.text}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => setHovered(false)}
        onClick={() => {
          const holds = !(shown && held);
          setHeld(holds);
          setShown(holds);
        }}
      >
        <Icon name="help" size={14} w={1.3} />
      </button>
      {shown
        ? createPortal(
            <div
              ref={bubble}
              className="mi-root mi-popover mi-hint-bubble"
              role="tooltip"
              style={{ visibility: place ? undefined : "hidden", ...(place ?? { top: 0, left: 0 }) }}
            >
              {props.text}
            </div>,
            document.body,
          )
        : null}
    </span>
  );
}
