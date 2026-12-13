//! The plan's quotas over time (`quota_readings`): each reading Claude Code hands over (status
//! line, `usage_probe`) is kept when it changed, then read back as windows.
//!
//! - A window is told by its `resets_at`: readings whose `resets_at` differ by less than
//!   [`SAME_WINDOW_S`] belong to the same one (Claude Code's times wobble a little).
//! - A 5-hour window starts at `resets_at` − 5 h, a weekly one at `resets_at` − 7 days. Its peak
//!   is the highest use read in it; it reached the limit at [`LIMIT_PERCENT`].
//! - A 5-hour window belongs to the week or month its start falls in, and to every day it
//!   overlaps; a weekly one to every period it overlaps.
//! - A window Mirador got no reading in (Claude Code not running) is unknown, not empty.

use crate::store::{Store, StoreError};
use crate::usage::RateLimits;

/// Readings of one window may give `resets_at` this far apart.
pub const SAME_WINDOW_S: i64 = 10 * 60;
/// A window whose peak reached this used its whole quota.
pub const LIMIT_PERCENT: f64 = 99.5;
pub const FIVE_HOURS_MS: i64 = 5 * 3600 * 1000;
pub const WEEK_MS: i64 = 7 * 24 * 3600 * 1000;

/// One reading of the plan's windows.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct QuotaReading {
    /// When it arrived, in milliseconds.
    pub at: i64,
    /// Used, 0 to 100.
    pub five_hour: Option<f64>,
    /// Unix time, seconds.
    pub five_hour_resets: Option<i64>,
    pub seven_day: Option<f64>,
    pub seven_day_resets: Option<i64>,
}

impl QuotaReading {
    /// `None` when the limits hold neither the 5-hour nor the weekly window.
    pub fn of(limits: &RateLimits, at: i64) -> Option<Self> {
        if limits.five_hour.is_none() && limits.seven_day.is_none() {
            return None;
        }
        Some(Self {
            at,
            five_hour: limits.five_hour.and_then(|w| w.used_percentage),
            five_hour_resets: limits.five_hour.and_then(|w| w.resets_at),
            seven_day: limits.seven_day.and_then(|w| w.used_percentage),
            seven_day_resets: limits.seven_day.and_then(|w| w.resets_at),
        })
    }
}

/// Keeps a reading (called when the limits changed).
pub fn record(store: &Store, limits: &RateLimits, now: i64) -> Result<(), StoreError> {
    match QuotaReading::of(limits, now) {
        Some(reading) => store.add_quota_reading(&reading),
        None => Ok(()),
    }
}

/// A window of the plan, as the readings saw it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// Milliseconds.
    pub start: i64,
    /// When it resets, in milliseconds.
    pub end: i64,
    /// The highest use read, 0 to 100.
    pub peak: f64,
    pub readings: u32,
}

impl Window {
    pub fn reached_limit(&self) -> bool {
        self.peak >= LIMIT_PERCENT
    }
}

/// The windows the readings fall in, oldest first: `(resets_at in seconds, used)` pairs, the
/// window lasting `length_ms`.
pub fn windows(mut readings: Vec<(i64, f64)>, length_ms: i64) -> Vec<Window> {
    readings.sort_by_key(|(resets, _)| *resets);
    let mut windows: Vec<(i64, Window)> = Vec::new();
    for (resets, used) in readings {
        match windows.last_mut() {
            Some((last, window)) if resets - *last < SAME_WINDOW_S => {
                *last = resets;
                window.end = window.end.max(resets * 1000);
                window.start = window.end - length_ms;
                window.peak = window.peak.max(used);
                window.readings += 1;
            }
            _ => windows.push((
                resets,
                Window {
                    start: resets * 1000 - length_ms,
                    end: resets * 1000,
                    peak: used,
                    readings: 1,
                },
            )),
        }
    }
    windows.into_iter().map(|(_, window)| window).collect()
}

/// What the readings say of a period `[from, to)` (milliseconds).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuotaPeriod {
    /// The 5-hour windows that started in it, oldest first.
    pub five_hour: Vec<Window>,
    /// The weekly windows that overlap it, oldest first.
    pub weeks: Vec<Window>,
}

impl QuotaPeriod {
    /// The 5-hour windows that started in `[from, to)` (a week, a month).
    pub fn of(readings: &[QuotaReading], from: i64, to: i64) -> Self {
        Self::read(readings, from, to, |w| w.start >= from && w.start < to)
    }

    /// The 5-hour windows that overlap `[from, to)` (a day: one started the evening before
    /// counts).
    pub fn overlapping(readings: &[QuotaReading], from: i64, to: i64) -> Self {
        Self::read(readings, from, to, |w| w.end > from && w.start < to)
    }

    fn read(readings: &[QuotaReading], from: i64, to: i64, kept: impl Fn(&Window) -> bool) -> Self {
        let five_hour = windows(
            readings
                .iter()
                .filter_map(|r| Some((r.five_hour_resets?, r.five_hour?)))
                .collect(),
            FIVE_HOURS_MS,
        )
        .into_iter()
        .filter(|w| kept(w) && w.peak > 0.0)
        .collect();
        let weeks = windows(
            readings
                .iter()
                .filter_map(|r| Some((r.seven_day_resets?, r.seven_day?)))
                .collect(),
            WEEK_MS,
        )
        .into_iter()
        .filter(|w| w.end > from && w.start < to)
        .collect();
        Self { five_hour, weeks }
    }

    pub fn is_empty(&self) -> bool {
        self.five_hour.is_empty() && self.weeks.is_empty()
    }

    /// The 5-hour windows' average peak; `None` without one.
    pub fn average_peak(&self) -> Option<f64> {
        (!self.five_hour.is_empty()).then(|| {
            self.five_hour.iter().map(|w| w.peak).sum::<f64>() / self.five_hour.len() as f64
        })
    }

    pub fn highest_peak(&self) -> Option<f64> {
        self.five_hour.iter().map(|w| w.peak).reduce(f64::max)
    }

    /// How many 5-hour windows reached the limit.
    pub fn limit_reached(&self) -> usize {
        self.five_hour.iter().filter(|w| w.reached_limit()).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::RateWindow;

    /// 7 December 2026, 0:00 UTC, in seconds.
    const MIDNIGHT_S: i64 = 1_796_601_600;
    const HOUR_S: i64 = 3600;

    fn reading(
        at_s: i64,
        five: f64,
        five_resets: i64,
        week: f64,
        week_resets: i64,
    ) -> QuotaReading {
        QuotaReading {
            at: at_s * 1000,
            five_hour: Some(five),
            five_hour_resets: Some(five_resets),
            seven_day: Some(week),
            seven_day_resets: Some(week_resets),
        }
    }

    #[test]
    fn readings_make_windows_with_their_peak() {
        let week_end = MIDNIGHT_S + 3 * 24 * HOUR_S;
        let readings = [
            // 8:00–13:00, its reset read a minute apart: one window.
            reading(
                MIDNIGHT_S + 9 * HOUR_S,
                10.0,
                MIDNIGHT_S + 13 * HOUR_S,
                40.0,
                week_end,
            ),
            reading(
                MIDNIGHT_S + 11 * HOUR_S,
                64.0,
                MIDNIGHT_S + 13 * HOUR_S + 60,
                44.0,
                week_end,
            ),
            reading(
                MIDNIGHT_S + 12 * HOUR_S,
                30.0,
                MIDNIGHT_S + 13 * HOUR_S,
                45.0,
                week_end,
            ),
            // 14:00–19:00: to the limit.
            reading(
                MIDNIGHT_S + 15 * HOUR_S,
                100.0,
                MIDNIGHT_S + 19 * HOUR_S,
                61.0,
                week_end,
            ),
            // The day before, 22:00–3:00: started before the period.
            reading(
                MIDNIGHT_S - HOUR_S,
                20.0,
                MIDNIGHT_S + 3 * HOUR_S,
                30.0,
                week_end,
            ),
        ];
        let day = QuotaPeriod::of(
            &readings,
            MIDNIGHT_S * 1000,
            (MIDNIGHT_S + 24 * HOUR_S) * 1000,
        );
        assert_eq!(day.five_hour.len(), 2);
        let first = day.five_hour[0];
        assert_eq!(first.start, (MIDNIGHT_S + 8 * HOUR_S + 60) * 1000);
        assert_eq!((first.peak, first.readings), (64.0, 3));
        assert!(!first.reached_limit());
        assert!(day.five_hour[1].reached_limit());
        assert_eq!(day.average_peak(), Some(82.0));
        assert_eq!(day.highest_peak(), Some(100.0));
        assert_eq!(day.limit_reached(), 1);
        // One weekly window, overlapping the day, its peak over every reading.
        assert_eq!(day.weeks.len(), 1);
        assert_eq!(day.weeks[0].peak, 61.0);
        assert_eq!(day.weeks[0].start, (week_end - 7 * 24 * HOUR_S) * 1000);

        // The week after the window: nothing.
        let later = QuotaPeriod::of(
            &readings,
            (week_end + HOUR_S) * 1000,
            (week_end + 8 * 24 * HOUR_S) * 1000,
        );
        assert!(later.is_empty());
        assert_eq!(later.average_peak(), None);
        assert_eq!(later.limit_reached(), 0);

        // A day sees the window started the evening before too.
        let overlapping = QuotaPeriod::overlapping(
            &readings,
            MIDNIGHT_S * 1000,
            (MIDNIGHT_S + 24 * HOUR_S) * 1000,
        );
        assert_eq!(overlapping.five_hour.len(), 3);
        assert_eq!(
            overlapping.five_hour[0].start,
            (MIDNIGHT_S - 2 * HOUR_S) * 1000
        );
        assert_eq!(overlapping.weeks, day.weeks);
        // The day after: the windows ended.
        let next_day = QuotaPeriod::overlapping(
            &readings,
            (MIDNIGHT_S + 24 * HOUR_S) * 1000,
            (MIDNIGHT_S + 48 * HOUR_S) * 1000,
        );
        assert!(next_day.five_hour.is_empty());
        assert_eq!(next_day.weeks.len(), 1);
    }

    #[test]
    fn keeps_the_readings_that_hold_a_window() {
        let store = Store::open_in_memory().unwrap();
        let limits = RateLimits {
            five_hour: Some(RateWindow {
                used_percentage: Some(12.0),
                resets_at: Some(MIDNIGHT_S),
            }),
            ..RateLimits::default()
        };
        record(&store, &limits, 1_000).unwrap();
        record(&store, &RateLimits::default(), 2_000).unwrap();
        let readings = store.quota_readings(0, 10_000).unwrap();
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].five_hour, Some(12.0));
        assert_eq!(readings[0].seven_day_resets, None);
        assert_eq!(store.first_quota_reading().unwrap(), Some(1_000));
        assert!(store.quota_readings(1_001, 10_000).unwrap().is_empty());
    }
}
