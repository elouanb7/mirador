//! The interface's language (« Langue »).
//!
//! Mirador is written in French. A text of the interface is its French version, which is also
//! its key in the catalog of each other language: `core/locales/<code>.json`, one JSON object
//! `{ "French text": "translation" }`. A placeholder `{0}`, `{1}`… stands for a value, and a
//! translation may move it. The catalogs are shared by everything that writes for the user: the
//! core translates what it writes ([`tr!`](crate::tr), [`trn!`](crate::trn)), the Mac app gets
//! them through the FFI, the Windows and Linux app imports them when it is built. A text missing
//! from a catalog shows in French; `core/tests/i18n_catalog.rs` lists the ones missing.
//!
//! The language is process-wide: the server applies the « Langue » setting when it starts and
//! each time the setting changes; before that, the system's language counts.

use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

/// Stands in for the system's language when set (`fr`, `en`): the tests set it to French, the
/// language they are written in (`.cargo/config.toml`), and screenshots to the one they show. A
/// language chosen in the settings still wins.
pub const LANGUAGE_ENV: &str = "MIRADOR_LANGUAGE";

/// A language of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// The language Mirador is written in: no catalog.
    Fr,
    En,
}

impl Language {
    /// In the order of the « Langue » menu.
    pub const ALL: [Language; 2] = [Language::Fr, Language::En];

    /// Its ISO 639-1 code, as the catalogs and the settings name it.
    pub fn code(self) -> &'static str {
        match self {
            Language::Fr => "fr",
            Language::En => "en",
        }
    }

    /// The language of a code or a locale (`en`, `en-GB`, `fr_FR`, `fr-CA`, `en_US.UTF-8`);
    /// `None` for one Mirador does not speak.
    pub fn from_code(code: &str) -> Option<Self> {
        let primary = code
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        Language::ALL.into_iter().find(|l| l.code() == primary)
    }

    /// Its name in itself, for the « Langue » menu.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::Fr => "Français",
            Language::En => "English",
        }
    }

    /// Whether `n` takes the singular: 0 and 1 in French, 1 alone in English.
    pub fn is_singular(self, n: u64) -> bool {
        match self {
            Language::Fr => n <= 1,
            Language::En => n == 1,
        }
    }

    fn index(self) -> u8 {
        match self {
            Language::Fr => 0,
            Language::En => 1,
        }
    }

    fn from_index(index: u8) -> Option<Self> {
        Language::ALL.into_iter().find(|l| l.index() == index)
    }

    fn catalog_source(self) -> Option<&'static str> {
        match self {
            Language::Fr => None,
            Language::En => Some(include_str!("../locales/en.json")),
        }
    }
}

/// The language a « Langue » setting gives: the one chosen, else the first of the system's
/// preferred languages Mirador speaks, else English (the most widely read of the two).
pub fn resolve(choice: Option<Language>, preferred: &[String]) -> Language {
    choice
        .or_else(|| preferred.iter().find_map(|code| Language::from_code(code)))
        .unwrap_or(Language::En)
}

/// The system's preferred languages, the most preferred first: [`LANGUAGE_ENV`] when set, else
/// the ones the app gave ([`set_system_languages`]), else the system's call.
pub fn system_languages() -> Vec<String> {
    let given = SYSTEM_LANGUAGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    pick_system_languages(std::env::var(LANGUAGE_ENV).ok(), given, || {
        sys_locale::get_locales().collect()
    })
}

/// The system's languages as the app reads them, the most preferred first. On the Mac, the
/// system's call returns the app's own languages, and the Mac app writes the language chosen in
/// Mirador there (for what macOS draws for it): back on « Système », the core would still read
/// that language instead of the Mac's.
///
/// On « Système » (or before the setting is applied), the language follows at once: the Mac's
/// changed while Mirador runs. Returns whether the interface's language changed.
pub fn set_system_languages(languages: Vec<String>) -> bool {
    *SYSTEM_LANGUAGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(languages);
    let chosen = Language::from_index(CHOICE.load(Ordering::Relaxed));
    chosen.is_none() && set_current(resolve(None, &system_languages()))
}

/// The « Langue » setting last applied: a language's index; [`UNSET`] for « Système » or
/// before it is applied.
static CHOICE: AtomicU8 = AtomicU8::new(UNSET);

static SYSTEM_LANGUAGES: Mutex<Option<Vec<String>>> = Mutex::new(None);

fn pick_system_languages(
    env: Option<String>,
    given: Option<Vec<String>>,
    system: impl FnOnce() -> Vec<String>,
) -> Vec<String> {
    if let Some(code) = env
        .map(|code| code.trim().to_string())
        .filter(|c| !c.is_empty())
    {
        return vec![code];
    }
    match given {
        Some(languages) if !languages.is_empty() => languages,
        _ => system(),
    }
}

const UNSET: u8 = u8::MAX;
static CURRENT: AtomicU8 = AtomicU8::new(UNSET);

thread_local! {
    static OVERRIDE: Cell<Option<Language>> = const { Cell::new(None) };
}

/// The interface's language now. Before the setting is applied, the system's.
pub fn current() -> Language {
    if let Some(language) = OVERRIDE.get() {
        return language;
    }
    if let Some(language) = Language::from_index(CURRENT.load(Ordering::Relaxed)) {
        return language;
    }
    let language = resolve(None, &system_languages());
    CURRENT.store(language.index(), Ordering::Relaxed);
    language
}

/// Makes `language` the interface's. Returns whether it changed.
pub fn set_current(language: Language) -> bool {
    CURRENT.swap(language.index(), Ordering::Relaxed) != language.index()
}

/// Runs `f` with `language` as the interface's on this thread alone: a test checks a
/// language's texts without changing the others'.
pub fn with_language<T>(language: Language, f: impl FnOnce() -> T) -> T {
    let previous = OVERRIDE.replace(Some(language));
    let result = f();
    OVERRIDE.set(previous);
    result
}

/// Applies a « Langue » setting (`None`: the system's). Returns whether the language changed.
pub fn apply(choice: Option<Language>) -> bool {
    CHOICE.store(choice.map_or(UNSET, Language::index), Ordering::Relaxed);
    set_current(resolve(choice, &system_languages()))
}

/// The translations of `language`, French text first. Empty for French. An unreadable catalog
/// is empty too: the interface stays in French rather than failing.
pub fn catalog(language: Language) -> &'static HashMap<&'static str, &'static str> {
    static CATALOGS: [OnceLock<HashMap<&'static str, &'static str>>; Language::ALL.len()] =
        [const { OnceLock::new() }; Language::ALL.len()];
    CATALOGS[usize::from(language.index())].get_or_init(|| {
        let Some(source) = language.catalog_source() else {
            return HashMap::new();
        };
        let parsed: HashMap<String, String> = serde_json::from_str(source).unwrap_or_default();
        parsed
            .into_iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(key, text)| (&*key.leak(), &*text.leak()))
            .collect()
    })
}

/// `key` (a French text) in the interface's language. Use [`tr!`](crate::tr).
pub fn text(key: &'static str) -> &'static str {
    text_in(current(), key)
}

/// Separates a text from its context in a catalog's key (see [`trc!`](crate::trc)).
pub const CONTEXT_SEPARATOR: char = '\u{4}';

/// `key` (a French text) in `language`; itself when the catalog misses it, without its context.
pub fn text_in(language: Language, key: &'static str) -> &'static str {
    catalog(language)
        .get(key)
        .copied()
        .unwrap_or_else(|| key.split(CONTEXT_SEPARATOR).next().unwrap_or(key))
}

/// A French text known only at run time (kept in a list, received from elsewhere), in the
/// interface's language. A literal goes through [`tr!`](crate::tr) instead, so the catalog
/// check sees it; mark the literal of a text translated later with [`tr_key!`](crate::tr_key).
pub fn translate(key: &str) -> String {
    catalog(current())
        .get(key)
        .map_or_else(|| key.to_string(), |text| (*text).to_string())
}

/// `key` translated, its placeholders `{0}`, `{1}`… replaced by `args`. Use [`tr!`](crate::tr).
pub fn format(key: &'static str, args: &[&dyn Display]) -> String {
    fill(text(key), args)
}

/// The form of `n` among `one` and `other` (French texts) for the interface's language,
/// translated. Use [`trn!`](crate::trn).
pub fn plural(n: u64, one: &'static str, other: &'static str) -> &'static str {
    let language = current();
    text_in(language, if language.is_singular(n) { one } else { other })
}

/// Replaces `{0}`, `{1}`… in `template` by `args`. A placeholder with no value is left as it is.
pub fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 8 * args.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        let index = after[..digits].parse::<usize>().ok();
        match (
            index.and_then(|i| args.get(i)),
            after[digits..].starts_with('}'),
        ) {
            (Some(arg), true) if digits > 0 => {
                out.push_str(&arg.to_string());
                rest = &after[digits + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A text of the interface, in its language: `tr!("Autoriser")` gives a `&'static str`;
/// `tr!("Autorisation à donner dans {0}.", app)` a `String`, `{0}`, `{1}`… taking the values in
/// order. The literal is the French text and the catalog's key.
#[macro_export]
macro_rules! tr {
    ($key:literal $(,)?) => {
        $crate::i18n::text($key)
    };
    ($key:literal, $($arg:expr),+ $(,)?) => {
        $crate::i18n::format($key, &[$(&$arg as &dyn ::std::fmt::Display),+])
    };
}

/// A text that depends on a count, in the interface's language:
/// `trn!(n, "{0} demande", "{0} demandes")`. `{0}` is the count, `{1}`… the values after it;
/// each language picks its form (French: 0 and 1 singular, English: 1 alone).
#[macro_export]
macro_rules! trn {
    ($n:expr, $one:literal, $other:literal $(, $arg:expr)* $(,)?) => {{
        let count = $n;
        $crate::i18n::fill(
            $crate::i18n::plural(count as u64, $one, $other),
            &[&count as &dyn ::std::fmt::Display $(, &$arg as &dyn ::std::fmt::Display)*],
        )
    }};
}

/// A text whose French has two meanings in the interface (« Annuler » : Cancel, and Undo in the
/// Edit menu): `trc!("menu Édition", "Annuler")`. The context tells them apart in the catalog,
/// whose key is the text, `\u{4}`, then the context; French shows the text alone. Values as in
/// [`tr!`](crate::tr).
#[macro_export]
macro_rules! trc {
    ($context:literal, $key:literal $(,)?) => {
        $crate::i18n::text(concat!($key, "\u{4}", $context))
    };
    ($context:literal, $key:literal, $($arg:expr),+ $(,)?) => {
        $crate::i18n::format(
            concat!($key, "\u{4}", $context),
            &[$(&$arg as &dyn ::std::fmt::Display),+],
        )
    };
}

/// Marks a French text that is kept as it is (in a list, a constant) and translated later with
/// [`translate`]: the catalog check then knows it. Gives the literal unchanged.
#[macro_export]
macro_rules! tr_key {
    ($key:literal $(,)?) => {
        $key
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_locales_give_the_language() {
        assert_eq!(Language::from_code("fr"), Some(Language::Fr));
        assert_eq!(Language::from_code("fr-CA"), Some(Language::Fr));
        assert_eq!(Language::from_code("fr_FR"), Some(Language::Fr));
        assert_eq!(Language::from_code("EN-gb"), Some(Language::En));
        assert_eq!(Language::from_code("en_US.UTF-8"), Some(Language::En));
        assert_eq!(Language::from_code("de-DE"), None);
        assert_eq!(Language::from_code(""), None);
        assert_eq!(Language::from_code("C"), None);
    }

    #[test]
    fn the_choice_wins_then_the_system_then_english() {
        let system = |codes: &[&str]| codes.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        assert_eq!(
            resolve(Some(Language::Fr), &system(&["en-US"])),
            Language::Fr
        );
        assert_eq!(resolve(None, &system(&["fr-FR", "en"])), Language::Fr);
        assert_eq!(
            resolve(None, &system(&["de-DE", "fr-FR"])),
            Language::Fr,
            "the first one Mirador speaks"
        );
        assert_eq!(resolve(None, &system(&["de-DE", "ja"])), Language::En);
        assert_eq!(resolve(None, &[]), Language::En);
    }

    #[test]
    fn the_languages_the_app_gives_count_over_the_system_call() {
        let codes = |codes: &[&str]| codes.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        let os = || codes(&["en"]);
        // The Mac app gives the Mac's languages: the system's call would return Mirador's own.
        assert_eq!(
            pick_system_languages(None, Some(codes(&["fr-FR", "en-FR"])), os),
            codes(&["fr-FR", "en-FR"])
        );
        assert_eq!(pick_system_languages(None, None, os), codes(&["en"]));
        assert_eq!(
            pick_system_languages(None, Some(vec![]), os),
            codes(&["en"])
        );
        // MIRADOR_LANGUAGE still stands in for both (tests, screenshots).
        assert_eq!(
            pick_system_languages(Some(" en ".into()), Some(codes(&["fr-FR"])), os),
            codes(&["en"])
        );
        assert_eq!(
            pick_system_languages(Some(" ".into()), Some(codes(&["fr-FR"])), os),
            codes(&["fr-FR"])
        );
    }

    #[test]
    fn plural_rules_differ_on_zero() {
        assert!(Language::Fr.is_singular(0));
        assert!(Language::Fr.is_singular(1));
        assert!(!Language::Fr.is_singular(2));
        assert!(!Language::En.is_singular(0));
        assert!(Language::En.is_singular(1));
        assert!(!Language::En.is_singular(2));
    }

    #[test]
    fn placeholders_take_their_value_in_any_order() {
        assert_eq!(fill("{0} sur {1}", &[&3, &"5"]), "3 sur 5");
        assert_eq!(fill("{1}, {0}", &[&"lundi", &"7"]), "7, lundi");
        assert_eq!(fill("{0}{0}", &[&"a"]), "aa");
        assert_eq!(fill("{2} {x} {} {", &[&1]), "{2} {x} {} {");
        assert_eq!(fill("sans valeur", &[]), "sans valeur");
        assert_eq!(fill("é{0}è", &[&"à"]), "éàè", "multi-byte text around");
    }

    #[test]
    fn french_needs_no_catalog_and_a_missing_text_stays_french() {
        assert!(catalog(Language::Fr).is_empty());
        assert_eq!(text_in(Language::Fr, "Autoriser"), "Autoriser");
        assert_eq!(
            text_in(Language::En, "Un texte que personne n'a traduit"),
            "Un texte que personne n'a traduit"
        );
    }

    #[test]
    fn a_thread_can_borrow_a_language() {
        let inside = with_language(Language::En, || {
            (current(), trn!(2, "{0} demande", "{0} demandes"))
        });
        assert_eq!(inside.0, Language::En);
        assert_eq!(inside.1, "2 requests");
        assert_eq!(
            with_language(Language::Fr, || trn!(0, "{0} demande", "{0} demandes")),
            "0 demande"
        );
        assert_eq!(
            with_language(Language::En, || trn!(0, "{0} demande", "{0} demandes")),
            "0 requests"
        );
        assert_eq!(
            with_language(Language::En, || tr!(
                "Autorisation à donner dans {0}.",
                "Cursor"
            )),
            "Permission to give in Cursor."
        );
    }

    #[test]
    fn a_context_is_never_shown() {
        // What `trc!("un contexte que personne n'a", "Annuler")` looks up.
        let key = "Annuler\u{4}un contexte que personne n'a";
        assert_eq!(text_in(Language::Fr, key), "Annuler");
        assert_eq!(
            text_in(Language::En, key),
            "Annuler",
            "a text without translation stays French, its context left out"
        );
    }

    #[test]
    fn the_english_catalog_reads() {
        let english = catalog(Language::En);
        assert!(!english.is_empty(), "core/locales/en.json is valid JSON");
        assert_eq!(text_in(Language::En, "Autoriser"), "Allow");
    }
}
