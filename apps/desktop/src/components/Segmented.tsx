// The segmented control (bundle.js `Segmented`), controlled. Also the tabs of a request's
// questions: a small check follows the ones answered. The raised segment slides to the one
// chosen (RaisedSegment.tsx).
import { t } from "../i18n";
import { cx } from "./cx";
import { Icon } from "./Icon";
import { useRaisedSegment } from "./RaisedSegment";

export function Segmented<T extends string>(props: {
  label: string;
  value: T;
  options: Array<{ value: T; label: string }>;
  /** The options followed by a check (the questions answered). */
  checked?: ReadonlySet<T>;
  className?: string;
  onChange: (value: T) => void;
}) {
  const { track, raised, hasRaised } = useRaisedSegment<HTMLDivElement>(
    JSON.stringify([props.value, props.options.map((o) => o.label), props.checked ? [...props.checked] : []]),
  );
  return (
    <div
      ref={track}
      className={cx("mi-seg", hasRaised && "has-raised", props.className)}
      role="radiogroup"
      aria-label={props.label}
    >
      {raised}
      {props.options.map((option) => {
        const on = option.value === props.value;
        const checked = props.checked?.has(option.value) ?? false;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={on}
            aria-description={checked ? t("répondue") : undefined}
            className={cx("mi-seg-item", on && "is-on")}
            onClick={() => props.onChange(option.value)}
          >
            <span className="mi-seg-label">{option.label}</span>
            {checked ? <Icon name="check" size={10} w={2.2} className="mi-seg-check" /> : null}
          </button>
        );
      })}
    </div>
  );
}
