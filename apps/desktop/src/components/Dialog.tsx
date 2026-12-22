// A confirmation before writing Claude Code's settings (the Mac app's alert), on `overlay`.
import { useCallback, useEffect } from "react";
import { t } from "../i18n";
import { Button } from "./Button";

export interface Confirmation {
  title: string;
  message: string;
  action: string;
  destructive: boolean;
  run: () => void;
  /** Closed without it. */
  cancel?: () => void;
}

export function Dialog(props: { confirmation: Confirmation | null; onClose: () => void }) {
  const { confirmation, onClose } = props;
  const dismiss = useCallback(() => {
    onClose();
    confirmation?.cancel?.();
  }, [confirmation, onClose]);
  useEffect(() => {
    if (!confirmation) return undefined;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      // Its own: the chat behind stays open.
      event.preventDefault();
      event.stopPropagation();
      dismiss();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [confirmation, dismiss]);
  if (!confirmation) return null;
  return (
    <div className="mi-scrim" onMouseDown={dismiss}>
      <div
        className="mi-dialog"
        role="alertdialog"
        aria-modal="true"
        aria-label={confirmation.title}
        onMouseDown={(event) => event.stopPropagation()}
      >
        <h2 className="mi-dialog-title">{confirmation.title}</h2>
        <p className="mi-dialog-text">{confirmation.message}</p>
        <div className="mi-row mi-dialog-actions">
          <Button variant="secondary" onClick={dismiss}>
            {t("Annuler")}
          </Button>
          <Button
            variant={confirmation.destructive ? "deny" : "accent"}
            onClick={() => {
              onClose();
              confirmation.run();
            }}
          >
            {confirmation.action}
          </Button>
        </div>
      </div>
    </div>
  );
}
