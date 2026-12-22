//! « Activité » : a day, a week or a month of work at a glance, and the ones before. Tokens and
//! their API price, the time Claude was at work, the sessions and the active days, day by day (or
//! hour by hour) and workspace by workspace, and how much of the plan's quotas the 5-hour and
//! weekly windows used.
//!
//! - [`history`] keeps each session's days from the transcripts (Claude Code deletes them after
//!   30 days; Mirador keeps the figures); [`quota`] keeps every quota reading.
//! - Weeks start on Monday, local time. A period is `[start, end)` in local dates; the current
//!   one runs to its normal end, its days to come shown empty (`is_future`), so a week always
//!   has seven bars and a month all its days. A day has its 24 hours instead, those to come
//!   shown empty, and the thread of its workspaces (« Fil de la journée »).
//! - Active time is the union of the minutes of every session (two sessions at once count once).
//! - The comparison sets the tokens against the period before, over as many days as have passed
//!   of the current one (today included); none when that stretch used no token. Today is set
//!   against the day before up to the same hour (the current one whole), when its rows tell
//!   their hours.
//! - The workspaces are those of the registry, each day's folder attached as the sessions are
//!   (`detect::attach`); the others make « Non classé ».
//!
//! Every word and figure is made here, so the Windows and Linux interface draws the same.

pub mod history;
pub mod quota;

use crate::detect;
use crate::i18n::Language;
use crate::model::Workspace;
use crate::present;
use crate::server::ServerHandle;
use crate::store::{Store, StoreError};
use crate::timeline::{Figures, RANKED_LINES};
use crate::transcript::tokens::{cost_note, short_count};
use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use history::{DayMinutes, DayUsage, HOURS_PER_DAY, HourTokens, MINUTES_PER_DAY};
use quota::{QuotaPeriod, QuotaReading, Window};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// The page goes back this far at most (27 years of days, under two centuries of weeks).
const OLDEST_OFFSET: i32 = -10_000;
/// « Fil de la journée »: a workspace's silences this long or shorter (in minutes) do not cut
/// its bar, as « Journée » draws its segments (`timeline::ACTIVITY_GAP_MS`).
const SEGMENT_GAP_MINUTES: u32 = (crate::timeline::ACTIVITY_GAP_MS / 60_000) as u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecapKind {
    Day,
    Week,
    Month,
}

/// A local day, a week (from Monday) or a calendar month, in local dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Period {
    pub kind: RecapKind,
    /// 0: the current one; −1: the one before…
    pub offset: i32,
    pub start: NaiveDate,
    /// The day after its last one.
    pub end: NaiveDate,
}

impl Period {
    /// The period `offset` steps from the one holding `today` (a later one is the current one).
    pub fn of(kind: RecapKind, offset: i32, today: NaiveDate) -> Self {
        let offset = offset.clamp(OLDEST_OFFSET, 0);
        let current = match kind {
            RecapKind::Day => today,
            RecapKind::Week => today - Days::new(u64::from(today.weekday().num_days_from_monday())),
            RecapKind::Month => today.with_day(1).unwrap_or(today),
        };
        let back = offset.unsigned_abs();
        let start = match kind {
            RecapKind::Day => current.checked_sub_days(Days::new(u64::from(back))),
            RecapKind::Week => current.checked_sub_days(Days::new(7 * u64::from(back))),
            RecapKind::Month => current.checked_sub_months(Months::new(back)),
        }
        .unwrap_or(current);
        Self::starting(kind, offset, start)
    }

    fn starting(kind: RecapKind, offset: i32, start: NaiveDate) -> Self {
        let end = match kind {
            RecapKind::Day => start.checked_add_days(Days::new(1)),
            RecapKind::Week => start.checked_add_days(Days::new(7)),
            RecapKind::Month => start.checked_add_months(Months::new(1)),
        }
        .unwrap_or(start);
        Self {
            kind,
            offset,
            start,
            end,
        }
    }

    /// The period just before.
    pub fn previous(&self) -> Self {
        let start = match self.kind {
            RecapKind::Day => self.start.checked_sub_days(Days::new(1)),
            RecapKind::Week => self.start.checked_sub_days(Days::new(7)),
            RecapKind::Month => self.start.checked_sub_months(Months::new(1)),
        }
        .unwrap_or(self.start);
        Self::starting(self.kind, self.offset.saturating_sub(1), start)
    }

    /// Its days, in order.
    pub fn days(&self) -> impl Iterator<Item = NaiveDate> + '_ {
        self.start.iter_days().take_while(|day| *day < self.end)
    }

    pub fn length(&self) -> u32 {
        (self.end - self.start).num_days().max(0) as u32
    }

    /// Its days up to `today` included.
    pub fn elapsed(&self, today: NaiveDate) -> u32 {
        if today >= self.end {
            self.length()
        } else if today < self.start {
            0
        } else {
            (today - self.start).num_days() as u32 + 1
        }
    }

    /// The stretch of the period before set against this one: as many days as have passed of
    /// this one, `[start, end)`.
    pub fn compared(&self, today: NaiveDate) -> (NaiveDate, NaiveDate) {
        let previous = self.previous();
        let end = previous
            .start
            .checked_add_days(Days::new(u64::from(self.elapsed(today))))
            .unwrap_or(previous.end)
            .min(previous.end);
        (previous.start, end)
    }

    /// `[start, end)` in milliseconds, from local midnight to local midnight.
    pub fn bounds_ms<Tz: TimeZone>(&self, tz: &Tz) -> (i64, i64) {
        (midnight(self.start, tz), midnight(self.end, tz))
    }
}

/// The moment a local date starts (where midnight does not exist, the first hour that does).
fn midnight<Tz: TimeZone>(date: NaiveDate, tz: &Tz) -> i64 {
    (0..3)
        .find_map(|hour| {
            tz.from_local_datetime(&date.and_hms_opt(hour, 0, 0)?)
                .earliest()
        })
        .map_or_else(
            || {
                date.and_time(chrono::NaiveTime::MIN)
                    .and_utc()
                    .timestamp_millis()
            },
            |at| at.timestamp_millis(),
        )
}

// What is read from the base

/// What a recap is made of, read from the base in one go (under the server's lock: quick).
#[derive(Debug, Clone, Default)]
pub struct RecapData {
    /// The period's days, every session.
    pub rows: Vec<DayUsage>,
    /// The tokens of the stretch compared ([`Period::compared`]; for today, the day before up
    /// to the same hour).
    pub compared_tokens: u64,
    /// The oldest day kept.
    pub first_day: Option<NaiveDate>,
    /// The quota readings around the period (a week on each side: its weekly windows whole).
    pub readings: Vec<QuotaReading>,
    /// When the first quota reading arrived, in milliseconds.
    pub first_reading: Option<i64>,
    pub workspaces: Vec<Workspace>,
}

impl RecapData {
    /// `now`: the local date and time.
    pub fn read<Tz: TimeZone>(
        store: &Store,
        period: &Period,
        now: NaiveDateTime,
        tz: &Tz,
    ) -> Result<Self, StoreError> {
        let (from, to) = period.bounds_ms(tz);
        Ok(Self {
            rows: store.day_usage_between(period.start, period.end)?,
            compared_tokens: compared_tokens(store, period, now)?,
            first_day: store.first_usage_day()?,
            readings: store.quota_readings(from - quota::WEEK_MS, to + quota::WEEK_MS)?,
            first_reading: store.first_quota_reading()?,
            workspaces: store.workspaces()?,
        })
    }
}

/// The tokens of the stretch compared with `period`. Today against the day before up to the
/// same hour, the current one whole (as a week counts today whole); the whole day before when
/// one of its rows does not tell its hours.
fn compared_tokens(store: &Store, period: &Period, now: NaiveDateTime) -> Result<u64, StoreError> {
    let today = now.date();
    let (from, to) = period.compared(today);
    if period.kind == RecapKind::Day && period.start == today {
        let rows = store.day_usage_between(from, to)?;
        if let Some(tokens) = tokens_until(&rows, now.hour() as usize) {
            return Ok(tokens);
        }
    }
    store.usage_tokens_between(from, to)
}

/// The rows' tokens from 0:00 to the end of `hour`; `None` when a row that used some does not
/// tell its hours.
fn tokens_until(rows: &[DayUsage], hour: usize) -> Option<u64> {
    rows.iter()
        .filter(|row| row.tokens > 0)
        .map(|row| row.hours.map(|hours| hours.until(hour)))
        .sum()
}

// What the page shows

/// « Activité » for one day, week or month, ready to show: every text in words, the numbers the
/// charts need beside them.
#[derive(Debug, Clone, PartialEq)]
pub struct Recap {
    pub kind: RecapKind,
    /// The offset shown (0: the current period; never positive).
    pub offset: i32,
    /// « Activité ».
    pub title: String,
    /// « Jour », « Semaine », « Mois »: the choices of the page.
    pub day_label: String,
    pub week_label: String,
    pub month_label: String,
    /// « Aujourd’hui », « Hier », « Mardi 8 décembre », « Semaine du 1er au 7 décembre »,
    /// « Décembre 2026 ».
    pub label: String,
    /// The first and the last day, `2026-12-01`, `2026-12-07` (the same for a day).
    pub first_day: String,
    pub last_day: String,
    /// Something is kept before this period (the « previous » arrow).
    pub has_previous: bool,
    /// A later period exists (offset below 0).
    pub has_next: bool,
    /// « Jour précédent », « Semaine précédente », « Mois suivant »: the arrows' help.
    pub previous_label: String,
    pub next_label: String,
    pub tokens: u64,
    /// « 51,2 M ».
    pub tokens_short: String,
    /// In dollars, the answers that could be priced.
    pub cost: f64,
    /// « ≈ 84,70 $ », « ≈ 84,70 $ + ? » when a model's prices are unknown.
    pub cost_short: String,
    /// What the API equivalent means (a help).
    pub cost_note: String,
    /// Minutes Claude was at work, every session together.
    pub active_minutes: u32,
    /// « 23 h 40 ».
    pub active_label: String,
    pub sessions: u32,
    /// Claude's answers (API calls).
    pub answers: u64,
    pub active_days: u32,
    /// Days of the period up to today (all of them for a past period).
    pub elapsed_days: u32,
    /// Days of the period (1, 7, 28 to 31).
    pub day_count: u32,
    /// The figures of the head of the page, in order.
    pub figures: Vec<RecapFigure>,
    /// Against the period before; `None` when that one used no token.
    pub comparison: Option<RecapComparison>,
    /// « Tokens par jour ».
    pub days_title: String,
    /// Every day of a week or month, in order; empty for a day.
    pub days: Vec<RecapDay>,
    /// « Tokens par heure ».
    pub hours_title: String,
    /// A day's 24 hours, in order; empty for a week or month.
    pub hours: Vec<RecapHour>,
    /// Every row of the day tells its tokens hour by hour. False for a day kept before Mirador
    /// counted them (its transcript since deleted): the hours then carry their active minutes
    /// only (`active_ratio`), their tokens at 0. False for a week or month.
    pub has_hour_tokens: bool,
    /// « Fil de la journée ».
    pub timeline_title: String,
    /// A day's workspaces at work, in the order they started; empty for a week or month.
    pub timeline: Vec<RecapTimelineRow>,
    /// Today: the current local minute of the day (0 to 1 439), where « now » stands on the
    /// thread. `None` for another day, a week or a month.
    pub now_minute: Option<u32>,
    /// « Tokens par workspace ».
    pub workspaces_title: String,
    /// Most tokens first; past [`RANKED_LINES`], the smallest together on the last line.
    pub workspaces: Vec<RecapWorkspace>,
    pub quota: RecapQuota,
    /// « Historique depuis le 3 novembre : … »; `None` before anything is kept.
    pub history_note: Option<String>,
    /// What to show instead of the figures when the period has no activity.
    pub empty_label: Option<String>,
    /// Mirador is reading the conversations now: the figures may grow.
    pub syncing: bool,
}

/// One figure of the head of the page: « Temps actif », « 23 h 40 ».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecapFigure {
    /// « Tokens », « Équivalent API », « Temps actif », « Sessions », then « Jours actifs » (a
    /// week, a month) or « Plage » (a day).
    pub label: String,
    /// « 51,2 M », « ≈ 84,70 $ », « 23 h 40 », « 12 », « 5 », « 09:12 – 23:40 ».
    pub value: String,
    /// « +12 % par rapport à la semaine précédente », « 1 240 réponses », « sur 7 », « 14 h 28
    /// d'amplitude ».
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecapComparison {
    /// Rounded, signed: 12, −8, 0.
    pub percent: i32,
    /// « +12 % par rapport à la semaine précédente », « Autant que le mois précédent ».
    pub label: String,
}

/// One day of the period.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapDay {
    /// `2026-12-07`.
    pub date: String,
    /// Under its bar: « lun. 7 » in a week, « 7 » in a month.
    pub label: String,
    /// « lundi 7 décembre ».
    pub long_label: String,
    pub tokens: u64,
    /// « 4,2 M ».
    pub tokens_short: String,
    pub cost: f64,
    /// « ≈ 7,40 $ ».
    pub cost_short: String,
    pub active_minutes: u32,
    /// « 2 h 10 ».
    pub active_label: String,
    pub sessions: u32,
    /// Its tokens against the period's busiest day, 0 to 1: the bar's height.
    pub ratio: f64,
    /// Its active time against the period's most active day, 0 to 1.
    pub active_ratio: f64,
    pub is_today: bool,
    /// A day still to come (shown empty).
    pub is_future: bool,
    /// « 4,2 M tokens · ≈ 7,40 $ · actif 2 h 10 », « Pas d'activité », « À venir »: a help.
    pub summary: String,
}

/// One hour of a day: a bar of « Tokens par heure ».
#[derive(Debug, Clone, PartialEq)]
pub struct RecapHour {
    /// 0 to 23, local time.
    pub hour: u32,
    /// Under its bar: « 9 h » (English: "9:00").
    pub label: String,
    /// 0 when the day does not tell its hours ([`Recap::has_hour_tokens`]).
    pub tokens: u64,
    /// « 1,2 M ».
    pub tokens_short: String,
    /// Minutes Claude was at work in it, every session together (0 to 60).
    pub active_minutes: u32,
    /// « 42 min ».
    pub active_label: String,
    /// Its tokens against the day's busiest hour, 0 to 1: the bar's height.
    pub ratio: f64,
    /// Its active time against the day's most active hour, 0 to 1.
    pub active_ratio: f64,
    /// Today, the hour now.
    pub is_now: bool,
    /// Today, an hour still to come (shown empty).
    pub is_future: bool,
    /// « 14 h – 15 h : 1,2 M tokens · actif 42 min », « 14 h – 15 h : à venir »: a help.
    pub summary: String,
}

/// A line of « Fil de la journée »: a workspace's stretches at work that day.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapTimelineRow {
    /// `workspace-12`, `unsorted`: as in « Tokens par workspace ».
    pub id: String,
    /// « COO·TOURNÉES », « Non classé ».
    pub label: String,
    pub workspace_id: Option<i64>,
    /// Its sessions' minutes together, the silences of 5 min or less filled, in order.
    pub segments: Vec<RecapSegment>,
    pub tokens: u64,
    /// « 4,2 M ».
    pub tokens_short: String,
    /// Its sessions' minutes together (without the silences filled), as « Tokens par workspace ».
    pub active_minutes: u32,
    /// « 2 h 10 ».
    pub active_label: String,
}

/// A stretch of a day at work, in local minutes of the day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecapSegment {
    /// Its first minute, 0 to 1 439.
    pub start_minute: u32,
    /// The minute after its last one, 1 to 1 440.
    pub end_minute: u32,
    /// « 09:12 – 11:40 »: a help.
    pub label: String,
}

/// A line of « Tokens par workspace ».
#[derive(Debug, Clone, PartialEq)]
pub struct RecapWorkspace {
    /// `workspace-12`, `unsorted`, `others` (the smallest together).
    pub id: String,
    /// « COO·TOURNÉES », « Non classé », « 4 autres ».
    pub label: String,
    pub workspace_id: Option<i64>,
    pub tokens: u64,
    pub tokens_short: String,
    pub cost: f64,
    pub cost_short: String,
    pub active_minutes: u32,
    pub active_label: String,
    pub sessions: u32,
    /// Its tokens against the first line's, 0 to 1: the bar's length.
    pub share: f64,
}

/// « Forfait Claude »: how the period used the plan's windows.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapQuota {
    /// « Forfait Claude ».
    pub title: String,
    /// « Fenêtres de 5 heures ».
    pub five_hour_title: String,
    /// « Quota hebdomadaire ».
    pub weekly_title: String,
    /// 5-hour windows that started in the period (with a reading); for a day, those that
    /// overlap it.
    pub windows_used: u32,
    /// 0 to 100.
    pub average_peak: Option<f64>,
    pub highest_peak: Option<f64>,
    /// 5-hour windows that reached the limit.
    pub limit_reached: u32,
    /// « 14 fenêtres de 5 heures utilisées ».
    pub windows_label: Option<String>,
    /// « Pic moyen 46 % · plus haut 100 % ».
    pub peaks_label: Option<String>,
    /// « Limite atteinte dans 2 fenêtres », « Limite jamais atteinte ».
    pub limit_label: Option<String>,
    /// The 5-hour windows, oldest first.
    pub windows: Vec<RecapQuotaWindow>,
    /// The weekly windows overlapping the period, oldest first (for a day, its week).
    pub weeks: Vec<RecapQuotaWindow>,
    /// Instead of the figures when the period has no window: no reading yet, history starting
    /// later, or no reading in this period.
    pub empty_label: Option<String>,
    /// « Historique des quotas depuis le 9 décembre. » when the readings began within the period.
    pub since_label: Option<String>,
    /// Where the figures come from, and what they miss.
    pub note: String,
}

/// A window of the plan.
#[derive(Debug, Clone, PartialEq)]
pub struct RecapQuotaWindow {
    /// Milliseconds.
    pub start: i64,
    pub end: i64,
    /// The highest use read, 0 to 100.
    pub peak: f64,
    /// « 46 % ».
    pub percent_label: String,
    /// « lun. 7 · 9:00–14:00 » for 5 hours, « Semaine du 1er déc. » for a week.
    pub label: String,
    pub reached_limit: bool,
}

// Server

impl ServerHandle {
    /// « Activité » for the day, week or month `offset` steps back (0: the current one). Reads
    /// the base only: quick enough for each arrow.
    pub fn recap(&self, kind: RecapKind, offset: i32) -> Result<Recap, String> {
        let tz = chrono::Local;
        let now = tz
            .timestamp_millis_opt(crate::util::now_ms())
            .single()
            .map(|at| at.naive_local())
            .unwrap_or_default();
        let period = Period::of(kind, offset, now.date());
        let data = self
            .with_store(|store| RecapData::read(store, &period, now, &tz))
            .map_err(|e| e.to_string())?;
        let syncing = self.recap_syncing();
        Ok(recap(&period, &data, now, &tz, syncing))
    }
}

/// Lays a period out from what the base holds, at the local date and time `now`, in the time
/// zone `tz`.
pub fn recap<Tz: TimeZone>(
    period: &Period,
    data: &RecapData,
    now: NaiveDateTime,
    tz: &Tz,
    syncing: bool,
) -> Recap {
    let today = now.date();
    let (from_ms, to_ms) = period.bounds_ms(tz);
    let current = period.offset == 0;
    let is_day = period.kind == RecapKind::Day;
    let elapsed = period.elapsed(today);

    // Day by day, every session together.
    let mut by_day: BTreeMap<NaiveDate, Totals> = BTreeMap::new();
    for row in &data.rows {
        by_day.entry(row.day).or_default().add(row);
    }
    let mut total = Totals::default();
    for row in &data.rows {
        total.add_figures(row);
    }
    let active_minutes: u32 = by_day.values().map(|day| day.minutes.count()).sum();
    let active_days = by_day
        .values()
        .filter(|day| day.minutes.count() > 0 || day.figures.tokens > 0)
        .count() as u32;
    let most_tokens = by_day.values().map(|d| d.figures.tokens).max().unwrap_or(0);
    let most_active = by_day
        .values()
        .map(|d| d.minutes.count())
        .max()
        .unwrap_or(0);
    let days: Vec<RecapDay> = if is_day {
        Vec::new()
    } else {
        period
            .days()
            .map(|date| {
                let totals = by_day.get(&date).cloned().unwrap_or_default();
                day_view(period.kind, date, today, &totals, most_tokens, most_active)
            })
            .collect()
    };
    // The day's minutes, every session together (a week or month does not use them).
    let day_minutes = if is_day {
        by_day
            .get(&period.start)
            .map(|day| day.minutes)
            .unwrap_or_default()
    } else {
        DayMinutes::default()
    };
    let now_minute = (is_day && period.start == today)
        .then(|| now.hour() * 60 + now.minute())
        .map(|minute| minute.min(MINUTES_PER_DAY as u32 - 1));
    let has_hour_tokens = is_day
        && data
            .rows
            .iter()
            .all(|row| row.hours.is_some() || row.tokens == 0);

    let comparison = (data.compared_tokens > 0)
        .then(|| comparison(period.kind, total.figures.tokens, data.compared_tokens));
    let sessions = total.sessions.len() as u32;
    let last_figure = if is_day {
        span_figure(&day_minutes)
    } else {
        RecapFigure {
            label: tr!("Jours actifs").to_string(),
            value: active_days.to_string(),
            detail: Some(tr!("sur {0}", elapsed)),
        }
    };
    let figures = vec![
        RecapFigure {
            label: tr!("Tokens").to_string(),
            value: total.figures.tokens_short(),
            detail: comparison.as_ref().map(|c| c.label.clone()),
        },
        RecapFigure {
            label: tr!("Équivalent API").to_string(),
            value: total.figures.cost_short(),
            detail: None,
        },
        RecapFigure {
            label: tr!("Temps actif").to_string(),
            value: hours_minutes(active_minutes),
            detail: None,
        },
        RecapFigure {
            label: tr!("Sessions").to_string(),
            value: sessions.to_string(),
            detail: (total.answers > 0).then(|| trn!(total.answers, "{0} réponse", "{0} réponses")),
        },
        last_figure,
    ];

    let empty = data.rows.is_empty();
    let empty_label = empty.then(|| match data.first_day {
        None if syncing => tr!("Lecture de l'historique des conversations…").to_string(),
        Some(first) if period.end <= first => {
            tr!("Pas d'historique avant le {0}.", long_date(first, today))
        }
        _ => match (period.kind, current) {
            (RecapKind::Day, true) => tr!("Pas encore d'activité aujourd'hui.").to_string(),
            (RecapKind::Week, true) => tr!("Pas encore d'activité cette semaine.").to_string(),
            (RecapKind::Month, true) => tr!("Pas encore d'activité ce mois-ci.").to_string(),
            (RecapKind::Day, false) => tr!("Aucune activité ce jour-là.").to_string(),
            (RecapKind::Week, false) => tr!("Aucune activité cette semaine-là.").to_string(),
            (RecapKind::Month, false) => tr!("Aucune activité ce mois-là.").to_string(),
        },
    });
    let history_note = data.first_day.map(|first| {
        tr!(
            "Historique depuis le {0} : Mirador garde ces chiffres même après le nettoyage des conversations par Claude Code.",
            long_date(first, today)
        )
    });
    let has_previous = data.first_day.is_some_and(|first| first < period.start)
        || data.first_reading.is_some_and(|first| first < from_ms);
    let (previous_label, next_label) = match period.kind {
        RecapKind::Day => (tr!("Jour précédent"), tr!("Jour suivant")),
        RecapKind::Week => (tr!("Semaine précédente"), tr!("Semaine suivante")),
        RecapKind::Month => (tr!("Mois précédent"), tr!("Mois suivant")),
    };
    let quota = if is_day {
        QuotaPeriod::overlapping(&data.readings, from_ms, to_ms)
    } else {
        QuotaPeriod::of(&data.readings, from_ms, to_ms)
    };
    let mut attach = Attach::new(&data.workspaces);

    Recap {
        kind: period.kind,
        offset: period.offset,
        title: tr!("Activité").to_string(),
        day_label: tr!("Jour").to_string(),
        week_label: tr!("Semaine").to_string(),
        month_label: tr!("Mois").to_string(),
        label: period_label(period, today),
        first_day: period.start.to_string(),
        last_day: period.end.pred_opt().unwrap_or(period.end).to_string(),
        has_previous,
        has_next: period.offset < 0,
        previous_label: previous_label.to_string(),
        next_label: next_label.to_string(),
        tokens: total.figures.tokens,
        tokens_short: total.figures.tokens_short(),
        cost: total.figures.cost,
        cost_short: total.figures.cost_short(),
        cost_note: cost_note(),
        active_minutes,
        active_label: hours_minutes(active_minutes),
        sessions,
        answers: total.answers,
        active_days,
        elapsed_days: elapsed,
        day_count: period.length(),
        figures,
        comparison,
        days_title: tr!("Tokens par jour").to_string(),
        days,
        hours_title: tr!("Tokens par heure").to_string(),
        hours: if is_day {
            hours_view(&data.rows, &day_minutes, has_hour_tokens, now_minute)
        } else {
            Vec::new()
        },
        has_hour_tokens,
        timeline_title: tr!("Fil de la journée").to_string(),
        timeline: if is_day {
            timeline(&data.rows, &mut attach)
        } else {
            Vec::new()
        },
        now_minute,
        workspaces_title: tr!("Tokens par workspace").to_string(),
        workspaces: ranked_workspaces(&data.rows, &mut attach),
        quota: quota_view(&quota, data.first_reading, (from_ms, to_ms), today, tz),
        history_note,
        empty_label,
        syncing,
    }
}

/// Tokens, minutes and sessions added up.
#[derive(Debug, Clone, Default)]
struct Totals {
    figures: Figures,
    answers: u64,
    minutes: DayMinutes,
    sessions: HashSet<String>,
}

impl Totals {
    /// A row of the same day: its minutes join the others'.
    fn add(&mut self, row: &DayUsage) {
        self.add_figures(row);
        self.minutes.union(&row.minutes);
    }

    fn add_figures(&mut self, row: &DayUsage) {
        self.figures.tokens += row.tokens;
        self.figures.cost += row.cost;
        self.figures.unpriced |= row.unpriced;
        self.answers += u64::from(row.answers);
        self.sessions.insert(row.session_id.clone());
    }
}

fn day_view(
    kind: RecapKind,
    date: NaiveDate,
    today: NaiveDate,
    totals: &Totals,
    most_tokens: u64,
    most_active: u32,
) -> RecapDay {
    let active = totals.minutes.count();
    let tokens = totals.figures.tokens;
    let is_future = date > today;
    let summary = if is_future {
        tr!("À venir").to_string()
    } else if tokens == 0 && active == 0 {
        tr!("Pas d'activité").to_string()
    } else {
        tr!(
            "{0} tokens · {1} · actif {2}",
            totals.figures.tokens_short(),
            totals.figures.cost_short(),
            hours_minutes(active)
        )
    };
    RecapDay {
        date: date.to_string(),
        label: match kind {
            RecapKind::Week => format!("{} {}", weekday_short(date.weekday()), date.day()),
            RecapKind::Month | RecapKind::Day => date.day().to_string(),
        },
        long_label: present::date_words(date),
        tokens,
        tokens_short: totals.figures.tokens_short(),
        cost: totals.figures.cost,
        cost_short: totals.figures.cost_short(),
        active_minutes: active,
        active_label: hours_minutes(active),
        sessions: totals.sessions.len() as u32,
        ratio: ratio(tokens as f64, most_tokens as f64),
        active_ratio: ratio(f64::from(active), f64::from(most_active)),
        is_today: date == today,
        is_future,
        summary,
    }
}

/// A part of `value` against `most`, 0 to 1 (0 when `most` is 0).
fn ratio(value: f64, most: f64) -> f64 {
    if most > 0.0 {
        (value / most).min(1.0)
    } else {
        0.0
    }
}

/// A day's 24 hours: the tokens from the rows' hours (all 0 without `has_tokens`), the active
/// minutes from the day's minutes. `now_minute`: today, the minute now.
fn hours_view(
    rows: &[DayUsage],
    minutes: &DayMinutes,
    has_tokens: bool,
    now_minute: Option<u32>,
) -> Vec<RecapHour> {
    let mut tokens = HourTokens::default();
    if has_tokens {
        for hours in rows.iter().filter_map(|row| row.hours.as_ref()) {
            tokens.add_all(hours);
        }
    }
    let active: Vec<u32> = (0..HOURS_PER_DAY)
        .map(|hour| {
            (hour * 60..hour * 60 + 60)
                .filter(|m| minutes.contains(*m))
                .count() as u32
        })
        .collect();
    let most_tokens = tokens.0.iter().copied().max().unwrap_or(0);
    let most_active = active.iter().copied().max().unwrap_or(0);
    let now_hour = now_minute.map(|minute| minute / 60);
    (0..HOURS_PER_DAY)
        .map(|index| {
            let hour = index as u32;
            let hour_tokens = tokens.get(index);
            let active_minutes = active[index];
            let is_future = now_hour.is_some_and(|now| hour > now);
            let range = trc!("heure du jour", "{0} h – {1} h", hour, hour + 1);
            let summary = if is_future {
                tr!("{0} : à venir", range)
            } else if hour_tokens == 0 && active_minutes == 0 {
                tr!("{0} : pas d'activité", range)
            } else if has_tokens {
                tr!(
                    "{0} : {1} tokens · actif {2}",
                    range,
                    short_count(hour_tokens),
                    hours_minutes(active_minutes)
                )
            } else {
                tr!("{0} : actif {1}", range, hours_minutes(active_minutes))
            };
            RecapHour {
                hour,
                label: trc!("heure du jour", "{0} h", hour),
                tokens: hour_tokens,
                tokens_short: short_count(hour_tokens),
                active_minutes,
                active_label: hours_minutes(active_minutes),
                ratio: ratio(hour_tokens as f64, most_tokens as f64),
                active_ratio: ratio(f64::from(active_minutes), f64::from(most_active)),
                is_now: now_hour == Some(hour),
                is_future,
                summary,
            }
        })
        .collect()
}

/// « Fil de la journée »: a line per workspace at work that day (« Non classé » for the
/// folders of none), in the order they started.
fn timeline(rows: &[DayUsage], attach: &mut Attach) -> Vec<RecapTimelineRow> {
    let mut groups: HashMap<Option<i64>, (DayMinutes, u64)> = HashMap::new();
    for row in rows {
        let (minutes, tokens) = groups.entry(attach.of(row)).or_default();
        minutes.union(&row.minutes);
        *tokens += row.tokens;
    }
    let mut lines: Vec<RecapTimelineRow> = groups
        .into_iter()
        .filter(|(_, (minutes, tokens))| minutes.count() > 0 || *tokens > 0)
        .map(|(id, (minutes, tokens))| {
            let active = minutes.count();
            RecapTimelineRow {
                id: Attach::key(id),
                label: attach.label(id),
                workspace_id: id,
                segments: segments(&minutes, SEGMENT_GAP_MINUTES),
                tokens,
                tokens_short: short_count(tokens),
                active_minutes: active,
                active_label: hours_minutes(active),
            }
        })
        .collect();
    let first =
        |line: &RecapTimelineRow| line.segments.first().map_or(u32::MAX, |s| s.start_minute);
    lines.sort_by(|a, b| first(a).cmp(&first(b)).then_with(|| a.label.cmp(&b.label)));
    lines
}

/// The stretches of a day's minutes at work, those `gap` minutes apart or less joined.
fn segments(minutes: &DayMinutes, gap: u32) -> Vec<RecapSegment> {
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for minute in (0..MINUTES_PER_DAY).filter(|m| minutes.contains(*m)) {
        let minute = minute as u32;
        match spans.last_mut() {
            Some((_, end)) if minute - *end <= gap => *end = minute + 1,
            _ => spans.push((minute, minute + 1)),
        }
    }
    spans
        .into_iter()
        .map(|(start, end)| RecapSegment {
            start_minute: start,
            end_minute: end,
            label: minutes_range(start, end),
        })
        .collect()
}

/// « Plage »: from the day's first minute at work to the end of its last, « 09:12 – 23:40 »,
/// and how long that is, « 14 h 28 d'amplitude ».
fn span_figure(minutes: &DayMinutes) -> RecapFigure {
    let set = || (0..MINUTES_PER_DAY).filter(|m| minutes.contains(*m));
    let span = set()
        .next()
        .zip(set().next_back())
        .map(|(first, last)| (first as u32, last as u32 + 1));
    RecapFigure {
        label: tr!("Plage").to_string(),
        value: span.map_or_else(|| "—".to_string(), |(start, end)| minutes_range(start, end)),
        detail: span.map(|(start, end)| tr!("{0} d'amplitude", hours_minutes(end - start))),
    }
}

/// « 09:12 – 11:40 »: minutes of the day, the end one excluded (1 440 is « 24:00 »).
fn minutes_range(start: u32, end: u32) -> String {
    let clock = |minute: u32| format!("{:02}:{:02}", minute / 60, minute % 60);
    format!("{} – {}", clock(start), clock(end))
}

/// Each folder's workspace, attached as the sessions are (`detect::attach`), looked for once a
/// folder.
struct Attach<'a> {
    workspaces: &'a [Workspace],
    folders: HashMap<String, Option<i64>>,
}

impl<'a> Attach<'a> {
    fn new(workspaces: &'a [Workspace]) -> Self {
        Self {
            workspaces,
            folders: HashMap::new(),
        }
    }

    /// The workspace of a row's folder; `None` for « Non classé ».
    fn of(&mut self, row: &DayUsage) -> Option<i64> {
        if let Some(id) = self.folders.get(&row.cwd) {
            return *id;
        }
        let id = (!row.cwd.is_empty())
            .then(|| detect::attach(self.workspaces, Path::new(&row.cwd)))
            .flatten();
        self.folders.insert(row.cwd.clone(), id);
        id
    }

    /// « COO·TOURNÉES », « Non classé ».
    fn label(&self, id: Option<i64>) -> String {
        id.and_then(|id| self.workspaces.iter().find(|w| w.id == id))
            .map_or_else(
                || present::unsorted().to_string(),
                |w| present::callsign(&w.name, w.client.as_deref()),
            )
    }

    /// `workspace-12`, `unsorted`.
    fn key(id: Option<i64>) -> String {
        id.map_or_else(|| "unsorted".to_string(), |id| format!("workspace-{id}"))
    }
}

/// One line per workspace (« Non classé » for the folders of none), most tokens first; past
/// [`RANKED_LINES`], the smallest together on the last one. Active time is the union of the
/// sessions' minutes, day by day.
fn ranked_workspaces(rows: &[DayUsage], attach: &mut Attach) -> Vec<RecapWorkspace> {
    let mut groups: HashMap<Option<i64>, Group> = HashMap::new();
    for row in rows {
        groups.entry(attach.of(row)).or_default().add(row);
    }
    let mut groups: Vec<(Option<i64>, String, Group)> = groups
        .into_iter()
        .map(|(id, group)| (id, attach.label(id), group))
        .collect();
    groups.sort_by(|a, b| {
        b.2.totals
            .figures
            .tokens
            .cmp(&a.2.totals.figures.tokens)
            .then_with(|| b.2.active().cmp(&a.2.active()))
            .then_with(|| a.1.cmp(&b.1))
    });
    let most = groups
        .first()
        .map_or(1, |(_, _, g)| g.totals.figures.tokens.max(1)) as f64;
    let named = if groups.len() > RANKED_LINES {
        RANKED_LINES - 1
    } else {
        groups.len()
    };
    let rest = groups.split_off(named);
    let mut lines: Vec<RecapWorkspace> = groups
        .into_iter()
        .map(|(id, label, group)| group.line(Attach::key(id), label, id, most))
        .collect();
    if !rest.is_empty() {
        let count = rest.len();
        let mut together = Group::default();
        for (_, _, group) in rest {
            together.absorb(group);
        }
        lines.push(together.line(
            "others".to_string(),
            trn!(count, "{0} autre", "{0} autres"),
            None,
            most,
        ));
    }
    lines
}

/// A workspace's rows: their figures, and their minutes day by day.
#[derive(Debug, Default)]
struct Group {
    totals: Totals,
    days: HashMap<NaiveDate, DayMinutes>,
}

impl Group {
    fn add(&mut self, row: &DayUsage) {
        self.totals.add_figures(row);
        self.days.entry(row.day).or_default().union(&row.minutes);
    }

    fn absorb(&mut self, other: Group) {
        self.totals.figures.tokens += other.totals.figures.tokens;
        self.totals.figures.cost += other.totals.figures.cost;
        self.totals.figures.unpriced |= other.totals.figures.unpriced;
        self.totals.answers += other.totals.answers;
        self.totals.sessions.extend(other.totals.sessions);
        for (day, minutes) in other.days {
            self.days.entry(day).or_default().union(&minutes);
        }
    }

    fn active(&self) -> u32 {
        self.days.values().map(DayMinutes::count).sum()
    }

    fn line(
        &self,
        id: String,
        label: String,
        workspace_id: Option<i64>,
        most: f64,
    ) -> RecapWorkspace {
        let figures = &self.totals.figures;
        let active = self.active();
        RecapWorkspace {
            id,
            label,
            workspace_id,
            tokens: figures.tokens,
            tokens_short: figures.tokens_short(),
            cost: figures.cost,
            cost_short: figures.cost_short(),
            active_minutes: active,
            active_label: hours_minutes(active),
            sessions: self.totals.sessions.len() as u32,
            share: (figures.tokens as f64 / most).min(1.0),
        }
    }
}

/// « +12 % par rapport à la semaine précédente ».
fn comparison(kind: RecapKind, tokens: u64, before: u64) -> RecapComparison {
    let change = (tokens as f64 - before as f64) / before.max(1) as f64 * 100.0;
    let percent = change.round().clamp(-1e6, 1e6) as i32;
    let signed = match percent {
        1.. => format!("+{percent}"),
        ..0 => format!("\u{2212}{}", percent.unsigned_abs()),
        0 => "0".to_string(),
    };
    let amount = tr!("{0} %", signed);
    let label = match (kind, percent) {
        (RecapKind::Day, 0) => tr!("Autant que la veille").to_string(),
        (RecapKind::Week, 0) => tr!("Autant que la semaine précédente").to_string(),
        (RecapKind::Month, 0) => tr!("Autant que le mois précédent").to_string(),
        (RecapKind::Day, _) => tr!("{0} par rapport à la veille", amount),
        (RecapKind::Week, _) => tr!("{0} par rapport à la semaine précédente", amount),
        (RecapKind::Month, _) => tr!("{0} par rapport au mois précédent", amount),
    };
    RecapComparison { percent, label }
}

fn quota_view<Tz: TimeZone>(
    period: &QuotaPeriod,
    first_reading: Option<i64>,
    (from, to): (i64, i64),
    today: NaiveDate,
    tz: &Tz,
) -> RecapQuota {
    let first_date = |at: i64| {
        tz.timestamp_millis_opt(at)
            .single()
            .map(|t| long_date(t.date_naive(), today))
            .unwrap_or_default()
    };
    let since = |at: i64| tr!("Historique des quotas depuis le {0}.", first_date(at));
    let empty_label = period.five_hour.is_empty().then(|| match first_reading {
        None => tr!(
            "Aucun quota relevé pour l'instant : Claude Code les transmet à Mirador pendant qu'il tourne."
        )
        .to_string(),
        Some(first) if first >= to => since(first),
        Some(_) => tr!("Aucun relevé de quota sur cette période.").to_string(),
    });
    let since_label = first_reading
        .filter(|first| *first > from && *first < to)
        .map(since);
    let used = period.five_hour.len();
    let limit = period.limit_reached();
    let window = |w: &Window, label: String| RecapQuotaWindow {
        start: w.start,
        end: w.end,
        peak: w.peak,
        percent_label: percent(w.peak),
        label,
        reached_limit: w.reached_limit(),
    };
    RecapQuota {
        title: tr!("Forfait Claude").to_string(),
        five_hour_title: tr!("Fenêtres de 5 heures").to_string(),
        weekly_title: tr!("Quota hebdomadaire").to_string(),
        windows_used: used as u32,
        average_peak: period.average_peak(),
        highest_peak: period.highest_peak(),
        limit_reached: limit as u32,
        windows_label: (used > 0).then(|| {
            trn!(
                used,
                "{0} fenêtre de 5 heures utilisée",
                "{0} fenêtres de 5 heures utilisées"
            )
        }),
        peaks_label: period
            .average_peak()
            .zip(period.highest_peak())
            .map(|(average, highest)| {
                tr!(
                    "Pic moyen {0} · plus haut {1}",
                    percent(average),
                    percent(highest)
                )
            }),
        limit_label: (used > 0).then(|| match limit {
            0 => tr!("Limite jamais atteinte").to_string(),
            n => trn!(
                n,
                "Limite atteinte dans {0} fenêtre",
                "Limite atteinte dans {0} fenêtres"
            ),
        }),
        windows: period
            .five_hour
            .iter()
            .map(|w| window(w, five_hour_label(w, tz)))
            .collect(),
        weeks: period
            .weeks
            .iter()
            .map(|w| {
                let start = tz
                    .timestamp_millis_opt(w.start)
                    .single()
                    .map(|t| short_date(t.date_naive()))
                    .unwrap_or_default();
                window(w, tr!("Semaine du {0}", start))
            })
            .collect(),
        empty_label,
        since_label,
        note: tr!(
            "Relevés pendant que Claude Code tourne : une fenêtre sans relevé n'apparaît pas."
        )
        .to_string(),
    }
}

/// « lun. 7 · 9:00–14:00 ».
fn five_hour_label<Tz: TimeZone>(window: &Window, tz: &Tz) -> String {
    let Some(start) = tz.timestamp_millis_opt(window.start).single() else {
        return String::new();
    };
    format!(
        "{} {} · {}–{}",
        weekday_short(start.weekday()),
        start.day(),
        present::clock_in(window.start, tz),
        present::clock_in(window.end, tz)
    )
}

// Words

/// « Aujourd’hui », « Hier », « Mardi 8 décembre », « Semaine du 1er au 7 décembre »,
/// « Semaine du 29 décembre 2025 au 4 janvier 2026 », « Décembre 2026 ». The year shows when it
/// is not the current one.
fn period_label(period: &Period, today: NaiveDate) -> String {
    let first = period.start;
    match period.kind {
        RecapKind::Day => day_name(first, today),
        RecapKind::Month => {
            let month = present::month_name(first.month0());
            format!("{} {}", capitalized(month), first.year())
        }
        RecapKind::Week => {
            let last = period.end.pred_opt().unwrap_or(first);
            let with_year = first.year() != last.year() || first.year() != today.year();
            let (day1, month1) = (day_number(first.day()), present::month_name(first.month0()));
            let (day2, month2) = (day_number(last.day()), present::month_name(last.month0()));
            match (first.month() == last.month(), with_year) {
                (true, false) => tr!("Semaine du {0} au {1} {2}", day1, day2, month2),
                (true, true) => tr!(
                    "Semaine du {0} au {1} {2} {3}",
                    day1,
                    day2,
                    month2,
                    last.year()
                ),
                (false, false) => {
                    tr!("Semaine du {0} {1} au {2} {3}", day1, month1, day2, month2)
                }
                (false, true) => tr!(
                    "Semaine du {0} {1} {2} au {3} {4} {5}",
                    day1,
                    month1,
                    first.year(),
                    day2,
                    month2,
                    last.year()
                ),
            }
        }
    }
}

/// « Aujourd’hui », « Hier », « Mardi 8 décembre », « Mardi 9 décembre 2025 » when not this year
/// (English: "Today", "Yesterday", "Tuesday, December 8", "Tuesday, December 9, 2025").
fn day_name(date: NaiveDate, today: NaiveDate) -> String {
    if date == today {
        return tr!("Aujourd’hui").to_string();
    }
    if today.pred_opt() == Some(date) {
        return tr!("Hier").to_string();
    }
    let words = capitalized(&present::date_words(date));
    match (crate::i18n::current(), date.year() == today.year()) {
        (_, true) => words,
        (Language::Fr, false) => format!("{words} {}", date.year()),
        (Language::En, false) => format!("{words}, {}", date.year()),
    }
}

/// « 1er », « 7 » (English: "1", "7").
fn day_number(day: u32) -> String {
    match crate::i18n::current() {
        Language::Fr if day == 1 => "1er".to_string(),
        _ => day.to_string(),
    }
}

/// « 9 décembre », « 9 décembre 2025 » when not this year (English: "December 9",
/// "December 9, 2025").
fn long_date(date: NaiveDate, today: NaiveDate) -> String {
    let day = day_number(date.day());
    let month = present::month_name(date.month0());
    let this_year = date.year() == today.year();
    match (crate::i18n::current(), this_year) {
        (Language::Fr, true) => format!("{day} {month}"),
        (Language::Fr, false) => format!("{day} {month} {}", date.year()),
        (Language::En, true) => format!("{month} {day}"),
        (Language::En, false) => format!("{month} {day}, {}", date.year()),
    }
}

/// « 1er déc. » (English: "Dec 1").
fn short_date(date: NaiveDate) -> String {
    let day = day_number(date.day());
    let month = month_short(date.month0());
    match crate::i18n::current() {
        Language::Fr => format!("{day} {month}"),
        Language::En => format!("{month} {day}"),
    }
}

/// « lun. » (English: "Mon").
fn weekday_short(day: chrono::Weekday) -> &'static str {
    match day {
        chrono::Weekday::Mon => tr!("lun."),
        chrono::Weekday::Tue => tr!("mar."),
        chrono::Weekday::Wed => tr!("mer."),
        chrono::Weekday::Thu => tr!("jeu."),
        chrono::Weekday::Fri => tr!("ven."),
        chrono::Weekday::Sat => tr!("sam."),
        chrono::Weekday::Sun => tr!("dim."),
    }
}

/// « déc. » (English: "Dec"); 0 is January.
fn month_short(month0: u32) -> &'static str {
    match month0 {
        0 => trc!("mois abrégé", "janv."),
        1 => trc!("mois abrégé", "févr."),
        2 => trc!("mois abrégé", "mars"),
        3 => trc!("mois abrégé", "avr."),
        4 => trc!("mois abrégé", "mai"),
        5 => trc!("mois abrégé", "juin"),
        6 => trc!("mois abrégé", "juil."),
        7 => trc!("mois abrégé", "août"),
        8 => trc!("mois abrégé", "sept."),
        9 => trc!("mois abrégé", "oct."),
        10 => trc!("mois abrégé", "nov."),
        _ => trc!("mois abrégé", "déc."),
    }
}

/// « décembre » → « Décembre ».
fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// « 48 min », « 3 h », « 23 h 40 », « 63 h 05 »: hours past a day too.
fn hours_minutes(minutes: u32) -> String {
    match minutes {
        0..60 => format!("{minutes} min"),
        _ if minutes.is_multiple_of(60) => format!("{} h", minutes / 60),
        _ => tr!("{0} h {1}", minutes / 60, format!("{:02}", minutes % 60)),
    }
}

/// « 46 % » (English: "46%").
fn percent(value: f64) -> String {
    tr!("{0} %", value.round() as i64)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::i18n::with_language;
    use crate::model::WorkspaceStatus;
    use chrono::{FixedOffset, LocalResult, NaiveDateTime, Utc};
    use std::path::PathBuf;

    /// Paris in 2026: UTC+1, UTC+2 from 29 March 1:00 UTC to 25 October 1:00 UTC. A time zone
    /// with its changes of hour, without a time zone database.
    #[derive(Debug, Clone, Copy)]
    pub(crate) struct Paris2026;

    const WINTER: i32 = 3600;
    const SUMMER: i32 = 7200;

    impl TimeZone for Paris2026 {
        type Offset = FixedOffset;

        fn from_offset(_: &FixedOffset) -> Self {
            Paris2026
        }

        fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<FixedOffset> {
            self.offset_from_local_datetime(&local.and_time(chrono::NaiveTime::MIN))
        }

        fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<FixedOffset> {
            let fits: Vec<FixedOffset> = [SUMMER, WINTER]
                .into_iter()
                .filter_map(FixedOffset::east_opt)
                .filter(|offset| self.offset_from_utc_datetime(&(*local - *offset)) == *offset)
                .collect();
            match fits.as_slice() {
                [one] => LocalResult::Single(*one),
                [early, late] => LocalResult::Ambiguous(*early, *late),
                _ => LocalResult::None,
            }
        }

        fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
            self.offset_from_utc_datetime(&utc.and_time(chrono::NaiveTime::MIN))
        }

        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
            let at = utc.and_utc().timestamp();
            // 29 March 2026, 1:00 UTC, and 25 October 2026, 1:00 UTC.
            let summer = (1_774_746_000..1_792_890_000).contains(&at);
            FixedOffset::east_opt(if summer { SUMMER } else { WINTER }).unwrap()
        }
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn at(day: NaiveDate, hour: u32, minute: u32) -> NaiveDateTime {
        day.and_hms_opt(hour, minute, 0).unwrap()
    }

    fn noon(day: NaiveDate) -> NaiveDateTime {
        at(day, 12, 0)
    }

    #[test]
    fn weeks_start_on_monday_and_cross_months() {
        // Wednesday 2 December 2026.
        let today = date(2026, 12, 2);
        let week = Period::of(RecapKind::Week, 0, today);
        assert_eq!(
            (week.start, week.end),
            (date(2026, 11, 30), date(2026, 12, 7))
        );
        assert_eq!(week.length(), 7);
        assert_eq!(week.elapsed(today), 3);
        assert_eq!(week.days().count(), 7);
        let before = Period::of(RecapKind::Week, -1, today);
        assert_eq!(
            (before.start, before.end),
            (date(2026, 11, 23), date(2026, 11, 30))
        );
        assert_eq!(before.elapsed(today), 7);
        assert_eq!(week.previous(), before);
        // Three days passed: the same three of the week before.
        assert_eq!(
            week.compared(today),
            (date(2026, 11, 23), date(2026, 11, 26))
        );
        assert_eq!(
            before.compared(today),
            (date(2026, 11, 16), date(2026, 11, 23))
        );
        // A later week is the current one; a Sunday ends its week.
        assert_eq!(Period::of(RecapKind::Week, 3, today), week);
        assert_eq!(Period::of(RecapKind::Week, 0, date(2026, 12, 6)), week);
        // Across a year.
        let new_year = Period::of(RecapKind::Week, 0, date(2027, 1, 1));
        assert_eq!(new_year.start, date(2026, 12, 28));
    }

    #[test]
    fn months_and_their_lengths() {
        let today = date(2026, 12, 9);
        let month = Period::of(RecapKind::Month, 0, today);
        assert_eq!(
            (month.start, month.end),
            (date(2026, 12, 1), date(2027, 1, 1))
        );
        assert_eq!((month.length(), month.elapsed(today)), (31, 9));
        assert_eq!(
            month.compared(today),
            (date(2026, 11, 1), date(2026, 11, 10))
        );
        let year_ago = Period::of(RecapKind::Month, -12, today);
        assert_eq!(
            (year_ago.start, year_ago.end),
            (date(2025, 12, 1), date(2026, 1, 1))
        );
        // 31 March: February is shorter, compared whole.
        let march = Period::of(RecapKind::Month, 0, date(2026, 3, 31));
        assert_eq!(
            march.compared(date(2026, 3, 31)),
            (date(2026, 2, 1), date(2026, 3, 1))
        );
        let january = Period::of(RecapKind::Month, -1, date(2026, 2, 14));
        assert_eq!(
            (january.start, january.end),
            (date(2026, 1, 1), date(2026, 2, 1))
        );
        assert_eq!(january.previous().start, date(2025, 12, 1));
        // Far back stays a month.
        let far = Period::of(RecapKind::Month, i32::MIN, today);
        assert_eq!(far.length(), 31);
        assert_eq!(far.offset, OLDEST_OFFSET);
    }

    #[test]
    fn a_change_of_hour_moves_midnight_not_the_days() {
        // 19 to 25 October 2026: the clocks go back on the 25th, the week lasts 169 hours.
        let week = Period::of(RecapKind::Week, 0, date(2026, 10, 21));
        assert_eq!(
            (week.start, week.end),
            (date(2026, 10, 19), date(2026, 10, 26))
        );
        let (from, to) = week.bounds_ms(&Paris2026);
        assert_eq!(to - from, 169 * 3_600_000);
        // 22:00 UTC on the 18th is midnight in Paris (summer time).
        assert_eq!(from, 1_792_360_800_000);
        // 23 to 29 March: forward on the 29th, 167 hours.
        let spring = Period::of(RecapKind::Week, 0, date(2026, 3, 25));
        let (from, to) = spring.bounds_ms(&Paris2026);
        assert_eq!(to - from, 167 * 3_600_000);
    }

    #[test]
    fn period_labels() {
        let today = date(2026, 12, 9);
        let label = |kind, offset| period_label(&Period::of(kind, offset, today), today);
        assert_eq!(label(RecapKind::Week, 0), "Semaine du 7 au 13 décembre");
        assert_eq!(
            label(RecapKind::Week, -1),
            "Semaine du 30 novembre au 6 décembre"
        );
        assert_eq!(label(RecapKind::Week, -2), "Semaine du 23 au 29 novembre");
        assert_eq!(label(RecapKind::Month, 0), "Décembre 2026");
        let first = Period::of(RecapKind::Week, 0, date(2026, 6, 3));
        assert_eq!(period_label(&first, today), "Semaine du 1er au 7 juin");
        let new_year = Period::of(RecapKind::Week, 0, date(2027, 1, 1));
        assert_eq!(
            period_label(&new_year, date(2027, 1, 1)),
            "Semaine du 28 décembre 2026 au 3 janvier 2027"
        );
        let last_year = Period::of(RecapKind::Week, 0, date(2025, 6, 3));
        assert_eq!(
            period_label(&last_year, today),
            "Semaine du 2 au 8 juin 2025"
        );
        with_language(Language::En, || {
            assert_eq!(label(RecapKind::Week, 0), "Week of December 7–13");
            assert_eq!(
                label(RecapKind::Week, -1),
                "Week of November 30 – December 6"
            );
            assert_eq!(label(RecapKind::Month, 0), "December 2026");
            assert_eq!(period_label(&first, today), "Week of June 1–7");
            assert_eq!(period_label(&last_year, today), "Week of June 2–8, 2025");
            assert_eq!(
                period_label(&new_year, date(2027, 1, 1)),
                "Week of December 28, 2026 – January 3, 2027"
            );
            assert_eq!(short_date(date(2026, 12, 1)), "Dec 1");
            assert_eq!(long_date(date(2025, 12, 9), today), "December 9, 2025");
        });
        assert_eq!(short_date(date(2026, 12, 1)), "1er déc.");
        assert_eq!(long_date(date(2026, 12, 9), today), "9 décembre");
    }

    #[test]
    fn comparisons_in_percent() {
        let up = comparison(RecapKind::Week, 112, 100);
        assert_eq!(up.percent, 12);
        assert_eq!(up.label, "+12 % par rapport à la semaine précédente");
        let down = comparison(RecapKind::Month, 92, 100);
        assert_eq!(down.percent, -8);
        assert_eq!(down.label, "\u{2212}8 % par rapport au mois précédent");
        assert_eq!(
            comparison(RecapKind::Week, 1_002, 1_000).label,
            "Autant que la semaine précédente"
        );
        assert_eq!(comparison(RecapKind::Month, 0, 50).percent, -100);
        assert_eq!(comparison(RecapKind::Month, 350, 100).percent, 250);
        with_language(Language::En, || {
            assert_eq!(
                comparison(RecapKind::Week, 112, 100).label,
                "+12% vs. the previous week"
            );
            assert_eq!(
                comparison(RecapKind::Month, 100, 100).label,
                "Same as the previous month"
            );
        });
    }

    #[test]
    fn hours_go_past_a_day() {
        assert_eq!(hours_minutes(0), "0 min");
        assert_eq!(hours_minutes(48), "48 min");
        assert_eq!(hours_minutes(180), "3 h");
        assert_eq!(hours_minutes(23 * 60 + 40), "23 h 40");
        assert_eq!(hours_minutes(63 * 60 + 5), "63 h 05");
    }

    fn workspace(id: i64, name: &str, folder: &str) -> Workspace {
        Workspace {
            id,
            key: folder.into(),
            name: name.into(),
            client: None,
            folders: vec![PathBuf::from(folder)],
            code_workspace: None,
            keywords: Vec::new(),
            description: None,
            linear_team: None,
            linear_label: None,
            last_opened_at: None,
            status: WorkspaceStatus::Validated,
            sources: Vec::new(),
            pinned: false,
            tags: Vec::new(),
        }
    }

    fn row(day: NaiveDate, session: &str, cwd: &str, tokens: u64, minutes: &[usize]) -> DayUsage {
        let mut bits = DayMinutes::default();
        for m in minutes {
            bits.set(*m);
        }
        DayUsage {
            day,
            session_id: session.into(),
            cwd: cwd.into(),
            tokens,
            cost: tokens as f64 / 1e6,
            unpriced: false,
            answers: 2,
            minutes: bits,
            hours: None,
        }
    }

    fn range(from: usize, to: usize) -> Vec<usize> {
        (from..to).collect()
    }

    #[test]
    fn a_week_day_by_day_and_workspace_by_workspace() {
        let today = date(2026, 12, 9);
        let week = Period::of(RecapKind::Week, 0, today);
        let monday = date(2026, 12, 7);
        let data = RecapData {
            rows: vec![
                // Two sessions at once on Monday, 9:00 to 10:00 and 9:30 to 11:00: 2 hours.
                row(monday, "a", "/w/mirador/core", 3_000_000, &range(540, 600)),
                row(monday, "b", "/w/mirador", 1_000_000, &range(570, 660)),
                row(monday, "c", "/elsewhere", 500_000, &range(700, 710)),
                row(today, "a", "/w/mirador/core", 6_000_000, &range(600, 645)),
            ],
            compared_tokens: 4_000_000,
            first_day: Some(date(2026, 11, 3)),
            readings: Vec::new(),
            first_reading: None,
            workspaces: vec![workspace(1, "Mirador", "/w/mirador")],
        };
        let recap = recap(&week, &data, noon(today), &Utc, false);
        assert_eq!(recap.label, "Semaine du 7 au 13 décembre");
        assert_eq!(
            (recap.first_day.as_str(), recap.last_day.as_str()),
            ("2026-12-07", "2026-12-13")
        );
        assert_eq!(recap.tokens, 10_500_000);
        assert_eq!(recap.tokens_short, "10\u{a0}M");
        assert_eq!(recap.active_minutes, 120 + 10 + 45);
        assert_eq!(recap.active_label, "2 h 55");
        assert_eq!(
            (recap.sessions, recap.answers, recap.active_days),
            (3, 8, 2)
        );
        assert_eq!((recap.elapsed_days, recap.day_count), (3, 7));
        assert!(recap.has_previous && !recap.has_next);
        assert_eq!(recap.previous_label, "Semaine précédente");
        let comparison = recap.comparison.as_ref().unwrap();
        assert_eq!(comparison.percent, 163);
        let labels: Vec<&str> = recap.figures.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Tokens",
                "Équivalent API",
                "Temps actif",
                "Sessions",
                "Jours actifs"
            ]
        );
        assert_eq!(
            recap.figures[0].detail.as_deref(),
            Some("+163 % par rapport à la semaine précédente")
        );
        assert_eq!(recap.figures[3].detail.as_deref(), Some("8 réponses"));
        assert_eq!(recap.figures[4].detail.as_deref(), Some("sur 3"));

        assert_eq!(recap.days.len(), 7);
        let day_labels: Vec<&str> = recap.days.iter().map(|d| d.label.as_str()).collect();
        assert_eq!(
            day_labels,
            [
                "lun. 7", "mar. 8", "mer. 9", "jeu. 10", "ven. 11", "sam. 12", "dim. 13"
            ]
        );
        let monday_view = &recap.days[0];
        assert_eq!((monday_view.active_minutes, monday_view.sessions), (130, 3));
        assert_eq!(monday_view.long_label, "lundi 7 décembre");
        assert_eq!(monday_view.ratio, 4_500_000.0 / 6_000_000.0);
        assert_eq!(monday_view.active_ratio, 1.0);
        assert_eq!(
            monday_view.summary,
            "4,5\u{a0}M tokens · ≈ 4,50\u{a0}$ · actif 2 h 10"
        );
        let wednesday = &recap.days[2];
        assert!(wednesday.is_today && !wednesday.is_future);
        assert_eq!(wednesday.ratio, 1.0);
        assert_eq!(recap.days[1].summary, "Pas d'activité");
        assert!(recap.days[3].is_future);
        assert_eq!(recap.days[3].summary, "À venir");

        // Mirador's sessions together (their minutes united), then « Non classé ».
        let lines: Vec<(&str, &str, u64, u32, u32)> = recap
            .workspaces
            .iter()
            .map(|w| {
                (
                    w.id.as_str(),
                    w.label.as_str(),
                    w.tokens,
                    w.active_minutes,
                    w.sessions,
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                ("workspace-1", "MIRADOR", 10_000_000, 120 + 45, 2),
                ("unsorted", "Non classé", 500_000, 10, 1)
            ]
        );
        assert_eq!(recap.workspaces[0].share, 1.0);
        assert_eq!(recap.workspaces[1].share, 0.05);
        assert_eq!(recap.workspaces[0].workspace_id, Some(1));

        assert!(recap.empty_label.is_none());
        assert!(
            recap
                .history_note
                .as_deref()
                .unwrap()
                .starts_with("Historique depuis le 3 novembre : ")
        );
        // No reading yet.
        assert_eq!(recap.quota.windows_used, 0);
        assert!(recap.quota.windows_label.is_none());
        assert!(
            recap
                .quota
                .empty_label
                .as_deref()
                .unwrap()
                .starts_with("Aucun quota relevé pour l'instant")
        );

        // A month: the days by number.
        let month = Period::of(RecapKind::Month, 0, today);
        let recap = super::recap(&month, &data, noon(today), &Utc, false);
        assert_eq!(recap.days.len(), 31);
        assert_eq!(recap.days[6].label, "7");
        assert_eq!(recap.label, "Décembre 2026");
        assert_eq!(recap.next_label, "Mois suivant");
    }

    #[test]
    fn past_nine_workspaces_the_smallest_go_together() {
        let today = date(2026, 12, 9);
        let week = Period::of(RecapKind::Week, -1, today);
        let workspaces: Vec<Workspace> = (1..=10)
            .map(|id| workspace(id, &format!("W{id}"), &format!("/w/{id}")))
            .collect();
        let rows: Vec<DayUsage> = (1..=10)
            .map(|id| {
                row(
                    date(2026, 12, 1),
                    &format!("s{id}"),
                    &format!("/w/{id}"),
                    id as u64 * 1_000,
                    &[id as usize, 100],
                )
            })
            .collect();
        let data = RecapData {
            rows,
            workspaces,
            ..RecapData::default()
        };
        let recap = recap(&week, &data, noon(today), &Utc, false);
        assert_eq!(recap.workspaces.len(), RANKED_LINES);
        assert_eq!(recap.workspaces[0].label, "W10");
        let others = recap.workspaces.last().unwrap();
        assert_eq!(
            (others.id.as_str(), others.label.as_str()),
            ("others", "3 autres")
        );
        assert_eq!(others.tokens, 6_000);
        // Three sessions, each 2 minutes, one of them shared: 4 minutes.
        assert_eq!((others.active_minutes, others.sessions), (4, 3));
        assert!(recap.comparison.is_none(), "nothing the week before");
        assert!(recap.has_next);
        assert!(!recap.has_previous, "nothing kept before");
    }

    #[test]
    fn empty_periods_say_why() {
        let today = date(2026, 12, 9);
        let empty = |kind, offset, data: &RecapData, syncing| {
            recap(
                &Period::of(kind, offset, today),
                data,
                noon(today),
                &Utc,
                syncing,
            )
            .empty_label
        };
        let nothing = RecapData::default();
        assert_eq!(
            empty(RecapKind::Week, 0, &nothing, true).as_deref(),
            Some("Lecture de l'historique des conversations…")
        );
        assert_eq!(
            empty(RecapKind::Week, 0, &nothing, false).as_deref(),
            Some("Pas encore d'activité cette semaine.")
        );
        assert_eq!(
            empty(RecapKind::Month, 0, &nothing, false).as_deref(),
            Some("Pas encore d'activité ce mois-ci.")
        );
        let kept = RecapData {
            first_day: Some(date(2026, 11, 3)),
            ..RecapData::default()
        };
        assert_eq!(
            empty(RecapKind::Week, -1, &kept, false).as_deref(),
            Some("Aucune activité cette semaine-là.")
        );
        assert_eq!(
            empty(RecapKind::Month, -1, &kept, true).as_deref(),
            Some("Aucune activité ce mois-là.")
        );
        assert_eq!(
            empty(RecapKind::Month, -2, &kept, false).as_deref(),
            Some("Pas d'historique avant le 3 novembre.")
        );
        with_language(Language::En, || {
            assert_eq!(
                empty(RecapKind::Week, 0, &nothing, false).as_deref(),
                Some("No activity this week yet.")
            );
        });
    }

    #[test]
    fn the_plan_week_by_week() {
        let today = date(2026, 12, 9);
        let week = Period::of(RecapKind::Week, 0, today);
        let (from, _) = week.bounds_ms(&Utc);
        let hour = 3_600_000;
        let s = |ms: i64| ms / 1000;
        let reading =
            |at: i64, five: f64, five_end: i64, seven: f64, seven_end: i64| QuotaReading {
                at,
                five_hour: Some(five),
                five_hour_resets: Some(s(five_end)),
                seven_day: Some(seven),
                seven_day_resets: Some(s(seven_end)),
            };
        // The weekly window runs from Wednesday 2 December, 10:00, to the 9th.
        let weekly_end = from + 2 * 24 * hour + 10 * hour;
        let data = RecapData {
            readings: vec![
                reading(from + 10 * hour, 40.0, from + 14 * hour, 50.0, weekly_end),
                reading(from + 13 * hour, 100.0, from + 14 * hour, 61.0, weekly_end),
                reading(from + 30 * hour, 20.0, from + 34 * hour, 64.0, weekly_end),
            ],
            first_reading: Some(from + 10 * hour),
            ..RecapData::default()
        };
        let quota = recap(&week, &data, noon(today), &Utc, false).quota;
        assert_eq!(quota.title, "Forfait Claude");
        assert_eq!(
            (quota.windows_used, quota.limit_reached, quota.highest_peak),
            (2, 1, Some(100.0))
        );
        assert_eq!(quota.average_peak, Some(60.0));
        assert_eq!(
            quota.windows_label.as_deref(),
            Some("2 fenêtres de 5 heures utilisées")
        );
        assert_eq!(
            quota.peaks_label.as_deref(),
            Some("Pic moyen 60 % · plus haut 100 %")
        );
        assert_eq!(
            quota.limit_label.as_deref(),
            Some("Limite atteinte dans 1 fenêtre")
        );
        assert_eq!(quota.windows[0].label, "lun. 7 · 09:00–14:00");
        assert!(quota.windows[0].reached_limit);
        assert_eq!(quota.weeks.len(), 1);
        assert_eq!(quota.weeks[0].label, "Semaine du 2 déc.");
        assert_eq!(quota.weeks[0].percent_label, "64 %");
        assert!(quota.empty_label.is_none());
        assert_eq!(
            quota.since_label.as_deref(),
            Some("Historique des quotas depuis le 7 décembre.")
        );

        // The week before: the history starts after it.
        let before = recap(&week.previous(), &data, noon(today), &Utc, false).quota;
        assert_eq!(
            before.empty_label.as_deref(),
            Some("Historique des quotas depuis le 7 décembre.")
        );
        assert_eq!(before.weeks.len(), 1, "the weekly window overlaps it");
        with_language(Language::En, || {
            let quota = recap(&week, &data, noon(today), &Utc, false).quota;
            assert_eq!(quota.weeks[0].label, "Week of Dec 2");
            assert_eq!(
                quota.limit_label.as_deref(),
                Some("Limit reached in 1 window")
            );
        });
    }

    // A day

    fn with_hours(mut row: DayUsage, tokens: &[(usize, u64)]) -> DayUsage {
        let mut hours = HourTokens::default();
        for (hour, count) in tokens {
            hours.add(*hour, *count);
        }
        row.hours = Some(hours);
        row
    }

    fn minutes(spans: &[(usize, usize)]) -> Vec<usize> {
        spans.iter().flat_map(|(from, to)| *from..*to).collect()
    }

    #[test]
    fn days_and_their_neighbours() {
        let today = date(2026, 12, 9);
        let day = Period::of(RecapKind::Day, 0, today);
        assert_eq!((day.start, day.end), (today, date(2026, 12, 10)));
        assert_eq!((day.length(), day.elapsed(today)), (1, 1));
        assert_eq!(day.days().collect::<Vec<_>>(), [today]);
        let yesterday = Period::of(RecapKind::Day, -1, today);
        assert_eq!((yesterday.start, yesterday.end), (date(2026, 12, 8), today));
        assert_eq!(day.previous(), yesterday);
        assert_eq!(day.compared(today), (date(2026, 12, 8), today));
        assert_eq!(
            yesterday.compared(today),
            (date(2026, 12, 7), date(2026, 12, 8))
        );
        // A later day is today; far back across a year.
        assert_eq!(Period::of(RecapKind::Day, 4, today), day);
        assert_eq!(
            Period::of(RecapKind::Day, -9, date(2027, 1, 1)).start,
            date(2026, 12, 23)
        );
        assert_eq!(
            Period::of(RecapKind::Day, i32::MIN, today).offset,
            OLDEST_OFFSET
        );
        // The day the clocks go back lasts 25 hours, the one they go forward 23.
        let autumn = Period::of(RecapKind::Day, 0, date(2026, 10, 25));
        let (from, to) = autumn.bounds_ms(&Paris2026);
        assert_eq!(to - from, 25 * 3_600_000);
        let spring = Period::of(RecapKind::Day, 0, date(2026, 3, 29));
        let (from, to) = spring.bounds_ms(&Paris2026);
        assert_eq!(to - from, 23 * 3_600_000);
    }

    #[test]
    fn day_labels() {
        let today = date(2026, 12, 10);
        let label = |offset| period_label(&Period::of(RecapKind::Day, offset, today), today);
        assert_eq!(label(0), "Aujourd’hui");
        assert_eq!(label(-1), "Hier");
        assert_eq!(label(-2), "Mardi 8 décembre");
        assert_eq!(label(-9), "Mardi 1er décembre");
        assert_eq!(label(-366), "Mardi 9 décembre 2025");
        with_language(Language::En, || {
            assert_eq!(label(0), "Today");
            assert_eq!(label(-1), "Yesterday");
            assert_eq!(label(-2), "Tuesday, December 8");
            assert_eq!(label(-366), "Tuesday, December 9, 2025");
        });
    }

    #[test]
    fn a_day_compared_with_the_day_before() {
        let up = comparison(RecapKind::Day, 112, 100);
        assert_eq!(up.label, "+12 % par rapport à la veille");
        assert_eq!(
            comparison(RecapKind::Day, 100, 100).label,
            "Autant que la veille"
        );
        with_language(Language::En, || {
            assert_eq!(
                comparison(RecapKind::Day, 112, 100).label,
                "+12% vs. the day before"
            );
        });
    }

    #[test]
    fn today_is_compared_up_to_the_same_hour() {
        let today = date(2026, 12, 9);
        let yesterday = date(2026, 12, 8);
        let store = Store::open_in_memory().unwrap();
        let save = |session: &str, days: Vec<DayUsage>| {
            let read = history::SessionRead {
                path: format!("/p/{session}.jsonl"),
                signature: history::Signature::default(),
                session_id: session.into(),
                days,
            };
            store.save_session_days(&[(read, true)]).unwrap();
        };
        save(
            "y1",
            vec![with_hours(
                row(yesterday, "y1", "/w", 3_500, &[540]),
                &[(9, 1_000), (14, 500), (20, 2_000)],
            )],
        );
        let read = |period: &Period, now: NaiveDateTime| {
            RecapData::read(&store, period, now, &Utc)
                .unwrap()
                .compared_tokens
        };
        let day = Period::of(RecapKind::Day, 0, today);
        // At 14:30, yesterday until 15:00.
        assert_eq!(read(&day, at(today, 14, 30)), 1_500);
        assert_eq!(read(&day, at(today, 8, 0)), 0);
        assert_eq!(read(&day, at(today, 23, 59)), 3_500);
        // A day gone by is compared whole with the one before.
        let past = Period::of(RecapKind::Day, -1, date(2026, 12, 10));
        assert_eq!(read(&past, at(date(2026, 12, 10), 9, 0)), 3_500);
        // A row without its hours: yesterday whole.
        save("y2", vec![row(yesterday, "y2", "/w", 100, &[600])]);
        assert_eq!(read(&day, at(today, 14, 30)), 3_600);
        // A row without tokens does not matter.
        assert_eq!(
            tokens_until(&[row(yesterday, "y3", "/w", 0, &[1])], 3),
            Some(0)
        );
    }

    #[test]
    fn segments_fill_silences_of_five_minutes() {
        let mut bits = DayMinutes::default();
        for m in [0, 6, 13, 14, 1439] {
            bits.set(m);
        }
        let found = segments(&bits, SEGMENT_GAP_MINUTES);
        let found: Vec<(u32, u32, &str)> = found
            .iter()
            .map(|s| (s.start_minute, s.end_minute, s.label.as_str()))
            .collect();
        assert_eq!(SEGMENT_GAP_MINUTES, 5);
        // 1 to 5 empty: joined; 7 to 12 empty: apart.
        assert_eq!(
            found,
            [
                (0, 7, "00:00 – 00:07"),
                (13, 15, "00:13 – 00:15"),
                (1439, 1440, "23:59 – 24:00")
            ]
        );
        assert!(segments(&DayMinutes::default(), 5).is_empty());
    }

    /// Wednesday 9 December 2026 at 15:20: Mirador's sessions from 9:00, one elsewhere at 8:00.
    fn a_day() -> RecapData {
        let today = date(2026, 12, 9);
        RecapData {
            rows: vec![
                with_hours(
                    row(today, "a", "/w/mirador/core", 3_000_000, &range(540, 600)),
                    &[(9, 3_000_000)],
                ),
                // Three minutes after « a »: the same stretch on the thread.
                with_hours(
                    row(
                        today,
                        "b",
                        "/w/mirador",
                        1_000_000,
                        &minutes(&[(603, 620), (700, 710)]),
                    ),
                    &[(10, 600_000), (11, 400_000)],
                ),
                with_hours(
                    row(today, "c", "/elsewhere", 500_000, &range(480, 490)),
                    &[(8, 500_000)],
                ),
                with_hours(
                    row(today, "d", "/w/mirador", 200_000, &range(905, 915)),
                    &[(15, 200_000)],
                ),
            ],
            compared_tokens: 5_000_000,
            first_day: Some(date(2026, 11, 3)),
            readings: Vec::new(),
            first_reading: None,
            workspaces: vec![workspace(1, "Mirador", "/w/mirador")],
        }
    }

    #[test]
    fn a_day_hour_by_hour_and_workspace_by_workspace() {
        let today = date(2026, 12, 9);
        let now = at(today, 15, 20);
        let day = Period::of(RecapKind::Day, 0, today);
        let data = a_day();
        let recap = recap(&day, &data, now, &Utc, false);
        assert_eq!(recap.kind, RecapKind::Day);
        assert_eq!(recap.day_label, "Jour");
        assert_eq!(recap.label, "Aujourd’hui");
        assert_eq!(
            (recap.first_day.as_str(), recap.last_day.as_str()),
            ("2026-12-09", "2026-12-09")
        );
        assert!(recap.has_previous && !recap.has_next);
        assert_eq!(
            (recap.previous_label.as_str(), recap.next_label.as_str()),
            ("Jour précédent", "Jour suivant")
        );
        assert_eq!(recap.tokens, 4_700_000);
        assert_eq!(recap.active_minutes, 60 + 17 + 10 + 10 + 10);
        assert_eq!(
            (
                recap.sessions,
                recap.answers,
                recap.active_days,
                recap.elapsed_days,
                recap.day_count
            ),
            (4, 8, 1, 1, 1)
        );
        assert!(recap.days.is_empty());
        assert_eq!(recap.now_minute, Some(920));

        let figures: Vec<(&str, &str, Option<&str>)> = recap
            .figures
            .iter()
            .map(|f| (f.label.as_str(), f.value.as_str(), f.detail.as_deref()))
            .collect();
        assert_eq!(
            figures,
            [
                (
                    "Tokens",
                    "4,7\u{a0}M",
                    Some("\u{2212}6 % par rapport à la veille")
                ),
                ("Équivalent API", "≈ 4,70\u{a0}$", None),
                ("Temps actif", "1 h 47", None),
                ("Sessions", "4", Some("8 réponses")),
                ("Plage", "08:00 – 15:15", Some("7 h 15 d'amplitude")),
            ]
        );

        // The hours.
        assert_eq!(recap.hours_title, "Tokens par heure");
        assert!(recap.has_hour_tokens);
        assert_eq!(recap.hours.len(), 24);
        let nine = &recap.hours[9];
        assert_eq!(
            (
                nine.hour,
                nine.label.as_str(),
                nine.tokens,
                nine.active_minutes
            ),
            (9, "9 h", 3_000_000, 60)
        );
        assert_eq!((nine.ratio, nine.active_ratio), (1.0, 1.0));
        assert_eq!(nine.summary, "9 h – 10 h : 3\u{a0}M tokens · actif 1 h");
        let ten = &recap.hours[10];
        assert_eq!(
            (ten.tokens, ten.active_minutes, ten.ratio),
            (600_000, 17, 0.2)
        );
        assert_eq!(ten.active_label, "17 min");
        assert_eq!(recap.hours[8].active_ratio, 10.0 / 60.0);
        assert_eq!(recap.hours[3].summary, "3 h – 4 h : pas d'activité");
        let current = &recap.hours[15];
        assert!(current.is_now && !current.is_future);
        assert_eq!(current.tokens_short, "200\u{a0}k");
        assert!(recap.hours[16].is_future && !recap.hours[16].is_now);
        assert_eq!(recap.hours[16].summary, "16 h – 17 h : à venir");
        assert_eq!(recap.hours.iter().filter(|h| h.is_future).count(), 8);
        assert_eq!(recap.hours[23].summary, "23 h – 24 h : à venir");

        // The thread: « Non classé » started first; Mirador's sessions together, the silence of
        // 3 min at 10:00 filled.
        assert_eq!(recap.timeline_title, "Fil de la journée");
        let lines: Vec<(&str, &str, Option<i64>, &str, &str)> = recap
            .timeline
            .iter()
            .map(|l| {
                (
                    l.id.as_str(),
                    l.label.as_str(),
                    l.workspace_id,
                    l.active_label.as_str(),
                    l.tokens_short.as_str(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                ("unsorted", "Non classé", None, "10 min", "500\u{a0}k"),
                ("workspace-1", "MIRADOR", Some(1), "1 h 37", "4,2\u{a0}M"),
            ]
        );
        let spans: Vec<(u32, u32)> = recap.timeline[1]
            .segments
            .iter()
            .map(|s| (s.start_minute, s.end_minute))
            .collect();
        assert_eq!(spans, [(540, 620), (700, 710), (905, 915)]);
        assert_eq!(recap.timeline[1].segments[0].label, "09:00 – 10:20");
        assert_eq!(recap.timeline[1].active_minutes, 97);

        // The same ranking as a week's.
        let ranked: Vec<(&str, u64)> = recap
            .workspaces
            .iter()
            .map(|w| (w.id.as_str(), w.tokens))
            .collect();
        assert_eq!(ranked, [("workspace-1", 4_200_000), ("unsorted", 500_000)]);
        assert!(recap.empty_label.is_none());
        assert!(recap.history_note.is_some());

        // Seen the day after, and later: nothing is now or to come.
        let yesterday = recap_at(&data, -1, at(date(2026, 12, 10), 8, 0));
        assert_eq!(yesterday.label, "Hier");
        assert_eq!(yesterday.now_minute, None);
        assert!(yesterday.has_next);
        assert!(yesterday.hours.iter().all(|h| !h.is_now && !h.is_future));
        assert_eq!(yesterday.tokens, 4_700_000);
        let later = recap_at(&data, -11, at(date(2026, 12, 20), 8, 0));
        assert_eq!(later.label, "Mercredi 9 décembre");

        with_language(Language::En, || {
            let recap = super::recap(&day, &data, now, &Utc, false);
            assert_eq!(recap.label, "Today");
            assert_eq!(recap.hours[9].label, "9:00");
            assert_eq!(recap.hours[9].summary, "9:00–10:00: 3M tokens · active 1 h");
            assert_eq!(recap.figures[4].label, "Span");
            assert_eq!(recap.figures[4].detail.as_deref(), Some("over 7 h 15 min"));
            assert_eq!(recap.timeline_title, "Timeline of the day");
        });

        // A week has neither hours nor thread.
        let week = recap_at_kind(&data, RecapKind::Week, now);
        assert!(week.hours.is_empty() && week.timeline.is_empty());
        assert!(!week.has_hour_tokens);
        assert_eq!(week.now_minute, None);
        assert_eq!(week.figures[4].label, "Jours actifs");
    }

    fn recap_at(data: &RecapData, offset: i32, now: NaiveDateTime) -> Recap {
        recap(
            &Period::of(RecapKind::Day, offset, now.date()),
            data,
            now,
            &Utc,
            false,
        )
    }

    fn recap_at_kind(data: &RecapData, kind: RecapKind, now: NaiveDateTime) -> Recap {
        recap(&Period::of(kind, 0, now.date()), data, now, &Utc, false)
    }

    #[test]
    fn a_day_kept_without_its_hours_shows_its_minutes() {
        let today = date(2026, 12, 9);
        let mut data = a_day();
        // A session kept before the hours, its transcript since deleted.
        data.rows[2].hours = None;
        let recap = recap_at(&data, 0, at(today, 23, 0));
        assert!(!recap.has_hour_tokens);
        assert!(recap.hours.iter().all(|h| h.tokens == 0 && h.ratio == 0.0));
        let nine = &recap.hours[9];
        assert_eq!((nine.active_minutes, nine.active_ratio), (60, 1.0));
        assert_eq!(nine.summary, "9 h – 10 h : actif 1 h");
        // The day's figures do not change.
        assert_eq!(recap.tokens, 4_700_000);
        // A row without tokens needs no hours.
        let mut quiet = a_day();
        quiet.rows.push(row(today, "e", "/w", 0, &[1000]));
        assert!(recap_at(&quiet, 0, at(today, 23, 0)).has_hour_tokens);
    }

    #[test]
    fn empty_days_say_why() {
        let today = date(2026, 12, 9);
        let empty = |offset, data: &RecapData| recap_at(data, offset, at(today, 10, 0)).empty_label;
        let nothing = RecapData::default();
        assert_eq!(
            empty(0, &nothing).as_deref(),
            Some("Pas encore d'activité aujourd'hui.")
        );
        let kept = RecapData {
            first_day: Some(date(2026, 11, 3)),
            ..RecapData::default()
        };
        assert_eq!(
            empty(-1, &kept).as_deref(),
            Some("Aucune activité ce jour-là.")
        );
        assert_eq!(
            empty(-37, &kept).as_deref(),
            Some("Pas d'historique avant le 3 novembre.")
        );
        let quiet = recap_at(&nothing, 0, at(today, 10, 0));
        assert_eq!(quiet.hours.len(), 24);
        assert!(quiet.timeline.is_empty());
        assert_eq!(
            (
                quiet.figures[4].value.as_str(),
                quiet.figures[4].detail.as_deref()
            ),
            ("—", None)
        );
        with_language(Language::En, || {
            assert_eq!(empty(-1, &kept).as_deref(), Some("No activity that day."));
        });
    }

    #[test]
    fn a_day_sees_the_windows_that_overlap_it() {
        let today = date(2026, 12, 9);
        let day = Period::of(RecapKind::Day, 0, today);
        let (from, _) = day.bounds_ms(&Utc);
        let hour = 3_600_000;
        let s = |ms: i64| ms / 1000;
        let weekly_end = from + 3 * 24 * hour;
        let reading = |at: i64, five: f64, five_end: i64| QuotaReading {
            at,
            five_hour: Some(five),
            five_hour_resets: Some(s(five_end)),
            seven_day: Some(40.0),
            seven_day_resets: Some(s(weekly_end)),
        };
        let data = RecapData {
            readings: vec![
                // Yesterday 22:00 to 3:00.
                reading(from - hour, 30.0, from + 3 * hour),
                // 9:00 to 14:00, to the limit.
                reading(from + 10 * hour, 100.0, from + 14 * hour),
                // Tomorrow.
                reading(from + 25 * hour, 10.0, from + 29 * hour),
            ],
            first_reading: Some(from - 30 * 24 * hour),
            ..RecapData::default()
        };
        let quota = recap_at(&data, 0, at(today, 15, 0)).quota;
        let labels: Vec<&str> = quota.windows.iter().map(|w| w.label.as_str()).collect();
        assert_eq!(labels, ["mar. 8 · 22:00–03:00", "mer. 9 · 09:00–14:00"]);
        assert_eq!((quota.windows_used, quota.limit_reached), (2, 1));
        assert_eq!(quota.weeks.len(), 1);
        assert_eq!(quota.weeks[0].label, "Semaine du 5 déc.");
        // The week counts only the windows started in it.
        let week = recap_at_kind(&data, RecapKind::Week, at(today, 15, 0)).quota;
        assert_eq!(week.windows_used, 3);
    }
}
