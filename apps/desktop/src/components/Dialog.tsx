// A confirmation before writing Claude Code's settings (the Mac app's alert), on `overlay`.
import { useEffect } from "react";
import { t } from "../i18n";
import { Button } from "./Button";

export interface Confirmation {
  title: string;
  message: string;
  action: string;
  destructive: boolean;
  run: () => void;
}

export function Dialog(props: { confirmation: Confirmation | null; onClose: () => void }) {
  const { confirmation, onClose } = props;
  useEffect(() => {
    if (!confirmation) return undefined;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [confirmation, onClose]);
  if (!confirmation) return null;
  return (
    <div className="mi-scrim" onMouseDown={onClose}>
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
          <Button variant="secondary" onClick={onClose}>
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
