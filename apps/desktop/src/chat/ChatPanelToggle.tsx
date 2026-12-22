// A button of the chat's header that opens or closes one of the contents of its side panel
// (« Images et liens », « Agents et tâches »): a symbol, its name when there is room, its count.
import type { ReactNode } from "react";
import { cx } from "../components/cx";

export function PanelToggle(props: {
  name: string;
  icon: ReactNode;
  /** Its content is the one shown. */
  on: boolean;
  label: string;
  title: string;
  onClick: () => void;
  /** Its count. */
  children?: ReactNode;
}) {
  return (
    <button
      type="button"
      className={cx("mi-chat-links-toggle", props.on && "is-on")}
      aria-pressed={props.on}
      aria-label={props.label}
      title={props.title}
      onClick={props.onClick}
    >
      {props.icon}
      <span className="mi-chat-links-toggle-word">{props.name}</span>
      {props.children}
    </button>
  );
}
