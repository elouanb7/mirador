// The switch (bundle.js `Toggle`), always controlled here: the core holds the value.
import { cx } from "./cx";

export function Toggle(props: {
  checked: boolean;
  label: string;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      className={cx("mi-toggle", props.checked && "is-on")}
      onClick={() => props.onChange(!props.checked)}
    >
      <span className="mi-toggle-knob" />
    </button>
  );
}
