// « Nouvelle tâche » in the toolbar (bundle.js `CommandBar`): a button with its keycap (Ctrl K,
// or the global shortcut from any app) that opens the chat on a new conversation. From there the
// request opens in its project's editor, pre-filled; the user sends it from the editor.
import { t } from "../i18n";
import { cx } from "./cx";
import { Icon } from "./Icon";
import { KeyCap } from "./Tower";

export function NewTaskButton(props: { shortcut: string; open: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      className={cx("mi-task-button", props.open && "is-open")}
      aria-expanded={props.open}
      aria-haspopup="dialog"
      onClick={props.onClick}
    >
      <Icon name="plus" size={16} w={1.5} />
      <span className="mi-task-button-word">{t("Nouvelle tâche")}</span>
      <KeyCap text={props.shortcut} />
    </button>
  );
}
