//! The plan's usage limits, the documented way only: Claude Code hands `rate_limits` to the
//! status line command (`mirador-hook statusline`), which forwards them to Mirador.
//!
//! What the status line receives (code.claude.com/docs/en/statusline): `rate_limits.five_hour`
//! and `rate_limits.seven_day`, each with `used_percentage` (0 to 100) and `resets_at` (Unix
//! time, seconds). Only for Pro, Max and Ultra subscribers, after the first API response; each
//! window may be missing, and Claude Code drops one once its `resets_at` has passed. Mirador
//! never reads the account's token to ask Anthropic itself.

use crate::store::{Store, StoreError};
use chrono::{Datelike, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The plan's usage page on claude.ai: a click on the usage opens it.
pub const USAGE_PAGE_URL: &str = "https://claude.ai/settings/usage";

/// Where the last reading is kept (settings table).
pub const USAGE_SETTING: &str = "usage_rate_limits";
/// The same reading is written again at most this often (its date moves forward).
const REWRITE_SAME_MS: i64 = 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RateWindow {
    /// 0 to 100.
    pub used_percentage: Option<f64>,
    /// Unix time, seconds.
    pub resets_at: Option<i64>,
}

/// The plan's windows. Pro and Max have a 5-hour window and a weekly one; some plans also cap
/// a model over the week. Each window may be missing (Claude Code drops a window once reset,
/// and a plan without that limit never has it).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RateLimits {
    pub five_hour: Option<RateWindow>,
    pub seven_day: Option<RateWindow>,
    /// The week's limit on Opus alone (`get_usage` only; the status line does not give it).
    pub seven_day_opus: Option<RateWindow>,
    /// The week's limit on Sonnet alone (`get_usage` only).
    pub seven_day_sonnet: Option<RateWindow>,
}

impl RateLimits {
    /// Reads the `rate_limits` object of the status line's input; `None` when it holds no
    /// window Mirador knows.
    pub fn parse(value: &Value) -> Option<Self> {
        let window = |key: &str| -> Option<RateWindow> {
            let window = value.get(key)?.as_object()?;
            let number = |key: &str| match window.get(key)? {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            };
            let used = number("used_percentage")
                .filter(|p| p.is_finite())
                .map(|p| p.clamp(0.0, 100.0));
            let resets = number("resets_at")
                .filter(|t| t.is_finite() && *t > 0.0)
                .map(|t| t as i64);
            (used.is_some() || resets.is_some()).then_some(RateWindow {
                used_percentage: used,
                resets_at: resets,
            })
        };
        let limits = Self {
            five_hour: window("five_hour"),
            seven_day: window("seven_day"),
            ..Self::default()
        };
        limits.has_any().then_some(limits)
    }

    fn has_any(&self) -> bool {
        self.five_hour.is_some()
            || self.seven_day.is_some()
            || self.seven_day_opus.is_some()
            || self.seven_day_sonnet.is_some()
    }

    /// Reads the `rate_limits` of Claude Code's `get_usage` answer (`usage_probe`): each window
    /// has `utilization` (0 to 100, `utilization_precise` with decimals) and `resets_at` (an
    /// ISO 8601 date). `None` when it holds no window Mirador knows.
    pub fn parse_usage_reply(value: &Value) -> Option<Self> {
        let window = |key: &str| -> Option<RateWindow> {
            let window = value.get(key)?.as_object()?;
            let used = ["utilization_precise", "utilization"]
                .iter()
                .find_map(|key| window.get(*key)?.as_f64())
                .filter(|p| p.is_finite())
                .map(|p| p.clamp(0.0, 100.0));
            let resets = window
                .get("resets_at")
                .and_then(Value::as_str)
                .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
                .map(|at| at.timestamp());
            (used.is_some() || resets.is_some()).then_some(RateWindow {
                used_percentage: used,
                resets_at: resets,
            })
        };
        let limits = Self {
            five_hour: window("five_hour"),
            seven_day: window("seven_day"),
            seven_day_opus: window("seven_day_opus"),
            seven_day_sonnet: window("seven_day_sonnet"),
        };
        limits.has_any().then_some(limits)
    }

    /// Without the windows whose reset time has passed.
    pub fn current(&self, now_ms: i64) -> Self {
        let keep =
            |w: Option<RateWindow>| w.filter(|w| w.resets_at.is_none_or(|at| at * 1000 > now_ms));
        Self {
            five_hour: keep(self.five_hour),
            seven_day: keep(self.seven_day),
            seven_day_opus: keep(self.seven_day_opus),
            seven_day_sonnet: keep(self.seven_day_sonnet),
        }
    }
}

/// The last reading and when it arrived.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub received_at: i64,
    pub limits: RateLimits,
}

pub fn load(store: &Store) -> Result<Option<Reading>, StoreError> {
    Ok(store
        .setting(USAGE_SETTING)?
        .and_then(|text| serde_json::from_str(&text).ok()))
}

/// Keeps a new reading. Returns whether the limits changed (the apps then redraw); the same
/// limits only move the date forward, once a minute at most. A change also goes to the quotas'
/// history (`recap::quota`).
pub fn record(store: &Store, limits: &RateLimits, now: i64) -> Result<bool, StoreError> {
    let previous = load(store)?;
    let changed = previous.is_none_or(|p| p.limits != *limits);
    let stale = previous.is_none_or(|p| now - p.received_at >= REWRITE_SAME_MS);
    if changed || stale {
        let reading = Reading {
            received_at: now,
            limits: *limits,
        };
        let text = serde_json::to_string(&reading).unwrap_or_default();
        store.set_setting(USAGE_SETTING, &text)?;
    }
    // « Activité » keeps every change; the reading stands without it.
    if changed {
        if let Err(error) = crate::recap::quota::record(store, limits, now) {
            eprintln!("mirador: cannot keep the quota reading: {error}");
        }
    }
    Ok(changed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    FiveHours,
    Week,
    WeekOpus,
    WeekSonnet,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageWindow {
    pub kind: WindowKind,
    /// « 5 heures », « Semaine ».
    pub name: String,
    pub used_percent: Option<f64>,
    /// Milliseconds.
    pub resets_at: Option<i64>,
    /// « 42 % · reprise à 16:00 », « 18 % · reprise jeudi 09:00 ».
    pub detail: String,
    /// « 42 % ».
    pub percent_label: Option<String>,
    /// « Reprise à 16:00 », « Reprise jeudi 09:00 ».
    pub reset_label: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Usage {
    pub windows: Vec<UsageWindow>,
    /// When the reading arrived, in milliseconds.
    pub updated_at: i64,
}

/// What to show, in local time; `None` when nothing is left to show (never received, or every
/// window has reset since).
pub fn present(reading: &Reading, now: i64) -> Option<Usage> {
    present_in(reading, now, &chrono::Local)
}

fn present_in<Tz: TimeZone>(reading: &Reading, now: i64, tz: &Tz) -> Option<Usage> {
    let limits = reading.limits.current(now);
    let windows: Vec<UsageWindow> = [
        (WindowKind::FiveHours, limits.five_hour),
        (WindowKind::Week, limits.seven_day),
        (WindowKind::WeekOpus, limits.seven_day_opus),
        (WindowKind::WeekSonnet, limits.seven_day_sonnet),
    ]
    .into_iter()
    .filter_map(|(kind, window)| {
        let window = window?;
        Some(UsageWindow {
            kind,
            name: match kind {
                WindowKind::FiveHours => tr!("5 heures"),
                WindowKind::Week => tr!("Semaine"),
                WindowKind::WeekOpus => tr!("Semaine · Opus"),
                WindowKind::WeekSonnet => tr!("Semaine · Sonnet"),
            }
            .to_string(),
            used_percent: window.used_percentage,
            resets_at: window.resets_at.map(|s| s * 1000),
            detail: detail(window, now, tz),
            percent_label: window.used_percentage.map(percent),
            reset_label: window
                .resets_at
                .and_then(|at| reset_words(at, now, tz))
                .map(|words| capitalized(&words)),
        })
    })
    .collect();
    (!windows.is_empty()).then_some(Usage {
        windows,
        updated_at: reading.received_at,
    })
}

fn detail<Tz: TimeZone>(window: RateWindow, now: i64, tz: &Tz) -> String {
    let parts: Vec<String> = [
        window.used_percentage.map(percent),
        window.resets_at.and_then(|at| reset_words(at, now, tz)),
    ]
    .into_iter()
    .flatten()
    .collect();
    parts.join(" · ")
}

/// « reprise à 16:00 » → « Reprise à 16:00 ».
fn capitalized(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// « 42 % » (English: "42%").
fn percent(value: f64) -> String {
    tr!("{0} %", value.round() as i64)
}

/// « reprise à 16:00 » today, « reprise demain 01:00 », « reprise jeudi 09:00 ».
fn reset_words<Tz: TimeZone>(resets_at_s: i64, now_ms: i64, tz: &Tz) -> Option<String> {
    let at = tz.timestamp_opt(resets_at_s, 0).single()?;
    let now = tz.timestamp_millis_opt(now_ms).single()?;
    let time = format!(
        "{:02}:{:02}",
        chrono::Timelike::hour(&at),
        chrono::Timelike::minute(&at)
    );
    let days = at
        .date_naive()
        .signed_duration_since(now.date_naive())
        .num_days();
    Some(match days {
        ..=0 => tr!("reprise à {0}", time),
        1 => tr!("reprise demain {0}", time),
        _ => tr!(
            "reprise {0} {1}",
            crate::present::weekday_name(at.weekday()),
            time
        ),
    })
}

/// The status line Mirador prints in the terminal: « 5 h 42 % · semaine 18 % »; `None` when
/// Claude Code sent no window. In French whatever the setting: `mirador-hook` prints it, in a
/// process that does not read Mirador's settings.
pub fn terminal_line(limits: &RateLimits, now: i64) -> Option<String> {
    let limits = limits.current(now);
    let parts: Vec<String> = [("5 h", limits.five_hour), ("semaine", limits.seven_day)]
        .into_iter()
        .filter_map(|(name, window)| {
            Some(format!(
                "{name} {} %",
                window?.used_percentage?.round() as i64
            ))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    /// Friday 4 December 2026, 14:00 UTC.
    const NOW: i64 = 1_796_392_800_000;

    #[test]
    fn reads_what_the_status_line_receives() {
        let limits = RateLimits::parse(&json!({
            "five_hour": {"used_percentage": 42.4, "resets_at": 1_796_400_000},
            "seven_day": {"used_percentage": "18", "resets_at": 1_796_634_000},
            "seven_day_opus": {"used_percentage": 3}
        }))
        .unwrap();
        assert_eq!(
            limits.five_hour,
            Some(RateWindow {
                used_percentage: Some(42.4),
                resets_at: Some(1_796_400_000)
            })
        );
        assert_eq!(limits.seven_day.unwrap().used_percentage, Some(18.0));
        assert_eq!(RateLimits::parse(&json!({})), None);
        assert_eq!(RateLimits::parse(&json!(null)), None);
        assert_eq!(RateLimits::parse(&json!({"five_hour": "x"})), None);
        let only_week = RateLimits::parse(&json!({"seven_day": {"used_percentage": 120}})).unwrap();
        assert_eq!(only_week.five_hour, None);
        assert_eq!(only_week.seven_day.unwrap().used_percentage, Some(100.0));
    }

    #[test]
    fn words_in_local_time() {
        let paris = FixedOffset::east_opt(3600).unwrap();
        let reading = Reading {
            received_at: NOW - 5_000,
            limits: RateLimits {
                // 16:00 in Paris, the same day.
                five_hour: Some(RateWindow {
                    used_percentage: Some(42.4),
                    resets_at: Some(NOW / 1000 + 3600),
                }),
                // Thursday 09:00 in Paris.
                seven_day: Some(RateWindow {
                    used_percentage: Some(18.0),
                    resets_at: Some(NOW / 1000 + 6 * 86_400 - 6 * 3600),
                }),
                ..RateLimits::default()
            },
        };
        let usage = present_in(&reading, NOW, &paris).unwrap();
        assert_eq!(usage.updated_at, NOW - 5_000);
        assert_eq!(usage.windows[0].name, "5 heures");
        assert_eq!(usage.windows[0].detail, "42 % · reprise à 16:00");
        assert_eq!(usage.windows[0].resets_at, Some(NOW + 3_600_000));
        assert_eq!(usage.windows[1].name, "Semaine");
        assert_eq!(usage.windows[1].detail, "18 % · reprise jeudi 09:00");

        // After midnight, the next day.
        let night = RateWindow {
            used_percentage: None,
            resets_at: Some(NOW / 1000 + 10 * 3600),
        };
        assert_eq!(detail(night, NOW, &paris), "reprise demain 01:00");

        // Once the five hours have reset, only the week is left; then nothing.
        let later = present_in(&reading, NOW + 3_600_000, &paris).unwrap();
        assert_eq!(later.windows.len(), 1);
        assert_eq!(later.windows[0].kind, WindowKind::Week);
        assert!(present_in(&reading, NOW + 6 * 86_400_000, &paris).is_none());
    }

    #[test]
    fn words_in_english() {
        use crate::i18n::{Language, with_language};
        let paris = FixedOffset::east_opt(3600).unwrap();
        let reading = Reading {
            received_at: NOW,
            limits: RateLimits {
                five_hour: Some(RateWindow {
                    used_percentage: Some(42.4),
                    resets_at: Some(NOW / 1000 + 3600),
                }),
                seven_day: Some(RateWindow {
                    used_percentage: Some(18.0),
                    resets_at: Some(NOW / 1000 + 6 * 86_400 - 6 * 3600),
                }),
                ..RateLimits::default()
            },
        };
        with_language(Language::En, || {
            let usage = present_in(&reading, NOW, &paris).unwrap();
            assert_eq!(usage.windows[0].name, "5 hours");
            assert_eq!(usage.windows[0].detail, "42% · resets at 16:00");
            assert_eq!(usage.windows[0].percent_label.as_deref(), Some("42%"));
            assert_eq!(
                usage.windows[0].reset_label.as_deref(),
                Some("Resets at 16:00")
            );
            assert_eq!(usage.windows[1].name, "Week");
            assert_eq!(usage.windows[1].detail, "18% · resets Thursday 09:00");
            let night = RateWindow {
                used_percentage: None,
                resets_at: Some(NOW / 1000 + 10 * 3600),
            };
            assert_eq!(detail(night, NOW, &paris), "resets tomorrow 01:00");
        });
    }

    #[test]
    fn the_terminal_line() {
        let limits = RateLimits {
            five_hour: Some(RateWindow {
                used_percentage: Some(41.6),
                resets_at: None,
            }),
            seven_day: Some(RateWindow {
                used_percentage: Some(18.0),
                resets_at: Some(NOW / 1000 + 60),
            }),
            ..RateLimits::default()
        };
        assert_eq!(
            terminal_line(&limits, NOW).as_deref(),
            Some("5 h 42 % · semaine 18 %")
        );
        assert_eq!(
            terminal_line(&limits, NOW + 120_000).as_deref(),
            Some("5 h 42 %")
        );
        assert_eq!(terminal_line(&RateLimits::default(), NOW), None);
    }

    #[test]
    fn keeps_the_last_reading() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(load(&store).unwrap(), None);
        let limits = RateLimits {
            five_hour: Some(RateWindow {
                used_percentage: Some(10.0),
                resets_at: None,
            }),
            seven_day: None,
            ..RateLimits::default()
        };
        assert!(record(&store, &limits, 1_000).unwrap());
        assert!(!record(&store, &limits, 2_000).unwrap());
        assert_eq!(load(&store).unwrap().unwrap().received_at, 1_000);
        assert!(!record(&store, &limits, 70_000).unwrap());
        assert_eq!(load(&store).unwrap().unwrap().received_at, 70_000);
        let more = RateLimits {
            five_hour: Some(RateWindow {
                used_percentage: Some(11.0),
                resets_at: None,
            }),
            ..limits
        };
        assert!(record(&store, &more, 71_000).unwrap());
        assert_eq!(load(&store).unwrap().unwrap().limits, more);
        // Each change is kept for « Activité »; the same limits are not.
        let kept: Vec<i64> = store
            .quota_readings(0, i64::MAX)
            .unwrap()
            .iter()
            .map(|r| r.at)
            .collect();
        assert_eq!(kept, vec![1_000, 71_000]);
    }
}
