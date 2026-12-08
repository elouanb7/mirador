// A pop-up choice in a capsule, like a secondary button (the Mac's menu picker): the system's
// own list opens on click.
import { Icon } from "./Icon";

export function Select(props: {
  label: string;
  value: string;
  options: Array<{ value: string; label: string }>;
  disabled?: boolean;
  onChange: (value: string) => void;
}) {
  return (
    <span className="mi-select">
      <select
        aria-label={props.label}
        value={props.value}
        disabled={props.disabled}
        onChange={(event) => props.onChange(event.target.value)}
      >
        {props.options.map((option) => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
      <Icon name="chevron" size={11} w={1.8} />
    </span>
  );
}
