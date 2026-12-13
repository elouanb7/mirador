// The interface's texts in its language (« Langue »). Mirador is written in French: a text is its
// French version, which is also its key in the catalogs the core keeps (core/locales/<code>.json),
// shared with the core and the Mac app. The core writes its own texts already translated.
//
//   t("Autoriser")
//   t("Autorisation à donner dans {0}.", app)        {0}, {1}… take the values in order
//   tn(count, "{0} demande", "{0} demandes")         {0} is the count, {1}… the values after it
//   tk("Général")                                    a text kept in a list, given to t() later
//   tc("menu Fenêtre", "Réduire")                    one French word, two meanings
//
// core/tests/i18n_catalog.rs reads every t(), tn(), tc() and tk() literal and fails when one has no
// English translation. Compute the text at render: a translated text kept in a state or a memo
// stays in the old language when the language changes.
import en from "@locales/en.json";

type Catalog = Readonly<Record<string, string>>;

/** The languages with a catalog; French, the source, needs none. */
const CATALOGS: Readonly<Record<string, Catalog>> = { en };

let language = "fr";
let catalog: Catalog = {};

/** Makes `code` (`fr`, `en`, from the core's state) the interface's language. True when it changed. */
export function setLanguage(code: string): boolean {
  if (code === language) return false;
  language = code;
  catalog = CATALOGS[code] ?? {};
  document.documentElement.lang = code;
  return true;
}

/** The interface's language now (`fr`, `en`). */
export function currentLanguage(): string {
  return language;
}

/** `key` (a French text) in the interface's language, its placeholders `{0}`, `{1}`… filled with `args`. */
export function t(key: string, ...args: unknown[]): string {
  const text = catalog[key] || key;
  return args.length ? fill(text, args) : text;
}

/** The form of `count` among `one` and `other` (French texts) for the interface's language, filled. */
export function tn(count: number, one: string, other: string, ...args: unknown[]): string {
  return t(isSingular(count) ? one : other, count, ...args);
}

/**
 * A text whose French has two meanings in the interface (« Réduire » : Collapse, and Minimize in a
 * window menu): `context` tells them apart in the catalog, whose key is the text, `\u0004`, then the
 * context. French shows the text alone.
 */
export function tc(context: string, key: string, ...args: unknown[]): string {
  const text = catalog[`${key}\u0004${context}`] || key;
  return args.length ? fill(text, args) : text;
}

/** Marks a French text kept as it is (in a list, a constant) and translated later with t(). */
export function tk<T extends string>(key: T): T {
  return key;
}

/** French: 0 and 1 take the singular; English: 1 alone. */
function isSingular(count: number): boolean {
  const n = Math.abs(count);
  return language === "fr" ? n < 2 : n === 1;
}

/** Replaces `{0}`, `{1}`… in `template` by `args`; a placeholder without a value stays. */
export function fill(template: string, args: readonly unknown[]): string {
  return template.replace(/\{(\d+)\}/g, (whole, index: string) => {
    const value = args[Number(index)];
    return value === undefined ? whole : String(value);
  });
}

/** Compares two names the way the interface's language sorts them. */
export function compareNames(a: string, b: string, options?: Intl.CollatorOptions): number {
  return a.localeCompare(b, language, options);
}
