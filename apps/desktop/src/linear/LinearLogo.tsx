// Linear's logomark, wherever Mirador speaks of Linear: in one color, unaltered, as Linear asks
// (linear.app/brand). It stands for their service, never for something of Mirador's.
import { cx } from "../components/cx";

const PATH = [
  "M2.886 4.18C5.165 1.524 8.491-.003 11.99 0 18.624 0 24 5.376 24 12.009c0 3.64-1.62 6.903-4.18 9.105L2.887 4.18Z",
  "M1.817 5.626l16.556 16.556c-.524.33-1.075.62-1.65.866L.951 7.277c.247-.575.537-1.126.866-1.65Z",
  "M.322 9.163l14.515 14.515c-.71.172-1.443.282-2.195.322L0 11.358c.039-.74.147-1.475.322-2.195Z",
  "M.152 14.025l9.823 9.824C4.948 22.99 1.01 19.052.151 14.025Z",
].join("");

export function LinearLogo(props: { size?: number; className?: string }) {
  const size = props.size ?? 14;
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden="true"
      className={cx("mi-icon", props.className)}
    >
      <path d={PATH} />
    </svg>
  );
}
