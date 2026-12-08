// « L'objectif » (bundle.js `Mark`): « brand » has the orange lens, « mono » is all ink (in the app).
import { cx } from "./cx";

export function Mark(props: { size?: number; reverse?: boolean; tone?: "brand" | "mono"; label?: string }) {
  const size = props.size ?? 32;
  return (
    <svg
      className={cx("mi-mark", props.reverse && "is-reverse", props.tone === "mono" && "is-mono")}
      width={size}
      height={size}
      viewBox="0 0 64 64"
      role={props.label ? "img" : undefined}
      aria-label={props.label}
      aria-hidden={props.label ? undefined : true}
    >
      <circle className="mi-mark-ring" cx={32} cy={32} r={25} fill="none" strokeWidth={5} />
      <circle className="mi-mark-lens" cx={32} cy={32} r={12} />
      <circle className="mi-mark-glint" cx={27.4} cy={27.4} r={3.5} />
    </svg>
  );
}

/** The lens (radius 12), alone or with its glint (radius 3.5 at 27.4, 27.4) cut out. */
const LENS = "M32 20a12 12 0 1 1 0 24a12 12 0 1 1 0-24Z";
const GLINT = "M27.4 23.9a3.5 3.5 0 1 1 0 7a3.5 3.5 0 1 1 0-7Z";
/** The ring as « En cours » draws it, open over 100° towards the glint (top left). */
const OPEN_RING = "M34.18 7.1A25 25 0 1 1 7.1 34.18";

/**
 * The symbol at the size of a state's shape (the Mac's `MarkGlyph`): one ink (`currentColor`), the
 * glint cut out. Next to 11px text the charter's 5-unit ring would be under a pixel, so it keeps
 * 1.25px at least; the glint goes when it would cover less than two device pixels, where it only
 * blurs the lens. `open`: the ring of « En cours », for « Claude travaille ».
 */
export function MarkGlyph(props: { size: number; className?: string; open?: boolean }) {
  const { size } = props;
  const ring = Math.max(5, (1.25 * 64) / size);
  const glint = ((7 * size) / 64) * window.devicePixelRatio >= 2;
  return (
    <svg className={props.className} width={size} height={size} viewBox="0 0 64 64" fill="none" aria-hidden="true">
      {props.open ? (
        <path d={OPEN_RING} stroke="currentColor" strokeWidth={ring} />
      ) : (
        <circle cx={32} cy={32} r={25} stroke="currentColor" strokeWidth={ring} />
      )}
      <path d={glint ? LENS + GLINT : LENS} fill="currentColor" fillRule="evenodd" />
    </svg>
  );
}
