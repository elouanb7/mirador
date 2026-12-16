//! Alerts: an agent that seems stuck, a conversation or a plan close to its limit.
//!
//! They inform, nothing more: no session is interrupted, no message is sent, and « Ignorer »
//! hides one for good ([`dismiss`]). Each tells what was seen, in one sentence.
//!
//! Nothing here knows which agent works: an adapter turns what its tool writes into
//! [`AgentStep`]s ([`claude_code`] for Claude Code's transcripts), a [`SessionWatch`] reads
//! them. Another tool needs its adapter only.
//!
//! The thresholds were set on real conversations (73 transcripts, 23 000 commands, 1 600 edits,
//! December 2026), so that ordinary work raises nothing; each constant says what was measured.
//! A signal whose data is missing is not raised: the size at which a conversation is full,
//! above all, is never guessed from the model's name.

pub mod claude_code;
mod shell;

use crate::present;
use crate::recap::quota::{FIVE_HOURS_MS, LIMIT_PERCENT, SAME_WINDOW_S, WEEK_MS};
use crate::store::{Store, StoreError};
use crate::transcript::tokens::short_count;
use crate::usage::{RateWindow, Reading};
use crate::util::first_line;
use chrono::{DateTime, Datelike, TimeZone, Timelike};
use rusqlite::params;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// The same command ([`shell::check_of`]) failed this many times, with no success of it and no
/// message from the user in between. Twice is ordinary (try, correct, try again): 3 times in the
/// transcripts measured, settled at the next try. Three times never happened in them.
pub const REPEATED_FAILURES: usize = 3;

/// An edit that puts back what an earlier one replaced in the same file, this many times since
/// the user's last message. Once is an attempt taken back; twice (A → B → A → B) is a loop. In
/// the transcripts measured, no edit was even undone once.
pub const UNDONE_EDITS: usize = 2;

/// A conversation is close to its limit from this share of the size at which it was last
/// summarized. Measured: half of the alerts then came 8 answers or fewer before the summary.
pub const CONTEXT_SHARE: f64 = 0.90;

/// That size is only trusted once two automatic summaries in a row came at the same one, this
/// close to each other. Measured: the same model is summarized anywhere from 200 k to 980 k
/// tokens, and one earlier summary alone was wrong for 27 alerts of 84; two that agree were
/// right for the 37 that could be checked.
pub const CONTEXT_AGREEMENT: f64 = 0.05;

/// The pace of a plan's window is only read past this share of it, and past this use: early on,
/// one busy hour projects far too high. Measured on a week that ended near 38 %: 69 % projected
/// after a tenth of it, 60 % at most after a seventh.
pub const PACE_ELAPSED: f64 = 0.20;
pub const PACE_USED: f64 = 50.0;

/// The limit has to come this long before the window resets, at the average pace since it began.
/// Five hours: half an hour, below which waiting costs little. A week: two days, so that five
/// days of work followed by a quiet weekend raise nothing. Reasoned, not measured: no reading
/// at hand ever reached a limit.
const PACE_LEAD_FIVE_HOURS_MS: i64 = 30 * 60 * 1000;
const PACE_LEAD_WEEK_MS: i64 = 2 * 24 * 3600 * 1000;

/// A reading of the plan older than this says nothing of the present pace (it is read every
/// 20 min at rest, every 2 min at work).
const PACE_FRESH_MS: i64 = 30 * 60 * 1000;

/// The alerts of a session at rest for longer are over, as « À relire » is.
pub const SHOWN_MS: i64 = crate::review::REVIEW_MS;

/// Dismissals are forgotten after this long: their alerts cannot come back by then.
const DISMISSALS_KEPT_MS: i64 = 90 * 24 * 3600 * 1000;

/// A command is quoted up to this length.
const COMMAND_CHARS: usize = 60;

// What an agent does

/// One thing an agent did, or was told, whichever the tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentStep {
    /// Milliseconds.
    pub at: i64,
    pub what: Step,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The user wrote: what came before is settled.
    UserMessage,
    /// A command that really ran (one refused, or stopped by the user, is no step).
    CommandEnded { command: String, failed: bool },
    /// A file was edited: the passage before, and what replaced it.
    FileEdited {
        path: String,
        before: String,
        after: String,
    },
    /// What the latest answer of the main conversation read, in tokens.
    ContextRead { tokens: u64 },
    /// The conversation was summarized to make room, at that size; by the tool itself when it
    /// was full, or on the user's demand.
    ContextSummarized { tokens_before: u64, automatic: bool },
}

// Alerts

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlanPeriod {
    FiveHours,
    Week,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AlertKind {
    RepeatedFailure {
        command: String,
        times: usize,
    },
    BackAndForth {
        path: String,
        times: usize,
    },
    ContextNearlyFull {
        tokens: u64,
        limit: u64,
    },
    PlanPace {
        period: PlanPeriod,
        reached_at: i64,
        resets_at: i64,
    },
}

impl AlertKind {
    /// Kept in the base with a dismissal.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::RepeatedFailure { .. } => "repeated_failure",
            Self::BackAndForth { .. } => "back_and_forth",
            Self::ContextNearlyFull { .. } => "context_nearly_full",
            Self::PlanPace {
                period: PlanPeriod::FiveHours,
                ..
            } => "plan_five_hours",
            Self::PlanPace {
                period: PlanPeriod::Week,
                ..
            } => "plan_week",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    /// `None`: the plan's, which no session causes alone.
    pub session_id: Option<String>,
    pub kind: AlertKind,
    /// The moment it tells of, the same as long as it is the same alert: the first failure,
    /// the first edit undone, the last summary, the window's reset. Milliseconds.
    pub since: i64,
}

impl Alert {
    /// What was seen, in one sentence.
    pub fn sentence(&self, now: i64) -> String {
        self.sentence_in(now, &chrono::Local)
    }

    fn sentence_in<Tz: TimeZone>(&self, now: i64, tz: &Tz) -> String {
        match &self.kind {
            AlertKind::RepeatedFailure { command, times } => tr!(
                "La commande « {0} » a échoué {1} fois de suite.",
                first_line(command, COMMAND_CHARS),
                times
            ),
            AlertKind::BackAndForth { path, times } => tr!(
                "Dans {0}, le même passage a été remplacé puis rétabli {1} fois.",
                file_name(path),
                times
            ),
            AlertKind::ContextNearlyFull { tokens, limit } => tr!(
                "La conversation approche de sa limite : {0} tokens de contexte, pour un résumé automatique vers {1}.",
                short_count(*tokens),
                short_count(*limit)
            ),
            AlertKind::PlanPace {
                period: PlanPeriod::FiveHours,
                reached_at,
                resets_at,
            } => tr!(
                "À ce rythme, la limite des 5 heures sera atteinte vers {0}, avant sa reprise à {1}.",
                clock(tenth_minute(*reached_at), tz),
                clock(*resets_at, tz)
            ),
            AlertKind::PlanPace {
                period: PlanPeriod::Week,
                reached_at,
                resets_at,
            } => tr!(
                "À ce rythme, la limite de la semaine sera atteinte {0}, avant sa reprise {1}.",
                day_words(*reached_at, now, tz),
                day_words(*resets_at, now, tz)
            ),
        }
    }
}

/// « 14:05 ».
fn clock<Tz: TimeZone>(at: i64, tz: &Tz) -> String {
    local(at, tz).map_or_else(String::new, |at| {
        format!("{:02}:{:02}", at.hour(), at.minute())
    })
}

/// An estimate is told to ten minutes, never to the minute.
fn tenth_minute(at: i64) -> i64 {
    const TEN: i64 = 10 * 60 * 1000;
    at.div_euclid(TEN) * TEN
}

/// « aujourd’hui », « demain », « jeudi »: within the week to come.
fn day_words<Tz: TimeZone>(at: i64, now: i64, tz: &Tz) -> String {
    let (Some(at), Some(now)) = (local(at, tz), local(now, tz)) else {
        return String::new();
    };
    let days = at
        .date_naive()
        .signed_duration_since(now.date_naive())
        .num_days();
    match days {
        ..=0 => tr!("aujourd’hui").to_string(),
        1 => tr!("demain").to_string(),
        _ => present::weekday_name(at.weekday()).to_string(),
    }
}

fn local<Tz: TimeZone>(at: i64, tz: &Tz) -> Option<DateTime<Tz>> {
    tz.timestamp_millis_opt(at).single()
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

// A session

/// Reads the steps of one session and says what stands out. It keeps no text of the files: only
/// a fingerprint of each passage replaced, since the user's last message.
#[derive(Debug, Default)]
pub struct SessionWatch {
    /// The commands failing at the moment, by their `shell::Check::key`.
    failing: HashMap<String, Failing>,
    /// The files edited since the user's last message.
    edited: HashMap<String, Edited>,
    /// The size of the conversation at its latest answer.
    context: Option<u64>,
    /// The last two automatic summaries: when, and at what size; the latest last.
    summaries: Vec<(i64, u64)>,
}

#[derive(Debug)]
struct Failing {
    command: String,
    times: usize,
    since: i64,
    last: i64,
}

#[derive(Debug, Default)]
struct Edited {
    /// The passages replaced: before, after.
    passages: Vec<(u64, u64)>,
    undone: usize,
    /// When an edit was first undone, and last.
    since: i64,
    last: i64,
}

impl SessionWatch {
    pub fn take(&mut self, step: AgentStep) {
        let at = step.at;
        match step.what {
            Step::UserMessage => {
                self.failing.clear();
                self.edited.clear();
            }
            Step::CommandEnded { command, failed } => self.command_ended(at, &command, failed),
            Step::FileEdited {
                path,
                before,
                after,
            } => self.file_edited(at, path, &before, &after),
            Step::ContextRead { tokens } => self.context = Some(tokens),
            Step::ContextSummarized {
                tokens_before,
                automatic,
            } => {
                self.context = None;
                if automatic {
                    self.summaries.push((at, tokens_before));
                    if self.summaries.len() > 2 {
                        self.summaries.remove(0);
                    }
                }
            }
        }
    }

    fn command_ended(&mut self, at: i64, line: &str, failed: bool) {
        let Some(check) = shell::check_of(line) else {
            return;
        };
        if !failed {
            self.failing.remove(&check.key);
            return;
        }
        let failing = self.failing.entry(check.key).or_insert(Failing {
            command: String::new(),
            times: 0,
            since: at,
            last: at,
        });
        failing.command = check.command;
        failing.times += 1;
        failing.last = at;
    }

    fn file_edited(&mut self, at: i64, path: String, before: &str, after: &str) {
        if before == after {
            return;
        }
        let (before, after) = (fingerprint(before), fingerprint(after));
        let edited = self.edited.entry(path).or_default();
        if edited.passages.contains(&(after, before)) {
            if edited.undone == 0 {
                edited.since = at;
            }
            edited.undone += 1;
            edited.last = at;
        }
        edited.passages.push((before, after));
    }

    /// What stands out now, at most one alert of each kind: the latest.
    pub fn alerts(&self, session_id: &str) -> Vec<Alert> {
        let failure = self
            .failing
            .values()
            .filter(|f| f.times >= REPEATED_FAILURES)
            .max_by_key(|f| f.last)
            .map(|f| {
                let kind = AlertKind::RepeatedFailure {
                    command: f.command.clone(),
                    times: f.times,
                };
                (kind, f.since)
            });
        let undone = self
            .edited
            .iter()
            .filter(|(_, e)| e.undone >= UNDONE_EDITS)
            .max_by_key(|(_, e)| e.last)
            .map(|(path, e)| {
                let kind = AlertKind::BackAndForth {
                    path: path.clone(),
                    times: e.undone,
                };
                (kind, e.since)
            });
        [failure, undone, self.nearly_full()]
            .into_iter()
            .flatten()
            .map(|(kind, since)| Alert {
                session_id: Some(session_id.to_string()),
                kind,
                since,
            })
            .collect()
    }

    /// The conversation's own last two automatic summaries tell when the next one comes; past
    /// that size, they were wrong and nothing is said.
    fn nearly_full(&self) -> Option<(AlertKind, i64)> {
        let [(_, earlier), (since, limit)] = self.summaries[..] else {
            return None;
        };
        let tokens = self.context?;
        let share = |size: u64| size as f64 / limit.max(1) as f64;
        let agree = (share(earlier) - 1.0).abs() <= CONTEXT_AGREEMENT;
        (agree && (CONTEXT_SHARE..=1.0 + CONTEXT_AGREEMENT).contains(&share(tokens)))
            .then_some((AlertKind::ContextNearlyFull { tokens, limit }, since))
    }
}

fn fingerprint(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

// The plan

/// The plan's windows that today's pace would use up well before they reset.
pub fn plan_alerts(reading: &Reading, now: i64) -> Vec<Alert> {
    if now - reading.received_at > PACE_FRESH_MS {
        return Vec::new();
    }
    let limits = reading.limits.current(now);
    [
        (PlanPeriod::FiveHours, limits.five_hour),
        (PlanPeriod::Week, limits.seven_day),
    ]
    .into_iter()
    .filter_map(|(period, window)| plan_pace(period, window?, reading.received_at, now))
    .collect()
}

fn plan_pace(period: PlanPeriod, window: RateWindow, read_at: i64, now: i64) -> Option<Alert> {
    let (length, lead) = match period {
        PlanPeriod::FiveHours => (FIVE_HOURS_MS, PACE_LEAD_FIVE_HOURS_MS),
        PlanPeriod::Week => (WEEK_MS, PACE_LEAD_WEEK_MS),
    };
    let used = window.used_percentage?;
    let resets_at = window.resets_at? * 1000;
    let start = resets_at - length;
    let elapsed = read_at - start;
    if (elapsed as f64) < PACE_ELAPSED * length as f64
        || !(PACE_USED..LIMIT_PERCENT).contains(&used)
    {
        return None;
    }
    // The average pace since the window began: rests included, so a burst weighs little.
    let reached_at = start + (elapsed as f64 * 100.0 / used) as i64;
    (reached_at > now && reached_at <= resets_at - lead).then_some(Alert {
        session_id: None,
        kind: AlertKind::PlanPace {
            period,
            reached_at,
            resets_at,
        },
        since: resets_at,
    })
}

// « Ignorer »

/// An alert the user dismissed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dismissal {
    /// Empty for the plan's.
    pub session_id: String,
    pub kind: String,
    pub since: i64,
}

impl Dismissal {
    /// The same alert; a window's reset wobbles a little from one reading to the next.
    fn hides(&self, alert: &Alert) -> bool {
        let tolerance = match alert.kind {
            AlertKind::PlanPace { .. } => SAME_WINDOW_S * 1000,
            _ => 0,
        };
        self.session_id == alert.session_id.as_deref().unwrap_or_default()
            && self.kind == alert.kind.as_str()
            && (self.since - alert.since).abs() <= tolerance
    }
}

/// « Ignorer » : this alert no longer shows, even if it goes on. The same trouble after the
/// user's next message is another alert.
pub fn dismiss(store: &Store, dismissal: &Dismissal, now: i64) -> Result<(), StoreError> {
    let conn = store.connection();
    conn.execute(
        "DELETE FROM dismissed_alerts WHERE dismissed_at < ?1",
        [now - DISMISSALS_KEPT_MS],
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO dismissed_alerts (session_id, kind, since, dismissed_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![dismissal.session_id, dismissal.kind, dismissal.since, now],
    )?;
    Ok(())
}

/// `alerts` without those dismissed.
pub fn not_dismissed(store: &Store, mut alerts: Vec<Alert>) -> Result<Vec<Alert>, StoreError> {
    if alerts.is_empty() {
        return Ok(alerts);
    }
    let mut statement = store
        .connection()
        .prepare("SELECT session_id, kind, since FROM dismissed_alerts")?;
    let dismissed: Vec<Dismissal> = statement
        .query_map([], |row| {
            Ok(Dismissal {
                session_id: row.get(0)?,
                kind: row.get(1)?,
                since: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    alerts.retain(|alert| !dismissed.iter().any(|d| d.hides(alert)));
    Ok(alerts)
}

#[cfg(test)]
mod tests;
