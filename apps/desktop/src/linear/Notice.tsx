// What went wrong, in a sentence: the last reading of Linear, an issue refused.
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";

export function Notice(props: { text: string; /** Without its wash, in a sheet. */ plain?: boolean }) {
  return (
    <div className={cx("mi-linear-notice", props.plain && "is-plain")} role="alert">
      <Icon name="triangle" size={14} w={1.5} />
      <span>{props.text}</span>
    </div>
  );
}
