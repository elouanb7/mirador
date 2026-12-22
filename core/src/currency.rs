//! « Monnaie » : the currency the « équivalent API » shows in. Anthropic's prices are in US
//! dollars ([`crate::pricing`]), and so are the amounts Mirador keeps; they are converted when
//! they are put into words ([`words`]), at the European Central Bank's rate of the day.
//!
//! The rates come in one public file, without a key or an account, and the request says nothing
//! of the user. It is only made when the amounts show in another currency than the dollar
//! ([`needs_rates`]): when Mirador starts, then every few hours ([`crate::server`]). The last
//! rates read are kept in the settings' table, for a start without a network. Until a first
//! reading, amounts stay in dollars and say so: never a rate made up.
//!
//! Like the language, the currency is process-wide: the server applies the setting when it
//! starts, when it changes and when new rates arrive.

use crate::i18n::{self, Language};
use crate::store::{Store, StoreError};
use crate::transcript::tokens::short_count;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// The European Central Bank's reference rates, one euro in each currency. Published on working
/// days around 16:00 in Frankfurt.
pub const RATES_URL: &str = "https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml";
/// The rates are read again past this age: they change once a day.
pub const RATES_MAX_AGE_MS: i64 = 6 * 3600 * 1000;
const RATES_SETTING: &str = "exchange_rates";
const TIMEOUT: Duration = Duration::from_secs(10);
/// The file is about 2 kB.
const MAX_FILE_BYTES: u64 = 256 * 1024;

/// A currency of the « Monnaie » menu.
#[derive(Debug, PartialEq, Eq)]
pub struct Currency {
    /// ISO 4217: what the setting holds.
    pub code: &'static str,
    /// Its name, to translate ([`Currency::name`]).
    name: &'static str,
    /// `None` for the currencies whose symbol others share (`$`, `kr`): their code is shown.
    symbol: Option<&'static str>,
    /// Amounts are written without cents.
    whole: bool,
    /// The countries that use it (ISO 3166), for « Système ».
    regions: &'static str,
}

const fn currency(
    code: &'static str,
    name: &'static str,
    symbol: Option<&'static str>,
    whole: bool,
    regions: &'static str,
) -> Currency {
    Currency {
        code,
        name,
        symbol,
        whole,
        regions,
    }
}

static DOLLAR: Currency = currency("USD", tr_key!("Dollar américain"), Some("$"), false, "US");

/// The euro and the currencies the European Central Bank gives a rate for, besides [`DOLLAR`].
#[rustfmt::skip]
static OTHERS: [Currency; 29] = [
    currency("EUR", tr_key!("Euro"), Some("€"), false,
        "AD AT BE BG CY DE EE ES FI FR GR HR IE IT LT LU LV MC ME MT NL PT SI SK SM VA XK"),
    currency("AUD", tr_key!("Dollar australien"), None, false, "AU"),
    currency("BRL", tr_key!("Réal brésilien"), Some("R$"), false, "BR"),
    currency("CAD", tr_key!("Dollar canadien"), None, false, "CA"),
    currency("CHF", tr_key!("Franc suisse"), None, false, "CH LI"),
    currency("CNY", tr_key!("Yuan chinois"), None, false, "CN"),
    currency("CZK", tr_key!("Couronne tchèque"), None, false, "CZ"),
    currency("DKK", tr_key!("Couronne danoise"), None, false, "DK GL FO"),
    currency("GBP", tr_key!("Livre sterling"), Some("£"), false, "GB"),
    currency("HKD", tr_key!("Dollar de Hong Kong"), None, false, "HK"),
    currency("HUF", tr_key!("Forint hongrois"), None, true, "HU"),
    currency("IDR", tr_key!("Roupie indonésienne"), None, true, "ID"),
    currency("ILS", tr_key!("Shekel israélien"), Some("₪"), false, "IL"),
    currency("INR", tr_key!("Roupie indienne"), Some("₹"), false, "IN"),
    currency("ISK", tr_key!("Couronne islandaise"), None, true, "IS"),
    currency("JPY", tr_key!("Yen japonais"), Some("¥"), true, "JP"),
    currency("KRW", tr_key!("Won sud-coréen"), Some("₩"), true, "KR"),
    currency("MXN", tr_key!("Peso mexicain"), None, false, "MX"),
    currency("MYR", tr_key!("Ringgit malaisien"), None, false, "MY"),
    currency("NOK", tr_key!("Couronne norvégienne"), None, false, "NO"),
    currency("NZD", tr_key!("Dollar néo-zélandais"), None, false, "NZ"),
    currency("PHP", tr_key!("Peso philippin"), Some("₱"), false, "PH"),
    currency("PLN", tr_key!("Zloty polonais"), None, false, "PL"),
    currency("RON", tr_key!("Leu roumain"), None, false, "RO"),
    currency("SEK", tr_key!("Couronne suédoise"), None, false, "SE"),
    currency("SGD", tr_key!("Dollar de Singapour"), None, false, "SG"),
    currency("THB", tr_key!("Baht thaïlandais"), Some("฿"), false, "TH"),
    currency("TRY", tr_key!("Livre turque"), Some("₺"), false, "TR"),
    currency("ZAR", tr_key!("Rand sud-africain"), None, false, "ZA"),
];

impl Currency {
    pub fn from_code(code: &str) -> Option<&'static Currency> {
        all().find(|c| c.code.eq_ignore_ascii_case(code.trim()))
    }

    /// In the interface's language.
    pub fn name(&self) -> String {
        i18n::translate(self.name)
    }

    fn is_dollar(&self) -> bool {
        self.code == DOLLAR.code
    }
}

fn all() -> impl Iterator<Item = &'static Currency> {
    std::iter::once(&DOLLAR).chain(&OTHERS)
}

/// The currencies of the menu, by name in the interface's language.
pub fn menu() -> Vec<&'static Currency> {
    let mut currencies: Vec<_> = all().collect();
    currencies.sort_by_key(|c| c.name().to_lowercase());
    currencies
}

// MARK: - « Système »

static SYSTEM: RwLock<Option<&'static Currency>> = RwLock::new(None);

/// The system's currency as the app reads it (the Mac's « Région »); one Mirador cannot convert
/// to counts as none. To call before the server starts.
pub fn set_system(code: Option<&str>) {
    let found = code.and_then(Currency::from_code);
    *SYSTEM.write().unwrap_or_else(|e| e.into_inner()) = found;
}

/// What « Système » means here: the currency the app read, else the one of the country in the
/// system's languages (« fr-CH »), else the dollar.
pub fn system() -> &'static Currency {
    let read = *SYSTEM.read().unwrap_or_else(|e| e.into_inner());
    read.or_else(|| of_locales(&i18n::system_languages()))
        .unwrap_or(&DOLLAR)
}

fn of_locales(locales: &[String]) -> Option<&'static Currency> {
    let region = locales.iter().find_map(|locale| {
        locale
            .split(['.', '@'])
            .next()?
            .split(['-', '_'])
            .skip(1)
            .find(|part| part.len() == 2)
            .map(str::to_ascii_uppercase)
    })?;
    all().find(|c| c.regions.split(' ').any(|r| r == region))
}

// MARK: - Rates

/// The rates of a day, as the bank gives them: one euro in each currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rates {
    pub date: NaiveDate,
    /// When Mirador read them (milliseconds).
    pub read_at: i64,
    per_euro: BTreeMap<String, f64>,
}

impl Rates {
    /// One dollar in `currency`.
    fn per_dollar(&self, currency: &Currency) -> Option<f64> {
        let dollars_per_euro = self.per_euro.get(DOLLAR.code)?;
        let per_euro = match currency.code {
            "EUR" => 1.0,
            code => *self.per_euro.get(code)?,
        };
        Some(per_euro / dollars_per_euro)
    }
}

/// Reads the bank's file. `None` without a date, or without the dollar, which every conversion
/// goes through.
fn parse(xml: &str, read_at: i64) -> Option<Rates> {
    let mut date = None;
    let mut per_euro = BTreeMap::new();
    for tag in xml.split("<Cube").skip(1) {
        let tag = tag.split('>').next().unwrap_or_default();
        if let Some(day) = attribute(tag, "time") {
            date = day.parse::<NaiveDate>().ok();
        }
        let (Some(code), Some(rate)) = (attribute(tag, "currency"), attribute(tag, "rate")) else {
            continue;
        };
        if let (Some(currency), Ok(rate)) = (Currency::from_code(code), rate.parse::<f64>())
            && rate.is_finite()
            && rate > 0.0
        {
            per_euro.insert(currency.code.to_string(), rate);
        }
    }
    per_euro.contains_key(DOLLAR.code).then_some(Rates {
        date: date?,
        read_at,
        per_euro,
    })
}

/// `name='value'` or `name="value"` in a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let rest = tag.split_once(&format!(" {name}="))?.1;
    let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    rest[1..].split(quote).next()
}

/// Asks the European Central Bank for the day's rates. Waits on the network.
pub fn download(now: i64) -> Result<Rates, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    let mut response = agent.get(RATES_URL).call().map_err(|e| e.to_string())?;
    let text = response
        .body_mut()
        .with_config()
        .limit(MAX_FILE_BYTES)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse(&text, now).ok_or_else(|| "unreadable rates".to_string())
}

/// The last rates read; an unreadable record counts as none.
pub fn load(store: &Store) -> Result<Option<Rates>, StoreError> {
    Ok(store
        .setting(RATES_SETTING)?
        .and_then(|text| serde_json::from_str(&text).ok()))
}

pub fn save(store: &Store, rates: &Rates) -> Result<(), StoreError> {
    let text = serde_json::to_string(rates).unwrap_or_default();
    store.set_setting(RATES_SETTING, &text)
}

// MARK: - The currency shown

/// How amounts show now.
#[derive(Debug, Clone, PartialEq)]
enum Shown {
    Dollars,
    /// Another currency is chosen, and no rate was ever read: still dollars.
    Waiting,
    Converted {
        currency: &'static Currency,
        per_dollar: f64,
        date: NaiveDate,
    },
}

static CURRENT: RwLock<Option<Arc<Shown>>> = RwLock::new(None);

thread_local! {
    static OVERRIDE: RefCell<Option<Arc<Shown>>> = const { RefCell::new(None) };
}

fn current() -> Arc<Shown> {
    OVERRIDE
        .with_borrow(Clone::clone)
        .or_else(|| CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone())
        .unwrap_or_else(|| Arc::new(Shown::Dollars))
}

/// The setting's currency (`None`: the system's).
fn chosen(choice: Option<&str>) -> &'static Currency {
    choice.and_then(Currency::from_code).unwrap_or_else(system)
}

fn shown(currency: &'static Currency, rates: Option<&Rates>) -> Shown {
    if currency.is_dollar() {
        return Shown::Dollars;
    }
    rates
        .and_then(|rates| {
            Some(Shown::Converted {
                currency,
                per_dollar: rates.per_dollar(currency)?,
                date: rates.date,
            })
        })
        .unwrap_or(Shown::Waiting)
}

/// Applies a « Monnaie » setting with the last rates read. Returns whether the amounts change.
pub fn apply(choice: Option<&str>, rates: Option<&Rates>) -> bool {
    let next = Arc::new(shown(chosen(choice), rates));
    let mut current = CURRENT.write().unwrap_or_else(|e| e.into_inner());
    if current.as_ref() == Some(&next) {
        return false;
    }
    *current = Some(next);
    true
}

/// Whether the setting needs rates at all: never for the dollar.
pub fn needs_rates(choice: Option<&str>) -> bool {
    !chosen(choice).is_dollar()
}

/// Runs `f` with amounts in `code` at `per_dollar` on this thread alone (tests).
#[cfg(test)]
pub fn with_currency<T>(code: &str, per_dollar: f64, date: &str, f: impl FnOnce() -> T) -> T {
    let next = Arc::new(Shown::Converted {
        currency: Currency::from_code(code).expect("a known currency"),
        per_dollar,
        date: date.parse().expect("a date"),
    });
    let previous = OVERRIDE.replace(Some(next));
    let result = f();
    OVERRIDE.set(previous);
    result
}

/// The code of the currency amounts show in now (`USD` while the rates are missing).
pub fn shown_code() -> &'static str {
    match *current() {
        Shown::Converted { currency, .. } => currency.code,
        Shown::Dollars | Shown::Waiting => DOLLAR.code,
    }
}

// MARK: - Words

/// An amount in dollars, in the currency shown: « 412,30 $ », « 379,00 € », « 0,04 € »,
/// « < 0,01 € », « 12 480 CHF », « 66 459 ¥ », « 6,8 M IDR »; in English "$412.30", "€379.00",
/// "< €0.01", "CHF 12,480".
pub fn words(dollars: f64) -> String {
    match *current() {
        Shown::Converted {
            currency,
            per_dollar,
            ..
        } => format(dollars * per_dollar, currency),
        Shown::Dollars | Shown::Waiting => format(dollars, &DOLLAR),
    }
}

/// « 1 $ = 0,919 € le 9 décembre 2026 »: the rate in use; `None` in dollars.
pub fn rate_label() -> Option<String> {
    let Shown::Converted {
        currency,
        per_dollar,
        date,
    } = *current()
    else {
        return None;
    };
    Some(tr!(
        "1 $ = {0} le {1}",
        with_unit(&rate_number(per_dollar), currency),
        day(date)
    ))
}

/// The rate in use and its source, or why the amounts are in dollars although another currency
/// is chosen; `None` in dollars by choice.
pub fn status() -> Option<String> {
    match *current() {
        Shown::Dollars => None,
        Shown::Waiting => {
            Some(tr!("Cours du jour pas encore lu : les montants restent en dollars.").to_string())
        }
        Shown::Converted { .. } => {
            rate_label().map(|rate| tr!("Cours de la Banque centrale européenne : {0}.", rate))
        }
    }
}

/// With its year, whatever the year: an old rate must show as one.
fn day(date: NaiveDate) -> String {
    crate::present::date_in_year(date, NaiveDate::MIN)
}

fn is_english() -> bool {
    i18n::current() == Language::En
}

fn with_unit(number: &str, currency: &Currency) -> String {
    match (currency.symbol, is_english()) {
        (Some(symbol), true) => format!("{symbol}{number}"),
        (None, true) => format!("{}\u{a0}{number}", currency.code),
        (symbol, false) => format!("{number}\u{a0}{}", symbol.unwrap_or(currency.code)),
    }
}

fn format(amount: f64, currency: &Currency) -> String {
    let smallest = if currency.whole { 1.0 } else { 0.01 };
    if amount > 0.0 && amount < smallest / 2.0 {
        let least = if currency.whole {
            "1".to_string()
        } else {
            decimals(0.01, 2)
        };
        return format!("< {}", with_unit(&least, currency));
    }
    let number = if amount >= 999_999.5 {
        short_count(amount.round() as u64)
    } else if currency.whole || amount >= 999.995 {
        grouped(amount.round() as i64)
    } else {
        decimals(amount, 2)
    };
    with_unit(&number, currency)
}

/// A rate with the figures that count: « 0,919 », « 161,19 », « 18 375 ».
fn rate_number(rate: f64) -> String {
    match rate {
        r if r >= 1_000.0 => grouped(r.round() as i64),
        r if r >= 10.0 => decimals(r, 2),
        r => decimals(r, 3),
    }
}

/// « 0,04 »; in English "0.04".
fn decimals(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if is_english() {
        text
    } else {
        text.replace('.', ",")
    }
}

/// « 12 480 » with a narrow no-break space, as French writes it; "12,480" in English.
fn grouped(n: i64) -> String {
    let separator = if is_english() { ',' } else { '\u{202f}' };
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::with_language;

    /// Cut from the bank's file of 9 December 2026.
    const FILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gesmes:Envelope xmlns:gesmes="http://www.gesmes.org/xml/2002-08-01" xmlns="http://www.ecb.int/vocabulary/2002-08-01/eurofxref">
	<gesmes:subject>Reference rates</gesmes:subject>
	<Cube>
		<Cube time='2026-12-09'>
			<Cube currency='USD' rate='1.0880'/>
			<Cube currency='JPY' rate='175.38'/>
			<Cube currency="GBP" rate="0.83390"/>
			<Cube currency='IDR' rate='19992.38'/>
			<Cube currency='CHF' rate='0.9303'/>
			<Cube currency='XXX' rate='3.2'/>
			<Cube currency='SEK' rate='N/A'/>
		</Cube>
	</Cube>
</gesmes:Envelope>"#;

    fn rates() -> Rates {
        parse(FILE, 42).expect("the file reads")
    }

    fn per_dollar(code: &str) -> Option<f64> {
        rates().per_dollar(Currency::from_code(code).unwrap())
    }

    #[test]
    fn reads_the_banks_file() {
        let rates = rates();
        assert_eq!(rates.date, NaiveDate::from_ymd_opt(2026, 12, 9).unwrap());
        assert_eq!(rates.read_at, 42);
        // A currency unknown to Mirador, or a rate that is no number, is left out.
        assert_eq!(rates.per_euro.len(), 5);
        assert!((per_dollar("EUR").unwrap() - 1.0 / 1.088).abs() < 1e-9);
        assert!((per_dollar("JPY").unwrap() - 175.38 / 1.088).abs() < 1e-9);
        assert_eq!(per_dollar("SEK"), None);
    }

    #[test]
    fn refuses_a_file_it_cannot_use() {
        assert_eq!(parse("", 0), None);
        assert_eq!(parse("<html>Maintenance</html>", 0), None);
        assert_eq!(parse(&FILE.replace("USD", "ZZZ"), 0), None, "no dollar");
        assert_eq!(parse(&FILE.replace("1.0880", "0"), 0), None, "zero");
        assert_eq!(parse(&FILE.replace("2026-12-09", "soon"), 0), None);
    }

    #[test]
    fn keeps_the_rates_in_the_base() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(load(&store).unwrap(), None);
        save(&store, &rates()).unwrap();
        assert_eq!(load(&store).unwrap(), Some(rates()));
        store.set_setting(RATES_SETTING, "{}").unwrap();
        assert_eq!(load(&store).unwrap(), None);
    }

    #[test]
    fn words_dollars() {
        assert_eq!(words(412.3), "412,30\u{a0}$");
        assert_eq!(words(0.04), "0,04\u{a0}$");
        assert_eq!(words(0.001), "< 0,01\u{a0}$");
        assert_eq!(words(0.0), "0,00\u{a0}$");
        assert_eq!(words(999.996), "1\u{202f}000\u{a0}$");
        assert_eq!(words(12_480.2), "12\u{202f}480\u{a0}$");
        with_language(Language::En, || {
            assert_eq!(words(412.3), "$412.30");
            assert_eq!(words(0.04), "$0.04");
            assert_eq!(words(0.001), "< $0.01");
            assert_eq!(words(12_480.2), "$12,480");
        });
        assert_eq!(status(), None);
        assert_eq!(rate_label(), None);
    }

    #[test]
    fn words_other_currencies() {
        with_currency("EUR", 1.0 / 1.088, "2026-12-09", || {
            assert_eq!(shown_code(), "EUR");
            assert_eq!(words(412.3), "378,95\u{a0}€");
            assert_eq!(words(0.001), "< 0,01\u{a0}€");
            assert_eq!(
                rate_label().as_deref(),
                Some("1 $ = 0,919\u{a0}€ le 9 décembre 2026")
            );
            assert!(status().unwrap().contains("Banque centrale européenne"));
            with_language(Language::En, || {
                assert_eq!(words(412.3), "€378.95");
                assert_eq!(
                    rate_label().as_deref(),
                    Some("$1 = €0.919 on December 9, 2026")
                );
            });
        });
        with_currency("CHF", 0.855, "2026-12-09", || {
            assert_eq!(words(412.3), "352,52\u{a0}CHF");
            with_language(Language::En, || assert_eq!(words(412.3), "CHF\u{a0}352.52"));
        });
        // No cents, and millions in short: the tables' columns stay the same.
        with_currency("JPY", 161.19, "2026-12-09", || {
            assert_eq!(words(412.3), "66\u{202f}459\u{a0}¥");
            assert_eq!(words(0.04), "6\u{a0}¥");
            assert_eq!(words(0.001), "< 1\u{a0}¥");
        });
        with_currency("IDR", 18_375.0, "2026-12-09", || {
            assert_eq!(words(412.3), "7,6\u{a0}M\u{a0}IDR");
            assert_eq!(
                rate_label().as_deref(),
                Some("1 $ = 18\u{202f}375\u{a0}IDR le 9 décembre 2026")
            );
        });
    }

    #[test]
    fn stays_in_dollars_without_a_rate() {
        let euro = Currency::from_code("eur").unwrap();
        assert_eq!(shown(euro, None), Shown::Waiting);
        assert_eq!(
            shown(Currency::from_code("SEK").unwrap(), Some(&rates())),
            Shown::Waiting
        );
        assert_eq!(shown(&DOLLAR, Some(&rates())), Shown::Dollars);
        assert!(matches!(
            shown(euro, Some(&rates())),
            Shown::Converted { .. }
        ));
        let previous = OVERRIDE.replace(Some(Arc::new(Shown::Waiting)));
        assert_eq!(words(1.0), "1,00\u{a0}$");
        assert_eq!(shown_code(), "USD");
        assert!(status().unwrap().contains("dollars"));
        OVERRIDE.set(previous);
    }

    #[test]
    fn the_dollar_needs_no_request() {
        assert!(!needs_rates(Some("USD")));
        assert!(needs_rates(Some("EUR")));
    }

    #[test]
    fn finds_the_systems_currency() {
        let of = |locale: &str| of_locales(&[locale.to_string()]).map(|c| c.code);
        assert_eq!(of("fr-FR"), Some("EUR"));
        assert_eq!(of("fr_CH.UTF-8"), Some("CHF"));
        assert_eq!(of("en-GB"), Some("GBP"));
        assert_eq!(of("zh-Hans-CN"), Some("CNY"));
        assert_eq!(of("en-US"), Some("USD"));
        assert_eq!(of("fr"), None);
        assert_eq!(of("fr-SN"), None, "a currency the bank gives no rate for");
    }

    #[test]
    fn every_currency_is_there_once() {
        let mut codes: Vec<_> = menu().iter().map(|c| c.code).collect();
        assert_eq!(codes.len(), 30);
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 30);
        assert_eq!(menu()[0].name(), "Baht thaïlandais");
    }
}
