//! « Journée » : what the sessions did today, for the timeline of « Vue d'ensemble » (one row per
//! workspace, then « Non classé », then « Ponctuel » for the one-off sessions) and of a
//! workspace's page (one row per session).
//!
//! - **Activity** comes from the transcripts ([`ActivityMinute`], kept by the tokens' thread):
//!   Claude works while it writes answers. Lines less than 5 min apart make one segment. The
//!   last segment of a session that runs or waits now goes on until now (« live »).
//! - **Decisions awaited** come from the store's requests (permissions and questions), from
//!   their arrival to their answer, until now while pending. One settled in less than 3 s (by
//!   the editor or Claude Code itself) never showed: left out.
//! - **Finished turns** : a segment whose last line of the main conversation ended the turn
//!   (`end_turn`) gets a tick at that line.
//! - **Tokens and API cost** of the day: the answers finished today.
//! - **Axis** : from an hour before the day's first activity to an hour after its last one (or
//!   now), in whole hours: a quiet morning takes no room.
//!
//! Every word and figure is made here, so the Windows and Linux interface draws the same.

use crate::currency;
use crate::model::{
    Request, RequestKind, RequestStatus, Session, SessionGroup, SessionState, Snapshot,
};
use crate::present;
use crate::server::ServerHandle;
use crate::transcript::tokens::{ActivityMinute, short_count};
use chrono::{NaiveDate, TimeZone, Timelike};
use std::collections::HashMap;

/// How far back the tokens' thread keeps each session's minutes: enough for today, whatever
/// the time zone and a change of hour.
pub const KEPT_MS: i64 = 48 * 3600 * 1000;
/// Lines further apart than this start a new segment.
pub const ACTIVITY_GAP_MS: i64 = 5 * 60 * 1000;
/// A session that runs or waits now carries its last segment on to now, if that segment ended
/// this recently (a long command, a long thought). Beyond, its state is likely stale.
const LIVE_REACH_MS: i64 = 15 * 60 * 1000;
/// A request settled faster never showed to the user (`engine::REVEAL_DELAY_AUTO_MS`).
const SHORTEST_WAIT_MS: i64 = crate::engine::REVEAL_DELAY_AUTO_MS;
/// A request whose hook went away (Mirador quit meanwhile): its wait ends at the session's next
/// line, and lasts this long at most.
const LONGEST_EXPIRED_WAIT_MS: i64 = 30 * 60 * 1000;
/// Hours kept before the day's first activity and after its last one (or now).
const AXIS_MARGIN_HOURS: u32 = 1;
/// Intervals between ticks, at most: the step grows (1, 2, 3, 4 h) to stay below.
const AXIS_INTERVALS: u32 = 7;
/// A session's title in a row, at most.
const TITLE_CHARS: usize = 120;
/// « Tokens par workspace » holds this many lines: past it, the smallest add up on the last
/// one (« 12 autres »), so forty workspaces stay one glance.
pub const RANKED_LINES: usize = 8;

/// A stretch of time, in milliseconds. `live`: a segment still going on, a decision still
/// awaited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: i64,
    pub end: i64,
    pub live: bool,
}

impl Span {
    fn length(&self) -> i64 {
        (self.end - self.start).max(0)
    }
}

/// Tokens of the day and what they would cost billed by the API.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Figures {
    pub tokens: u64,
    pub cost: f64,
    /// Some answers came from a model Mirador cannot price.
    pub unpriced: bool,
}

impl Figures {
    fn add(&mut self, other: &Figures) {
        self.tokens += other.tokens;
        self.cost += other.cost;
        self.unpriced |= other.unpriced;
    }

    fn minute(&mut self, minute: &ActivityMinute) {
        self.tokens += minute.tokens;
        self.cost += minute.cost;
        self.unpriced |= minute.unpriced;
    }

    /// « 41,7 M ».
    pub fn tokens_short(&self) -> String {
        short_count(self.tokens)
    }

    /// « ≈ 68,50 $ », « ≈ 68,50 $ + ? » when a model's prices are unknown.
    pub fn cost_short(&self) -> String {
        let total = currency::words(self.cost);
        if self.unpriced {
            format!("≈ {total} + ?")
        } else {
            format!("≈ {total}")
        }
    }
}

/// A line of « Tokens par workspace »: a row, or the smallest rows together.
#[derive(Debug, Clone, PartialEq)]
pub struct Rank {
    /// None for the rows together (« 12 autres »).
    pub key: Option<RowKey>,
    pub label: String,
    pub figures: Figures,
    /// Its tokens against the first line's, 0 to 1.
    pub share: f64,
}

/// What a row stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKey {
    Workspace(i64),
    /// The sessions no workspace covers.
    Unsorted,
    /// The sessions no workspace covers that the user set apart (`one_off`).
    OneOff,
    Session(String),
}

impl RowKey {
    /// Stable between two readings: `workspace-12`, `unsorted`, `one-off`, `session-<id>`.
    pub fn id(&self) -> String {
        match self {
            Self::Workspace(id) => format!("workspace-{id}"),
            Self::Unsorted => "unsorted".to_string(),
            Self::OneOff => "one-off".to_string(),
            Self::Session(id) => format!("session-{id}"),
        }
    }

    /// The rows of the sessions without workspace come after the workspaces: « Non classé »,
    /// then « Ponctuel ».
    fn rank(&self) -> u8 {
        match self {
            Self::Workspace(_) | Self::Session(_) => 0,
            Self::Unsorted => 1,
            Self::OneOff => 2,
        }
    }
}

/// One row of the timeline: a workspace (its sessions together) or a session.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: RowKey,
    /// « COO·TOURNÉES », « Non classé », « Ponctuel », a session's title.
    pub label: String,
    /// When Claude worked, in order, never overlapping.
    pub segments: Vec<Span>,
    /// When a decision was awaited, in order of arrival.
    pub waits: Vec<Span>,
    /// When a turn ended (« Réponse terminée »), in order.
    pub finishes: Vec<i64>,
    pub figures: Figures,
    /// The most urgent state of its open sessions, for the order of the rows.
    state: SessionState,
}

impl Row {
    /// How long Claude worked.
    pub fn active_ms(&self) -> i64 {
        self.segments.iter().map(Span::length).sum()
    }

    /// « Actif 2 h 10 · 3 décisions attendues, 2 min en moyenne · 4,2 M tokens · ≈ 7,40 $ »,
    /// for a tooltip and the accessibility label.
    pub fn summary(&self) -> String {
        let mut parts = vec![activity_words(self.active_ms(), &self.waits)];
        if self.figures.tokens > 0 {
            parts.push(format!("{} tokens", self.figures.tokens_short()));
            parts.push(self.figures.cost_short());
        }
        parts.join(" · ")
    }

    fn first_at(&self) -> i64 {
        let segment = self.segments.first().map(|s| s.start);
        let wait = self.waits.iter().map(|w| w.start).min();
        segment.into_iter().chain(wait).min().unwrap_or(i64::MAX)
    }

    fn is_empty(&self) -> bool {
        self.segments.is_empty() && self.waits.is_empty() && self.figures.tokens == 0
    }
}

/// An hour marked on the axis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tick {
    pub at: i64,
    /// « 8 h ».
    pub label: String,
}

/// A day's timeline, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// The axis, in milliseconds: the first and the last tick.
    pub start: i64,
    pub end: i64,
    /// « 9:00 – 21:00 ».
    pub range_label: String,
    /// Every hour marked, the first and the last included.
    pub ticks: Vec<Tick>,
    /// Now, when it falls on the axis.
    pub now: Option<i64>,
    /// « 18:20 ».
    pub now_label: String,
    pub rows: Vec<Row>,
}

impl Day {
    /// Every row's tokens together.
    pub fn figures(&self) -> Figures {
        let mut figures = Figures::default();
        for row in &self.rows {
            figures.add(&row.figures);
        }
        figures
    }

    /// « 41,7 M tokens · ≈ 68,50 $ au tarif de l'API »; `None` before the first token.
    pub fn tokens_label(&self) -> Option<String> {
        let figures = self.figures();
        (figures.tokens > 0).then(|| {
            tr!(
                "{0} tokens · {1} au tarif de l'API",
                figures.tokens_short(),
                figures.cost_short()
            )
        })
    }

    /// « Actif 6 h 45 · 4 décisions attendues, 3 min en moyenne »: the workspaces or sessions
    /// together, their segments merged.
    pub fn activity_label(&self) -> String {
        let segments = union(
            self.rows
                .iter()
                .flat_map(|r| r.segments.iter().copied())
                .collect(),
        );
        let waits: Vec<Span> = self.rows.iter().flat_map(|r| r.waits.clone()).collect();
        activity_words(segments.iter().map(Span::length).sum(), &waits)
    }

    /// The rows that used tokens today, most first (« Tokens par workspace »), each with its
    /// share of the largest; past [`RANKED_LINES`], the smallest together on the last line.
    pub fn ranked(&self) -> Vec<Rank> {
        let mut rows: Vec<&Row> = self.rows.iter().filter(|r| r.figures.tokens > 0).collect();
        rows.sort_by_key(|r| std::cmp::Reverse(r.figures.tokens));
        let most = rows.first().map_or(1, |r| r.figures.tokens.max(1)) as f64;
        let share = |figures: &Figures| (figures.tokens as f64 / most).min(1.0);
        let named = if rows.len() > RANKED_LINES {
            RANKED_LINES - 1
        } else {
            rows.len()
        };
        let mut ranks: Vec<Rank> = rows[..named]
            .iter()
            .map(|row| Rank {
                key: Some(row.key.clone()),
                label: row.label.clone(),
                figures: row.figures,
                share: share(&row.figures),
            })
            .collect();
        let rest = &rows[named..];
        if !rest.is_empty() {
            let mut figures = Figures::default();
            for row in rest {
                figures.add(&row.figures);
            }
            ranks.push(Rank {
                key: None,
                label: trn!(rest.len(), "{0} autre", "{0} autres"),
                figures,
                share: share(&figures),
            });
        }
        ranks
    }
}

/// « Actif 2 h 10 · 3 décisions attendues, 2 min en moyenne ».
fn activity_words(active_ms: i64, waits: &[Span]) -> String {
    let active = if active_ms > 0 {
        tr!("Actif {0}", present::duration(active_ms))
    } else {
        tr!("Pas d'activité").to_string()
    };
    let decisions = match waits.len() {
        0 => tr!("aucune décision attendue").to_string(),
        1 => tr!(
            "1 décision attendue, {0}",
            present::duration(waits[0].length())
        ),
        count => {
            let average = waits.iter().map(Span::length).sum::<i64>() / count as i64;
            tr!(
                "{0} décisions attendues, {1} en moyenne",
                count,
                present::duration(average)
            )
        }
    };
    format!("{active} · {decisions}")
}

// Server

impl ServerHandle {
    /// « Journée » of « Vue d'ensemble »: one row per workspace, then « Non classé », then
    /// « Ponctuel ». Reads no file: the minutes are those the tokens' thread last read.
    pub fn day_timeline(&self, now: i64) -> Result<Day, String> {
        let snapshot = self.snapshot()?;
        let requests = self.day_requests(now)?;
        Ok(day(&snapshot, &self.day_activity(), &requests, now))
    }

    /// « Journée » of a workspace's page: one row per session.
    pub fn workspace_timeline(&self, workspace_id: i64, now: i64) -> Result<Day, String> {
        let snapshot = self.snapshot()?;
        let requests = self.day_requests(now)?;
        Ok(workspace_day(
            &snapshot,
            workspace_id,
            &self.day_activity(),
            &requests,
            now,
        ))
    }

    fn day_requests(&self, now: i64) -> Result<Vec<Request>, String> {
        let (_, from, _) = day_bounds(now, &chrono::Local);
        self.with_store(|store| store.requests_since(from))
            .map_err(|e| e.to_string())
    }
}

/// « Vue d'ensemble »: the day of every workspace, in local time.
pub fn day(
    snapshot: &Snapshot,
    activity: &HashMap<String, Vec<ActivityMinute>>,
    requests: &[Request],
    now: i64,
) -> Day {
    day_in(snapshot, None, activity, requests, now, &chrono::Local)
}

/// A workspace's day, session by session, in local time.
pub fn workspace_day(
    snapshot: &Snapshot,
    workspace_id: i64,
    activity: &HashMap<String, Vec<ActivityMinute>>,
    requests: &[Request],
    now: i64,
) -> Day {
    day_in(
        snapshot,
        Some(workspace_id),
        activity,
        requests,
        now,
        &chrono::Local,
    )
}

/// `workspace`: one row per session of that workspace; `None`: one row per workspace.
fn day_in<Tz: TimeZone>(
    snapshot: &Snapshot,
    workspace: Option<i64>,
    activity: &HashMap<String, Vec<ActivityMinute>>,
    requests: &[Request],
    now: i64,
    tz: &Tz,
) -> Day {
    let (date, from, _) = day_bounds(now, tz);
    let mut waits_by_session: HashMap<&str, Vec<&Request>> = HashMap::new();
    for request in requests {
        waits_by_session
            .entry(request.session_id.as_str())
            .or_default()
            .push(request);
    }
    // Each session's day, under the workspace shown that covers it, else « Non classé » or
    // « Ponctuel ».
    let sessions: Vec<(SessionGroup, Row)> = snapshot
        .sessions
        .iter()
        .map(|session| {
            let minutes = activity
                .get(&session.session_id)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let waits = waits_by_session
                .get(session.session_id.as_str())
                .map(Vec::as_slice)
                .unwrap_or_default();
            let row = session_row(session, minutes, waits, from, now);
            (snapshot.group(session), row)
        })
        .filter(|(_, row)| !row.is_empty())
        .collect();

    let mut rows: Vec<Row> = match workspace {
        Some(id) => sessions
            .into_iter()
            .filter(|(owner, _)| *owner == SessionGroup::Workspace(id))
            .map(|(_, row)| row)
            .collect(),
        None => {
            let mut groups: Vec<(SessionGroup, Vec<Row>)> = Vec::new();
            for (owner, row) in sessions {
                match groups.iter_mut().find(|(key, _)| *key == owner) {
                    Some((_, members)) => members.push(row),
                    None => groups.push((owner, vec![row])),
                }
            }
            groups
                .into_iter()
                .map(|(owner, members)| workspace_row(snapshot, owner, members))
                .collect()
        }
    };
    // What waits for an answer first, then in the order of the day (the earliest first): a
    // row does not move because Claude works; « Non classé », then « Ponctuel », last.
    rows.sort_by_key(|row| {
        (
            row.key.rank(),
            row.state != SessionState::Waiting,
            row.first_at(),
        )
    });

    let events: Vec<i64> = rows
        .iter()
        .flat_map(|row| {
            row.segments
                .iter()
                .chain(&row.waits)
                .flat_map(|s| [s.start, s.end])
                .chain(row.finishes.iter().copied())
        })
        .chain([now])
        .collect();
    let earliest = events.iter().copied().min().unwrap_or(now);
    let latest = events.iter().copied().max().unwrap_or(now);
    let axis = Axis::new(date, earliest, latest, tz);
    Day {
        start: axis.start,
        end: axis.end,
        range_label: axis.range_label,
        ticks: axis.ticks,
        now: (axis.start..=axis.end).contains(&now).then_some(now),
        now_label: present::clock_in(now, tz),
        rows,
    }
}

/// A session's day: its segments, the decisions it awaited, its finished turns and tokens,
/// between `from` (the day's start) and `now`.
fn session_row(
    session: &Session,
    minutes: &[ActivityMinute],
    requests: &[&Request],
    from: i64,
    now: i64,
) -> Row {
    let mut segments: Vec<Span> = Vec::new();
    let mut finishes = Vec::new();
    let mut figures = Figures::default();
    // The current segment's last line of the main conversation: when, and whether it ended
    // the turn.
    let mut last_main: Option<(i64, Option<bool>)> = None;
    let finish = |finishes: &mut Vec<i64>, last: Option<(i64, Option<bool>)>| {
        if let Some((at, Some(true))) = last {
            finishes.push(at);
        }
    };
    for minute in minutes.iter().filter(|m| m.last >= from && m.first <= now) {
        if minute.minute >= from {
            figures.minute(minute);
        }
        let start = minute.first.max(from);
        let end = minute.last.min(now);
        match segments.last_mut() {
            Some(segment) if start - segment.end <= ACTIVITY_GAP_MS => {
                segment.end = segment.end.max(end);
            }
            _ => {
                finish(&mut finishes, last_main.take());
                segments.push(Span {
                    start,
                    end,
                    live: false,
                });
            }
        }
        if let Some(at) = minute.main_last.filter(|at| *at <= now) {
            last_main = Some((at, minute.main_finished));
        }
    }

    // A session that runs or waits now: its last segment goes on until now, or starts at its
    // last activity (a prompt sent, a hook heard, nothing written yet).
    let mut live = false;
    if matches!(session.state, SessionState::Running | SessionState::Waiting) {
        let since = session.last_activity_at;
        match segments.last_mut() {
            Some(segment) if now - segment.end <= LIVE_REACH_MS => {
                segment.end = now;
                segment.live = true;
                live = true;
            }
            _ if since >= from && since <= now && now - since <= LIVE_REACH_MS => {
                finish(&mut finishes, last_main.take());
                segments.push(Span {
                    start: since,
                    end: now,
                    live: true,
                });
                live = true;
            }
            _ => {}
        }
    }
    if !live {
        finish(&mut finishes, last_main);
    }

    let mut waits: Vec<Span> = requests
        .iter()
        .filter_map(|request| wait_of(request, minutes, from, now))
        .collect();
    waits.sort_by_key(|w| (w.start, w.end));
    let title = session
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| crate::util::first_line(t, TITLE_CHARS))
        .unwrap_or_else(|| crate::conversation::untitled().to_string());
    Row {
        key: RowKey::Session(session.session_id.clone()),
        label: title,
        segments,
        waits,
        finishes,
        figures,
        state: if session.ended_at.is_some() {
            SessionState::Idle
        } else {
            session.state
        },
    }
}

/// How long a permission or a question waited for the user, within the day; `None` for a
/// notice, or a request settled before it showed.
fn wait_of(request: &Request, minutes: &[ActivityMinute], from: i64, now: i64) -> Option<Span> {
    if request.kind == RequestKind::Notice {
        return None;
    }
    let start = request.received_at;
    let pending = request.status == RequestStatus::Pending;
    let mut end = if pending {
        now
    } else {
        request.answered_at.unwrap_or(start)
    };
    if request.status == RequestStatus::Expired {
        // Its hook went away, perhaps with Mirador: Claude Code moved on at its next line.
        let next = minutes.iter().map(|m| m.first).find(|at| *at > start);
        end = end
            .min(next.unwrap_or(end))
            .min(start + LONGEST_EXPIRED_WAIT_MS);
    }
    if !pending && end - start < SHORTEST_WAIT_MS {
        return None;
    }
    let (start, end) = (start.max(from), end.min(now));
    (start <= end).then_some(Span {
        start,
        end,
        live: pending,
    })
}

/// A workspace's row, or « Non classé », or « Ponctuel »: its sessions' segments merged, their
/// waits and finished turns, their tokens added.
fn workspace_row(snapshot: &Snapshot, owner: SessionGroup, members: Vec<Row>) -> Row {
    let open: Vec<&Session> = snapshot
        .sessions
        .iter()
        .filter(|s| snapshot.group(s) == owner)
        .collect();
    let mut figures = Figures::default();
    let mut segments = Vec::new();
    let mut waits = Vec::new();
    let mut finishes = Vec::new();
    for row in members {
        figures.add(&row.figures);
        segments.extend(row.segments);
        waits.extend(row.waits);
        finishes.extend(row.finishes);
    }
    waits.sort_by_key(|w| (w.start, w.end));
    finishes.sort_unstable();
    finishes.dedup();
    let (key, label) = match owner {
        SessionGroup::Workspace(id) => (
            RowKey::Workspace(id),
            snapshot.workspace(Some(id)).map_or_else(
                || present::unsorted().to_string(),
                |w| present::callsign(&w.name, w.client.as_deref()),
            ),
        ),
        SessionGroup::Unsorted => (RowKey::Unsorted, present::unsorted().to_string()),
        SessionGroup::OneOff => (RowKey::OneOff, present::one_off_row().to_string()),
    };
    Row {
        key,
        label,
        segments: union(segments),
        waits,
        finishes,
        figures,
        state: present::workspace_state(&open),
    }
}

/// The segments merged where they overlap; a merged one is live when one of its parts is.
fn union(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|s| (s.start, s.end));
    let mut merged: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start <= last.end => {
                last.end = last.end.max(span.end);
                last.live |= span.live;
            }
            _ => merged.push(span),
        }
    }
    merged
}

// Time

/// The local day of `now`: its date, its start and its end (the next midnight), in
/// milliseconds.
fn day_bounds<Tz: TimeZone>(now: i64, tz: &Tz) -> (NaiveDate, i64, i64) {
    let date = tz
        .timestamp_millis_opt(now)
        .single()
        .map(|at| at.date_naive())
        .unwrap_or_default();
    let start = hour_at(date, 0, tz).unwrap_or(now - now.rem_euclid(86_400_000));
    let end = hour_at(date, 24, tz).unwrap_or(start + 86_400_000);
    (date, start, end)
}

/// The moment a local hour of `date` starts (24: the next midnight); `None` for an hour the
/// clock skips.
fn hour_at<Tz: TimeZone>(date: NaiveDate, hour: u32, tz: &Tz) -> Option<i64> {
    let (date, hour) = if hour >= 24 {
        (date.succ_opt()?, hour - 24)
    } else {
        (date, hour)
    };
    tz.from_local_datetime(&date.and_hms_opt(hour, 0, 0)?)
        .earliest()
        .map(|at| at.timestamp_millis())
}

/// The local hour of a moment of `date`: `(hour, minutes and seconds past it)`; 24 past the
/// day's end.
fn local_hour<Tz: TimeZone>(at: i64, date: NaiveDate, tz: &Tz) -> (u32, bool) {
    match tz.timestamp_millis_opt(at).single() {
        Some(local) if local.date_naive() == date => {
            (local.hour(), local.minute() > 0 || local.second() > 0)
        }
        Some(local) if local.date_naive() > date => (24, false),
        _ => (0, false),
    }
}

/// The axis of a day: whole hours from an hour before `earliest` to an hour after `latest`,
/// within the day; a tick every 1, 2, 3 or 4 hours, the span rounded up to whole steps (later
/// when the day allows, else earlier).
struct Axis {
    start: i64,
    end: i64,
    ticks: Vec<Tick>,
    range_label: String,
}

impl Axis {
    fn new<Tz: TimeZone>(date: NaiveDate, earliest: i64, latest: i64, tz: &Tz) -> Self {
        let first = local_hour(earliest, date, tz)
            .0
            .saturating_sub(AXIS_MARGIN_HOURS);
        let (hour, past) = local_hour(latest, date, tz);
        let last = (hour + u32::from(past) + AXIS_MARGIN_HOURS).min(24);
        let span = last.saturating_sub(first).max(1);
        let step = [1, 2, 3]
            .into_iter()
            .find(|step| span.div_ceil(*step) <= AXIS_INTERVALS)
            .unwrap_or(4);
        let length = span.div_ceil(step) * step;
        let last = (first + length).min(24);
        let first = last.saturating_sub(length);
        let ticks: Vec<Tick> = (first..=last)
            .step_by(step as usize)
            .filter_map(|hour| {
                hour_at(date, hour, tz).map(|at| Tick {
                    at,
                    label: match crate::i18n::current() {
                        crate::i18n::Language::Fr => format!("{hour}\u{a0}h"),
                        crate::i18n::Language::En => format!("{hour}:00"),
                    },
                })
            })
            .collect();
        let start = ticks.first().map_or(0, |t| t.at);
        let end = ticks.last().map_or(start, |t| t.at);
        Self {
            start,
            end,
            ticks,
            range_label: format!("{first}:00 – {last}:00"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Workspace, WorkspaceStatus};
    use chrono::Utc;
    use serde_json::Value;
    use std::path::PathBuf;

    /// 7 December 2026, 0:00 UTC.
    const MIDNIGHT: i64 = 1_796_601_600_000;
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;

    fn at(hours: i64, minutes: i64) -> i64 {
        MIDNIGHT + hours * HOUR + minutes * MINUTE
    }

    fn workspace(id: i64, name: &str, client: Option<&str>) -> Workspace {
        Workspace {
            id,
            key: format!("/w/{id}"),
            name: name.into(),
            client: client.map(str::to_string),
            folders: vec![PathBuf::from(format!("/w/{id}"))],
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

    fn session(id: &str, workspace: Option<i64>, state: SessionState, last: i64) -> Session {
        Session {
            session_id: id.into(),
            workspace_id: workspace,
            title: Some(format!("Tâche {id}")),
            state,
            cwd: PathBuf::from("/w/x"),
            transcript_path: None,
            entrypoint: Some("claude-vscode".into()),
            started_at: at(6, 0),
            last_activity_at: last,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    /// One line a minute from `from` to `to` (inclusive), 1 000 tokens each; the last line
    /// ends the turn when `finished`.
    fn work(from: i64, to: i64, finished: bool) -> Vec<ActivityMinute> {
        let mut minutes = Vec::new();
        let mut t = from;
        while t <= to {
            minutes.push(ActivityMinute {
                minute: t - t.rem_euclid(MINUTE),
                first: t,
                last: t,
                tokens: 1_000,
                cost: 0.01,
                unpriced: false,
                answers: 1,
                main_last: Some(t),
                main_finished: Some(finished && t + MINUTE > to),
            });
            t += MINUTE;
        }
        minutes
    }

    fn request(id: i64, session: &str, received: i64, answered: Option<i64>) -> Request {
        Request {
            id,
            session_id: session.into(),
            agent_id: None,
            kind: RequestKind::Permission,
            tool_name: Some("Bash".into()),
            tool_input: Value::Null,
            suggestions: Vec::new(),
            text: "ls".into(),
            received_at: received,
            status: if answered.is_some() {
                RequestStatus::Answered
            } else {
                RequestStatus::Pending
            },
            answer: None,
            answered_at: answered,
            channel: None,
            in_editor: false,
        }
    }

    #[test]
    fn segments_split_on_silences_and_end_their_turns() {
        let now = at(18, 20);
        let mut minutes = work(at(5, 50), at(6, 10), true);
        minutes.extend(work(at(9, 0), at(9, 30), true));
        // 4 min of silence: the same segment; then 20 min: a new one, the turn going on.
        minutes.extend(work(at(9, 34), at(9, 40), false));
        minutes.extend(work(at(10, 0), at(10, 5), false));
        let s = session("s1", None, SessionState::Review, at(10, 5));
        let row = session_row(&s, &minutes, &[], MIDNIGHT, now);
        let spans: Vec<(i64, i64)> = row.segments.iter().map(|s| (s.start, s.end)).collect();
        assert_eq!(
            spans,
            vec![
                (at(5, 50), at(6, 10)),
                (at(9, 0), at(9, 40)),
                (at(10, 0), at(10, 5))
            ]
        );
        // The turn that ended at 9:30 went on 4 min later: no tick inside a segment.
        assert_eq!(row.finishes, vec![at(6, 10)]);
        assert_eq!(row.figures.tokens, (21 + 31 + 7 + 6) * 1_000);
        assert!(row.segments.iter().all(|s| !s.live));

        // Yesterday's minutes are not today's, a segment across midnight starts at 0:00.
        let mut late = work(MIDNIGHT - 10 * MINUTE, MIDNIGHT + 5 * MINUTE, false);
        late.insert(0, work(MIDNIGHT - 2 * HOUR, MIDNIGHT - 2 * HOUR, true)[0]);
        let row = session_row(&s, &late, &[], MIDNIGHT, now);
        assert_eq!(row.segments.len(), 1);
        assert_eq!(row.segments[0].start, MIDNIGHT);
        assert_eq!(row.figures.tokens, 6 * 1_000);
    }

    #[test]
    fn a_running_session_goes_on_until_now() {
        let now = at(18, 20);
        let minutes = work(at(16, 10), at(18, 12), true);
        let running = session("s1", None, SessionState::Running, at(18, 12));
        let row = session_row(&running, &minutes, &[], MIDNIGHT, now);
        assert_eq!(
            row.segments,
            vec![Span {
                start: at(16, 10),
                end: now,
                live: true
            }]
        );
        assert!(row.finishes.is_empty(), "no tick while it runs");

        // Nothing written yet: from its last activity.
        let fresh = session("s2", None, SessionState::Waiting, at(18, 15));
        let row = session_row(&fresh, &[], &[], MIDNIGHT, now);
        assert_eq!(row.segments.len(), 1);
        assert_eq!(
            (row.segments[0].start, row.segments[0].live),
            (at(18, 15), true)
        );

        // A state left « En cours » for hours (no hook since): not live.
        let stale = session("s3", None, SessionState::Running, at(11, 0));
        let row = session_row(
            &stale,
            &work(at(10, 0), at(11, 0), false),
            &[],
            MIDNIGHT,
            now,
        );
        assert!(!row.segments[0].live);
        assert_eq!(row.segments[0].end, at(11, 0));
    }

    #[test]
    fn decisions_awaited_from_arrival_to_answer() {
        let now = at(18, 20);
        let minutes = work(at(14, 0), at(15, 0), false);
        let mut notice = request(4, "s1", at(14, 30), Some(at(14, 40)));
        notice.kind = RequestKind::Notice;
        let mut expired = request(5, "s1", at(14, 50), Some(at(17, 0)));
        expired.status = RequestStatus::Expired;
        let requests = [
            request(1, "s1", at(14, 10), Some(at(14, 13))),
            // Settled by the editor in 2 s: never showed.
            request(2, "s1", at(14, 20), Some(at(14, 20) + 2_000)),
            request(3, "s1", at(18, 16), None),
            notice,
            expired,
        ];
        let refs: Vec<&Request> = requests.iter().collect();
        let s = session("s1", None, SessionState::Waiting, at(18, 16));
        let row = session_row(&s, &minutes, &refs, MIDNIGHT, now);
        assert_eq!(
            row.waits,
            vec![
                Span {
                    start: at(14, 10),
                    end: at(14, 13),
                    live: false
                },
                Span {
                    start: at(14, 50),
                    end: at(14, 51),
                    live: false
                },
                Span {
                    start: at(18, 16),
                    end: now,
                    live: true
                },
            ]
        );
        assert_eq!(
            activity_words(0, &row.waits),
            "Pas d'activité · 3 décisions attendues, 2 min en moyenne"
        );
        assert_eq!(
            activity_words(85 * MINUTE, &row.waits[..1]),
            "Actif 1 h 25 · 1 décision attendue, 3 min"
        );
        assert_eq!(
            activity_words(48 * MINUTE, &[]),
            "Actif 48 min · aucune décision attendue"
        );
        crate::i18n::with_language(crate::i18n::Language::En, || {
            assert_eq!(
                activity_words(0, &row.waits),
                "No activity · 3 decisions awaited, 2 min on average"
            );
            assert_eq!(
                activity_words(85 * MINUTE, &row.waits[..1]),
                "Active 1 h 25 min · 1 decision awaited, 3 min"
            );
            assert_eq!(
                activity_words(48 * MINUTE, &[]),
                "Active 48 min · no decision awaited"
            );
        });
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            workspaces: vec![
                workspace(1, "Tournées", Some("Coopérative du Vallon")),
                workspace(2, "Mirador", None),
                workspace(3, "Caisse", Some("Kiosque")),
            ],
            sessions: vec![
                session("a", Some(1), SessionState::Review, at(12, 0)),
                session("b", Some(1), SessionState::Running, at(18, 18)),
                session("c", Some(2), SessionState::Waiting, at(18, 16)),
                session("d", None, SessionState::Review, at(9, 0)),
                session("e", Some(3), SessionState::Idle, at(17, 0)),
            ],
            pending: Vec::new(),
            terminal_dialogs: Vec::new(),
            one_off: Default::default(),
            pinned: Default::default(),
            bookmarked: Default::default(),
            task_owners: Vec::new(),
        }
    }

    #[test]
    fn one_row_per_workspace_what_waits_first() {
        let now = at(18, 20);
        let activity = HashMap::from([
            ("a".to_string(), work(at(8, 45), at(12, 0), true)),
            ("b".to_string(), work(at(11, 30), at(18, 18), false)),
            ("c".to_string(), work(at(17, 45), at(18, 10), false)),
            ("d".to_string(), work(at(8, 50), at(9, 0), true)),
        ]);
        let requests = [request(1, "c", at(18, 12), None)];
        let day = day_in(&snapshot(), None, &activity, &requests, now, &Utc);
        let labels: Vec<&str> = day.rows.iter().map(|r| r.label.as_str()).collect();
        // Caisse did nothing today: no row.
        assert_eq!(labels, vec!["MIRADOR", "COO·TOURNÉES", "Non classé"]);
        let tournees = &day.rows[1];
        assert_eq!(
            tournees.segments,
            vec![Span {
                start: at(8, 45),
                end: now,
                live: true
            }],
            "two sessions, one segment, live"
        );
        assert_eq!(tournees.finishes, vec![at(12, 0)]);
        assert_eq!(tournees.figures.tokens, (196 + 409) * 1_000);
        assert_eq!(day.rows[0].waits.len(), 1);

        // First activity 8:45, now 18:20: an hour around, in whole steps of 2.
        assert_eq!(day.range_label, "7:00 – 21:00");
        assert_eq!(day.ticks.len(), 8);
        assert_eq!(day.ticks[0].label, "7\u{a0}h");
        assert_eq!((day.start, day.end), (at(7, 0), at(21, 0)));
        assert_eq!(day.now, Some(now));
        assert_eq!(day.now_label, "18:20");

        let ranked: Vec<String> = day.ranked().into_iter().map(|r| r.label).collect();
        assert_eq!(ranked, vec!["COO·TOURNÉES", "MIRADOR", "Non classé"]);
        assert_eq!(day.ranked()[0].share, 1.0);
        let total = (196 + 409 + 26 + 11) * 1_000;
        assert_eq!(day.figures().tokens, total);
        assert_eq!(
            day.tokens_label().as_deref(),
            Some("642\u{a0}k tokens · ≈ 6,42\u{a0}$ au tarif de l'API")
        );
        assert!(
            day.activity_label()
                .starts_with("Actif 9 h 35 · 1 décision attendue")
        );
    }

    #[test]
    fn one_off_sessions_have_their_own_row_after_unsorted() {
        let now = at(18, 20);
        let mut snapshot = snapshot();
        snapshot
            .sessions
            .push(session("p", None, SessionState::Waiting, at(18, 0)));
        snapshot
            .sessions
            .push(session("q", None, SessionState::Review, at(10, 0)));
        snapshot.one_off = ["p".to_string(), "q".to_string()].into();
        let activity = HashMap::from([
            ("a".to_string(), work(at(8, 45), at(12, 0), true)),
            ("d".to_string(), work(at(8, 50), at(9, 0), true)),
            ("p".to_string(), work(at(17, 50), at(18, 0), false)),
            ("q".to_string(), work(at(9, 30), at(10, 0), true)),
        ]);
        let requests = [request(1, "p", at(18, 5), None)];
        let day = day_in(&snapshot, None, &activity, &requests, now, &Utc);
        let ids: Vec<String> = day.rows.iter().map(|r| r.key.id()).collect();
        // Even waiting, « Ponctuel » stays last; « Non classé » holds « d » alone.
        assert_eq!(
            ids,
            vec!["workspace-2", "workspace-1", "unsorted", "one-off"]
        );
        let labels: Vec<&str> = day.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            vec!["MIRADOR", "COO·TOURNÉES", "Non classé", "Ponctuel"]
        );
        let unsorted = &day.rows[2];
        assert_eq!(
            unsorted.figures.tokens,
            work(at(8, 50), at(9, 0), true)
                .iter()
                .map(|m| m.tokens)
                .sum::<u64>(),
            "the one-off sessions' tokens are not « Non classé »'s"
        );
        let one_off = &day.rows[3];
        assert_eq!(one_off.segments.len(), 2);
        assert_eq!(one_off.waits.len(), 1);
        assert_eq!(one_off.state, SessionState::Waiting);
        assert!(day.ranked().iter().any(|r| r.label == "Ponctuel"));
    }

    #[test]
    fn a_workspace_day_has_a_row_per_session() {
        let now = at(18, 20);
        let activity = HashMap::from([
            ("a".to_string(), work(at(8, 45), at(12, 0), true)),
            ("b".to_string(), work(at(11, 30), at(18, 18), false)),
            ("c".to_string(), work(at(17, 45), at(18, 10), false)),
        ]);
        let day = day_in(&snapshot(), Some(1), &activity, &[], now, &Utc);
        let labels: Vec<&str> = day.rows.iter().map(|r| r.label.as_str()).collect();
        // In the order of the day: a running session does not move up.
        assert_eq!(labels, vec!["Tâche a", "Tâche b"]);
        assert_eq!(day.rows[1].key.id(), "session-b");
        assert!(
            day.rows[1]
                .summary()
                .starts_with("Actif 6 h 50 · aucune décision attendue · 409")
        );
        assert!(
            day_in(&snapshot(), Some(3), &activity, &[], now, &Utc)
                .rows
                .is_empty()
        );
    }

    #[test]
    fn the_axis_spans_the_activity_and_an_hour_around() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let labels = |axis: &Axis| -> Vec<String> {
            axis.ticks
                .iter()
                .map(|t| t.label.replace('\u{a0}', " "))
                .collect()
        };
        // 10:35 → 18:53 (now): 9 h → 20 h, 11 hours in whole steps of 2.
        let axis = Axis::new(date, at(10, 35), at(18, 53), &Utc);
        assert_eq!(axis.range_label, "9:00 – 21:00");
        assert_eq!(
            labels(&axis),
            ["9 h", "11 h", "13 h", "15 h", "17 h", "19 h", "21 h"]
        );
        assert_eq!((axis.start, axis.end), (at(9, 0), at(21, 0)));
        // A short afternoon: a tick every hour.
        let axis = Axis::new(date, at(14, 10), at(15, 0), &Utc);
        assert_eq!(labels(&axis), ["13 h", "14 h", "15 h", "16 h"]);
        // 6:40 → 21:10: 5 h → 23 h, a tick every 3.
        let axis = Axis::new(date, at(6, 40), at(21, 10), &Utc);
        assert_eq!(axis.range_label, "5:00 – 23:00");
        assert_eq!(axis.ticks.len(), 7);
        // Late: whole steps end at midnight, the start moves earlier.
        let axis = Axis::new(date, at(20, 30), at(23, 10), &Utc);
        assert_eq!(axis.range_label, "19:00 – 24:00");
        assert_eq!(axis.end, MIDNIGHT + 24 * HOUR);
        let axis = Axis::new(date, at(1, 0), at(23, 30), &Utc);
        assert_eq!(axis.range_label, "0:00 – 24:00");
        assert_eq!(axis.ticks.len(), 7);
        assert_eq!(
            day_bounds(at(18, 20), &Utc),
            (date, MIDNIGHT, MIDNIGHT + 24 * HOUR)
        );
    }

    #[test]
    fn the_smallest_add_up_past_eight_lines() {
        let row = |id: i64, tokens: u64| Row {
            key: RowKey::Workspace(id),
            label: format!("W{id}"),
            segments: Vec::new(),
            waits: Vec::new(),
            finishes: Vec::new(),
            figures: Figures {
                tokens,
                cost: tokens as f64 / 1e6,
                unpriced: false,
            },
            state: SessionState::Idle,
        };
        let mut day = Day {
            start: 0,
            end: 1,
            range_label: String::new(),
            ticks: Vec::new(),
            now: None,
            now_label: String::new(),
            rows: (1..=12).map(|id| row(id, id as u64 * 1_000)).collect(),
        };
        let ranked = day.ranked();
        assert_eq!(ranked.len(), RANKED_LINES);
        assert_eq!(ranked[0].label, "W12");
        assert_eq!(ranked[6].label, "W6");
        let others = ranked.last().unwrap();
        assert_eq!(
            (others.key.as_ref(), others.label.as_str()),
            (None, "5 autres")
        );
        assert_eq!(others.figures.tokens, 15_000);
        // 15 k together against 12 k for the first: the bar stops at full.
        assert_eq!(others.share, 1.0);

        // Eight rows fit: no line together.
        day.rows.truncate(8);
        let ranked = day.ranked();
        assert_eq!(ranked.len(), 8);
        assert!(ranked.iter().all(|r| r.key.is_some()));
    }

    #[test]
    fn figures_read_short() {
        let figures = Figures {
            tokens: 41_700_000,
            cost: 68.5,
            unpriced: false,
        };
        assert_eq!(figures.tokens_short(), "42\u{a0}M");
        assert_eq!(figures.cost_short(), "≈ 68,50\u{a0}$");
        let unknown = Figures {
            unpriced: true,
            ..figures
        };
        assert_eq!(unknown.cost_short(), "≈ 68,50\u{a0}$ + ?");
    }
}
