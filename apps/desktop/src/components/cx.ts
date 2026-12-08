/** Joins the class names that are set (bundle.js `cx`). */
export function cx(...names: Array<string | false | null | undefined>): string {
  return names.filter(Boolean).join(" ");
}
