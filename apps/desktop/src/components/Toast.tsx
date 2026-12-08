// A short message at the bottom of the window (bundle.js `Toast`): a still signal dot for what
// to do next, a triangle when something went wrong.
import { Icon } from "./Icon";

export interface ToastMessage {
  id: number;
  message: string;
  tone: "info" | "error";
}

export function Toast(props: { toast: ToastMessage | null }) {
  if (!props.toast) return null;
  return (
    <div className={`mi-toast${props.toast.tone === "error" ? " is-error" : ""}`} role="status" key={props.toast.id}>
      {props.toast.tone === "error" ? (
        <Icon name="triangle" size={13} className="mi-toast-icon" />
      ) : (
        <span className="mi-dot mi-dot--waiting is-still" />
      )}
      {props.toast.message}
    </div>
  );
}
