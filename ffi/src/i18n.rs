//! « Langue » : the interface's language, and the catalogs the Mac app translates its own texts
//! with (`mirador_core::i18n`). The texts the core writes come already translated. The app keeps
//! the catalog of the language in use, and asks again when the settings change.

use mirador_core::i18n::{self, Language};
use std::collections::HashMap;

/// A language of the « Langue » menu, after « Système ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LanguageOption {
    /// `fr`, `en`: what `SettingsView.language` holds.
    pub code: String,
    /// Its name in itself (« Français », « English »).
    pub name: String,
}

/// The languages Mirador speaks, in the menu's order.
#[uniffi::export]
pub fn interface_languages() -> Vec<LanguageOption> {
    Language::ALL
        .into_iter()
        .map(|language| LanguageOption {
            code: language.code().to_string(),
            name: language.native_name().to_string(),
        })
        .collect()
}

/// The interface's language now (`fr`, `en`): the one chosen in the settings, else the system's
/// (English when Mirador does not speak it). Before the core starts, the system's.
#[uniffi::export]
pub fn interface_language() -> String {
    i18n::current().code().to_string()
}

/// The Mac's languages, the most preferred first (`fr-FR`, `en-FR`), for « Système »: the
/// system's call made by the core returns the app's own, where the language chosen in Mirador
/// is written. Before the core starts, and again when they change. Returns whether the
/// interface's language changed (on « Système »): the app reads its state again.
#[uniffi::export]
pub fn set_system_languages(codes: Vec<String>) -> bool {
    i18n::set_system_languages(codes)
}

/// The translations into `code` (French text → translation). Empty for French, which needs
/// none, and for a language Mirador does not speak.
#[uniffi::export]
pub fn interface_catalog(code: String) -> HashMap<String, String> {
    Language::from_code(&code)
        .map(|language| {
            i18n::catalog(language)
                .iter()
                .map(|(key, text)| (key.to_string(), text.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// The setting as the FFI carries it: a code, `None` for « Système ».
pub(crate) fn choice_code(choice: Option<Language>) -> Option<String> {
    choice.map(|language| language.code().to_string())
}

/// A code back into the setting; an unknown one is « Système ».
pub(crate) fn choice(code: Option<&str>) -> Option<Language> {
    code.and_then(Language::from_code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_lists_french_then_english() {
        let codes: Vec<_> = interface_languages().into_iter().map(|l| l.code).collect();
        assert_eq!(codes, ["fr", "en"]);
    }

    #[test]
    fn the_catalogs_cross_the_bridge() {
        assert!(interface_catalog("fr".into()).is_empty());
        assert!(interface_catalog("tlh".into()).is_empty());
        let english = interface_catalog("en".into());
        assert_eq!(english.get("Autoriser").map(String::as_str), Some("Allow"));
    }

    #[test]
    fn an_unknown_code_is_the_system() {
        assert_eq!(choice(Some("en")), Some(Language::En));
        assert_eq!(choice(Some("tlh")), None);
        assert_eq!(choice(None), None);
        assert_eq!(choice_code(Some(Language::Fr)).as_deref(), Some("fr"));
    }
}
