// « 1,2 M tokens · contexte 84 k »: what a conversation used, subagents included, read live by
// the core from its transcripts. A click shows its API equivalent: what those tokens would cost
// billed by the API, model by model (the Mac app's `SessionTokensLabel`).
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { t } from "../i18n";
import type { SessionTokensView } from "../types";

const POPOVER_WIDTH = 340;
const MARGIN = 8;

export function SessionTokens(props: {
  tokens: SessionTokensView;
  /** The button's text when it is not « 1,2 M tokens · contexte 84 k » (« 1,2 M » in a table). */
  label?: string;
}) {
  const { tokens } = props;
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const popover = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);
  const full = [tokens.totalLabel, tokens.contextLabel].filter(Boolean).join(" · ");
  const text = props.label ?? full;

  // Under the label, its right edge on the label's, kept inside the window; above it when
  // there is no room below.
  useLayoutEffect(() => {
    if (!open || !button.current) {
      setPosition(null);
      return;
    }
    const anchor = button.current.getBoundingClientRect();
    const height = popover.current?.offsetHeight ?? 0;
    const left = Math.min(Math.max(MARGIN, anchor.right - POPOVER_WIDTH), window.innerWidth - POPOVER_WIDTH - MARGIN);
    const below = anchor.bottom + 6;
    const top = below + height > window.innerHeight - MARGIN ? Math.max(MARGIN, anchor.top - 6 - height) : below;
    setPosition({ top, left });
  }, [open, tokens]);

  // A click elsewhere, Escape, a scroll or a resize closes it.
  useEffect(() => {
    if (!open) return undefined;
    const outside = (event: MouseEvent) => {
      const target = event.target as Node;
      if (!button.current?.contains(target) && !popover.current?.contains(target)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    const close = (event: Event) => {
      if (!popover.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", outside);
    window.addEventListener("keydown", escape);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("mousedown", outside);
      window.removeEventListener("keydown", escape);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [open]);

  return (
    <>
      <button
        ref={button}
        type="button"
        className="mi-tokens"
        title={t("Équivalent en coût d’API")}
        aria-label={t("{0}. Équivalent en coût d’API", full)}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        {text}
      </button>
      {open
        ? createPortal(
            // On the page's body, out of the grouped list that clips what overflows it.
            <div
              ref={popover}
              className="mi-root mi-popover mi-tokens-pop"
              role="dialog"
              aria-label={t("Équivalent API")}
              style={{
                width: POPOVER_WIDTH,
                top: position?.top ?? 0,
                left: position?.left ?? 0,
                visibility: position ? "visible" : "hidden",
              }}
            >
              <div className="mi-tokens-pop-head">
                <span className="mi-tokens-pop-caption">{t("Équivalent API")}</span>
                <span className="mi-tokens-pop-cost">{tokens.costLabel}</span>
              </div>
              {tokens.costLines.length > 0 ? (
                <div className="mi-tokens-lines">
                  {tokens.costLines.map((line, index) => (
                    <div key={index} className="mi-tokens-line">
                      <span className="mi-tokens-line-label">{line.label}</span>
                      <span className="mi-tokens-line-amount">{line.amount}</span>
                      <span className="mi-tokens-line-cost">{line.cost}</span>
                    </div>
                  ))}
                </div>
              ) : null}
              <p className="mi-tokens-pop-note">{tokens.detail}</p>
              <p className="mi-tokens-pop-note">{tokens.costNote}</p>
            </div>,
            document.body,
          )
        : null}
    </>
  );
}
