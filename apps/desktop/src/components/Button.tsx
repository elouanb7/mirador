// Buttons (bundle.js `Button`, with the « tour de contrôle » corners of 8 px): primary (the
// signal: what waits for the user), ink (the main action of a screen without a request), accent
// (run), secondary (fill), deny, quiet (« Ouvrir dans… » links, in discreet ink).
import type { MouseEvent, ReactNode } from "react";
import { cx } from "./cx";

export type ButtonVariant = "primary" | "ink" | "accent" | "secondary" | "deny" | "quiet";

export function Button(props: {
  variant?: ButtonVariant;
  size?: "sm" | "md" | "lg";
  disabled?: boolean;
  selected?: boolean;
  title?: string;
  ariaLabel?: string;
  /** What it opens is open. */
  expanded?: boolean;
  className?: string;
  onClick?: (event: MouseEvent<HTMLButtonElement>) => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      disabled={props.disabled}
      onClick={props.onClick}
      title={props.title}
      aria-label={props.ariaLabel}
      aria-expanded={props.expanded}
      aria-pressed={props.selected === undefined ? undefined : props.selected}
      className={cx(
        "mi-btn",
        `mi-btn--${props.variant ?? "secondary"}`,
        props.size === "sm" && "mi-btn--sm",
        props.size === "lg" && "mi-btn--lg",
        props.selected && "is-selected",
        props.className,
      )}
    >
      {props.children}
    </button>
  );
}
