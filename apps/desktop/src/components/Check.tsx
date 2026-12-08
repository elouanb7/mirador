// A checkbox in the charter's colors (the system's accent when on), always controlled.
import { cx } from "./cx";
import { Icon } from "./Icon";

export function Check(props: {
  checked: boolean;
  label: string;
  disabled?: boolean;
  title?: string;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={props.checked}
      aria-label={props.label}
      title={props.title}
      disabled={props.disabled}
      className={cx("mi-check", props.checked && "is-on")}
      onClick={() => props.onChange(!props.checked)}
    >
      {props.checked ? <Icon name="check" size={10} w={2.4} /> : null}
    </button>
  );
}
