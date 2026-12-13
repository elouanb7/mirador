//! « Monnaie » : the currency the « équivalent API » shows in (`mirador_core::currency`). The
//! amounts reach the apps already converted and worded; these fill the menu in Réglages.

use mirador_core::currency::{self, Currency};
use mirador_core::tr;

/// A currency of the menu, after « Système ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CurrencyOption {
    /// What `SettingsView.currency` holds: `EUR`.
    pub code: String,
    /// « Euro (EUR) ».
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CurrencyMenu {
    /// « Système (EUR) ».
    pub system_label: String,
    /// By name, in the interface's language.
    pub options: Vec<CurrencyOption>,
    /// The rate in use and its day, or why amounts are still in dollars; `None` in dollars by
    /// choice.
    pub status: Option<String>,
}

/// The « Monnaie » menu. To read again when the core tells of a change: the rate comes a moment
/// after the choice.
#[uniffi::export]
pub fn currency_menu() -> CurrencyMenu {
    CurrencyMenu {
        system_label: tr!("Système ({0})", currency::system().code),
        options: currency::menu().into_iter().map(option).collect(),
        status: currency::status(),
    }
}

fn option(currency: &Currency) -> CurrencyOption {
    CurrencyOption {
        code: currency.code.to_string(),
        label: format!("{} ({})", currency.name(), currency.code),
    }
}

/// The currency amounts show in now (`EUR`): `USD` as long as no rate was read.
#[uniffi::export]
pub fn shown_currency() -> String {
    currency::shown_code().to_string()
}

/// The currency of the system's region, as the app reads it, for « Système ». Before the core
/// starts; without it, the core goes by the country in the system's languages.
#[uniffi::export]
pub fn set_system_currency(code: Option<String>) {
    currency::set_system(code.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_lists_the_currencies_by_name() {
        let menu = currency_menu();
        assert_eq!(menu.options.len(), 30);
        assert!(menu.system_label.starts_with("Système ("));
        let euro = menu.options.iter().find(|o| o.code == "EUR").unwrap();
        assert_eq!(euro.label, "Euro (EUR)");
        let labels: Vec<_> = menu
            .options
            .iter()
            .map(|o| o.label.to_lowercase())
            .collect();
        assert!(labels.is_sorted());
    }
}
