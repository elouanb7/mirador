//! What tokens would cost billed by the Claude API, for the « équivalent API » of a
//! conversation. A Pro, Max or Ultra subscription does not pay this: it is a yardstick.
//!
//! Prices in US dollars per million tokens, from platform.claude.com/docs/en/about-claude/pricing
//! (read on 2026-12-07). To update when Anthropic changes them: [`PRICES_DATE`] and the table.
//!
//! - Cache writes: 1.25× the input price for the 5-minute cache, 2× for the 1-hour one (Claude
//!   Code uses the latter); cache reads have their own price per model.
//! - Claude Haiku 5.5 costs more for a request whose prompt (input, cache reads and writes)
//!   exceeds 100,000 tokens: priced answer by answer.
//! - Fast mode doubles every price; US-only inference (`inference_geo: "us"`) adds 10 %; a web
//!   search costs $0.01.

/// When the prices were read (translated where it is shown: [`crate::i18n::translate`]).
pub const PRICES_DATE: &str = tr_key!("7 décembre 2026");
/// Claude Haiku 5.5's higher prices start past this prompt size.
const HAIKU_5_5_LONG_PROMPT: u64 = 100_000;
const WEB_SEARCH_USD: f64 = 0.01;

/// US dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prices {
    pub input: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
    pub cache_read: f64,
    pub output: f64,
}

const fn prices(input: f64, write_5m: f64, write_1h: f64, read: f64, output: f64) -> Prices {
    Prices {
        input,
        cache_write_5m: write_5m,
        cache_write_1h: write_1h,
        cache_read: read,
        output,
    }
}

const FABLE_5_2: Prices = prices(8.0, 10.0, 16.0, 0.20, 40.0);
const FABLE_5_1: Prices = prices(10.0, 12.5, 20.0, 0.25, 50.0);
const FABLE_5: Prices = prices(10.0, 12.5, 20.0, 1.0, 50.0);
const OPUS_5_5: Prices = prices(4.0, 5.0, 8.0, 0.20, 20.0);
const OPUS_5: Prices = prices(5.0, 6.25, 10.0, 0.50, 25.0);
const OPUS_4_1: Prices = prices(15.0, 18.75, 30.0, 1.50, 75.0);
const SONNET_5_5: Prices = prices(2.0, 2.5, 4.0, 0.10, 10.0);
const SONNET_5: Prices = prices(2.0, 2.5, 4.0, 0.20, 10.0);
const SONNET_4: Prices = prices(3.0, 3.75, 6.0, 0.30, 15.0);
const HAIKU_5_5: Prices = prices(0.10, 0.125, 0.20, 0.01, 0.50);
const HAIKU_5_5_LONG: Prices = prices(0.50, 0.625, 1.0, 0.05, 2.50);
const HAIKU_4_5: Prices = prices(1.0, 1.25, 2.0, 0.10, 5.0);

/// `claude-opus-5-5`, `claude-opus-4-5-20251101`, `claude-sonnet-4-6[1m]` → `opus-5-5`,
/// `opus-4-5`, `sonnet-4-6`.
fn family(model: &str) -> String {
    let model = model.trim();
    let model = model.split('[').next().unwrap_or(model);
    let model = model.strip_prefix("claude-").unwrap_or(model);
    let parts: Vec<&str> = model
        .split('-')
        .filter(|part| !(part.len() == 8 && part.bytes().all(|b| b.is_ascii_digit())))
        .collect();
    parts.join("-")
}

/// The prices of a model for a request with this prompt size; `None` for a model the table
/// does not know.
pub fn prices_of(model: &str, prompt_tokens: u64) -> Option<Prices> {
    Some(match family(model).as_str() {
        "fable-5-2" | "mythos-5-2" => FABLE_5_2,
        "fable-5-1" | "mythos-5-1" => FABLE_5_1,
        "fable-5" | "mythos-5" => FABLE_5,
        "opus-5-5" => OPUS_5_5,
        "opus-5" | "opus-4-8" | "opus-4-7" | "opus-4-6" | "opus-4-5" => OPUS_5,
        "opus-4-1" | "opus-4" => OPUS_4_1,
        "sonnet-5-5" => SONNET_5_5,
        "sonnet-5" => SONNET_5,
        "sonnet-4-6" | "sonnet-4-5" | "sonnet-4" => SONNET_4,
        "haiku-5-5" if prompt_tokens > HAIKU_5_5_LONG_PROMPT => HAIKU_5_5_LONG,
        "haiku-5-5" => HAIKU_5_5,
        "haiku-4-5" => HAIKU_4_5,
        _ => return None,
    })
}

/// One answer's tokens, as its `usage` gives them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnswerUsage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
    pub web_searches: u64,
    pub fast: bool,
    pub us_only: bool,
}

/// What each kind of token of an answer cost, in dollars.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cost {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub web_search: f64,
}

impl Cost {
    pub fn total(&self) -> f64 {
        self.input + self.output + self.cache_read + self.cache_write + self.web_search
    }

    pub fn add(&mut self, other: &Cost) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.web_search += other.web_search;
    }
}

/// The API price of one answer; `None` when the model's prices are unknown.
pub fn answer_cost(model: &str, usage: &AnswerUsage) -> Option<Cost> {
    let prompt = usage.input + usage.cache_read + usage.cache_write_5m + usage.cache_write_1h;
    let p = prices_of(model, prompt)?;
    let mut factor = 1.0 / 1_000_000.0;
    if usage.fast {
        factor *= 2.0;
    }
    if usage.us_only {
        factor *= 1.1;
    }
    let tokens = |count: u64, price: f64| count as f64 * price * factor;
    Some(Cost {
        input: tokens(usage.input, p.input),
        output: tokens(usage.output, p.output),
        cache_read: tokens(usage.cache_read, p.cache_read),
        cache_write: tokens(usage.cache_write_5m, p.cache_write_5m)
            + tokens(usage.cache_write_1h, p.cache_write_1h),
        web_search: usage.web_searches as f64 * WEB_SEARCH_USD,
    })
}

/// « 412,30 $ », « 0,04 $ », « < 0,01 $ », « 12 480 $ »; in English "$412.30", "$0.04",
/// "< $0.01", "$12,480".
pub fn dollars(amount: f64) -> String {
    let english = crate::i18n::current() == crate::i18n::Language::En;
    if amount > 0.0 && amount < 0.005 {
        return if english { "< $0.01" } else { "< 0,01\u{a0}$" }.to_string();
    }
    let cents = (amount * 100.0).round() as i64;
    let (units, cents) = (cents / 100, cents % 100);
    if units >= 1_000 {
        let units = units + i64::from(cents >= 50);
        return if english {
            format!("${}", group_thousands(units, ','))
        } else {
            format!("{}\u{a0}$", group_thousands(units, '\u{202f}'))
        };
    }
    if english {
        format!("${units}.{cents:02}")
    } else {
        format!("{units},{cents:02}\u{a0}$")
    }
}

/// « 12 480 » with a narrow no-break space, as French writes it (`separator`); "12,480" in
/// English.
fn group_thousands(n: i64, separator: char) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(separator);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_model_whatever_its_suffix() {
        assert_eq!(prices_of("claude-opus-5-5", 0), Some(OPUS_5_5));
        assert_eq!(prices_of("claude-opus-5", 0), Some(OPUS_5));
        assert_eq!(prices_of("claude-opus-4-5-20251101", 0), Some(OPUS_5));
        assert_eq!(prices_of("claude-opus-4-1-20250805", 0), Some(OPUS_4_1));
        assert_eq!(prices_of("claude-sonnet-4-6[1m]", 0), Some(SONNET_4));
        assert_eq!(prices_of("claude-sonnet-5", 0), Some(SONNET_5));
        assert_eq!(prices_of("claude-fable-5-2", 0), Some(FABLE_5_2));
        assert_eq!(prices_of("claude-haiku-5-5", 100_000), Some(HAIKU_5_5));
        assert_eq!(prices_of("claude-haiku-5-5", 100_001), Some(HAIKU_5_5_LONG));
        assert_eq!(prices_of("<synthetic>", 0), None);
        assert_eq!(prices_of("gpt-5", 0), None);
    }

    #[test]
    fn prices_an_answer_like_the_docs_example() {
        // The pricing page's example: Opus 5.5, 10 k input, 40 k cache reads, 15 k output.
        let usage = AnswerUsage {
            input: 10_000,
            cache_read: 40_000,
            output: 15_000,
            ..AnswerUsage::default()
        };
        let cost = answer_cost("claude-opus-5-5", &usage).unwrap();
        assert!((cost.total() - (0.04 + 0.008 + 0.30)).abs() < 1e-9);

        let writes = AnswerUsage {
            cache_write_5m: 1_000_000,
            cache_write_1h: 1_000_000,
            web_searches: 3,
            fast: true,
            ..AnswerUsage::default()
        };
        let cost = answer_cost("claude-opus-5-5", &writes).unwrap();
        assert!(
            (cost.cache_write - 2.0 * (5.0 + 8.0)).abs() < 1e-9,
            "fast doubles"
        );
        assert!((cost.web_search - 0.03).abs() < 1e-9);
        assert_eq!(answer_cost("claude-unknown-9", &usage), None);
    }

    #[test]
    fn words_dollars_the_french_way() {
        assert_eq!(dollars(412.3), "412,30\u{a0}$");
        assert_eq!(dollars(0.04), "0,04\u{a0}$");
        assert_eq!(dollars(0.001), "< 0,01\u{a0}$");
        assert_eq!(dollars(0.0), "0,00\u{a0}$");
        assert_eq!(dollars(12_480.2), "12\u{202f}480\u{a0}$");
    }

    #[test]
    fn words_dollars_the_english_way() {
        use crate::i18n::{Language, with_language};
        with_language(Language::En, || {
            assert_eq!(dollars(412.3), "$412.30");
            assert_eq!(dollars(0.04), "$0.04");
            assert_eq!(dollars(0.001), "< $0.01");
            assert_eq!(dollars(12_480.2), "$12,480");
        });
    }
}
