//! Mirador's own history of the work, session by session and day by day (`day_usage`): Claude
//! Code deletes its transcripts after `cleanupPeriodDays` (30 by default), so Mirador keeps what
//! they said while they are there.
//!
//! - [`sync`] lists the main transcripts of Claude Code's `projects` folder and reads again only
//!   those whose signature changed (sizes and latest date of the file and its subagents' files,
//!   `usage_files`). Each one is read whole by a fresh [`TokenMeter`] (or taken from the live one,
//!   which already holds the transcripts of the last 7 days): its minutes, subagents included.
//! - The minutes are grouped by local day: tokens, API cost, answers, and the minutes Claude was
//!   at work ([`DayMinutes`]): those it wrote in, plus the silences of 5 min or less between two
//!   of them, as « Journée » draws its segments (`timeline::ACTIVITY_GAP_MS`). The tokens are
//!   also kept local hour by local hour ([`HourTokens`]), for the « Jour » page.
//! - A transcript that disappeared keeps its rows: that is the point. A transcript read again
//!   never lowers a day already kept ([`merge`]): Claude Code may delete a long session's old
//!   subagent files.
//! - The hours came later (migration 14): it forgot every signature, so the next sync reads each
//!   transcript still there once more and gives its days their hours. The days of the
//!   transcripts already deleted keep their figures without hours (`hours: None`).
//! - The cost is kept with the day, so a model Mirador learns to price later would stay unpriced
//!   in the sessions already over: when the price table changes ([`PRICES_KEY`]), the sessions
//!   with an unpriced day are read once more. The other sessions keep the cost they had.
//! - Left out, as the sessions shown: `claude -p` and the Agent SDK (`sdk-…` entry points), and
//!   the sessions in the ignored folders (temporary folders: Mirador's own calls to Haiku).

use crate::pricing::PRICES_DATE;
use crate::store::{Store, StoreError};
use crate::timeline::ACTIVITY_GAP_MS;
use crate::transcript::lines_forward;
use crate::transcript::scan::session_id_of;
use crate::transcript::tokens::{ActivityMinute, TokenMeter};
use chrono::{NaiveDate, TimeZone, Timelike};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

pub const MINUTES_PER_DAY: usize = 24 * 60;
pub const HOURS_PER_DAY: usize = 24;
const MINUTE_MS: i64 = 60_000;
/// Read at most this much from the start of a transcript for its folder and entry point.
const HEAD_BUDGET: u64 = 2 * 1024 * 1024;
/// The rows of this many transcripts are written together (one transaction, one lock).
const BATCH_FILES: usize = 40;
/// …or of the transcripts read in this long.
const BATCH_TIME: Duration = Duration::from_secs(2);
/// During a long sync, the apps are told at most this often that the history grew.
const PROGRESS_EVERY: Duration = Duration::from_secs(10);

/// Setting: the date of the price table the kept days were last read with.
const PRICES_KEY: &str = "history.prices_date";

/// The minutes of a local day Claude was at work, one bit each (1 440 bits, 180 bytes).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DayMinutes([u8; MINUTES_PER_DAY / 8]);

impl Default for DayMinutes {
    fn default() -> Self {
        Self([0; MINUTES_PER_DAY / 8])
    }
}

impl std::fmt::Debug for DayMinutes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DayMinutes({} min)", self.count())
    }
}

impl DayMinutes {
    /// Minute `index` of the day (0 is 0:00); past the day's end, the last minute.
    pub fn set(&mut self, index: usize) {
        let index = index.min(MINUTES_PER_DAY - 1);
        self.0[index / 8] |= 1 << (index % 8);
    }

    pub fn contains(&self, index: usize) -> bool {
        index < MINUTES_PER_DAY && self.0[index / 8] & (1 << (index % 8)) != 0
    }

    /// How many minutes are set.
    pub fn count(&self) -> u32 {
        self.0.iter().map(|byte| byte.count_ones()).sum()
    }

    /// The minutes of both (two sessions at work at once count once).
    pub fn union(&mut self, other: &DayMinutes) {
        for (mine, theirs) in self.0.iter_mut().zip(other.0.iter()) {
            *mine |= theirs;
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// From the database: a shorter blob leaves the rest empty, a longer one is cut.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut minutes = Self::default();
        let length = bytes.len().min(minutes.0.len());
        minutes.0[..length].copy_from_slice(&bytes[..length]);
        minutes
    }
}

/// The tokens of a local day, hour by hour (hour 0 is 0:00 to 1:00), read from the local time
/// as the minutes are: a change of hour puts the repeated hour's tokens together, and leaves the
/// skipped one empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HourTokens(pub [u64; HOURS_PER_DAY]);

impl HourTokens {
    /// Bytes in the database: 24 × u64, little-endian.
    pub const BYTES: usize = HOURS_PER_DAY * 8;

    /// Tokens of hour `hour` (0 to 23); past the day's end, the last hour.
    pub fn add(&mut self, hour: usize, tokens: u64) {
        let hour = hour.min(HOURS_PER_DAY - 1);
        self.0[hour] = self.0[hour].saturating_add(tokens);
    }

    pub fn get(&self, hour: usize) -> u64 {
        self.0.get(hour).copied().unwrap_or(0)
    }

    /// The tokens of hours 0 to `hour`, included.
    pub fn until(&self, hour: usize) -> u64 {
        self.0[..=hour.min(HOURS_PER_DAY - 1)].iter().sum()
    }

    /// Both days' tokens, hour by hour.
    pub fn add_all(&mut self, other: &HourTokens) {
        for (mine, theirs) in self.0.iter_mut().zip(other.0.iter()) {
            *mine = mine.saturating_add(*theirs);
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        self.0
            .iter()
            .flat_map(|tokens| tokens.to_le_bytes())
            .collect()
    }

    /// From the database: a shorter blob leaves the last hours empty, a longer one is cut.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let mut hours = Self::default();
        for (hour, chunk) in hours.0.iter_mut().zip(bytes.chunks_exact(8)) {
            *hour = u64::from_le_bytes(chunk.try_into().unwrap_or_default());
        }
        hours
    }
}

/// One session's local day.
#[derive(Debug, Clone, PartialEq)]
pub struct DayUsage {
    pub day: NaiveDate,
    pub session_id: String,
    /// The folder the session ran in; empty when the transcript does not tell.
    pub cwd: String,
    pub tokens: u64,
    /// What those tokens would cost billed by the API (the answers that could be priced).
    pub cost: f64,
    /// An answer of a model Mirador cannot price.
    pub unpriced: bool,
    /// Claude's answers (API calls), subagents' included.
    pub answers: u32,
    pub minutes: DayMinutes,
    /// Its tokens hour by hour; `None` for a day kept before Mirador counted them (migration 14)
    /// whose transcript is gone.
    pub hours: Option<HourTokens>,
}

/// What tells a transcript changed: its size and its subagents' together, and the latest date
/// among them (milliseconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Signature {
    pub size: u64,
    pub modified: i64,
}

/// A transcript read: its days, to merge with those kept.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionRead {
    pub path: String,
    pub signature: Signature,
    pub session_id: String,
    pub days: Vec<DayUsage>,
}

/// The days of a session as last kept and as read now, merged: a day read again takes the
/// figures of the reading with the most tokens (they only grow while the transcript is written;
/// fewer means a file went away), its hours with them, and the minutes of both; a day no longer
/// read stays. A kept day that wins without hours stays without: the hours of a reading with
/// fewer tokens would not add up to the day's.
pub fn merge(kept: Vec<DayUsage>, read: Vec<DayUsage>) -> Vec<DayUsage> {
    let mut days: BTreeMap<NaiveDate, DayUsage> =
        kept.into_iter().map(|day| (day.day, day)).collect();
    for day in read {
        match days.get_mut(&day.day) {
            Some(old) if old.tokens > day.tokens => {
                old.minutes.union(&day.minutes);
                old.cwd = day.cwd;
            }
            Some(old) => {
                let minutes = old.minutes;
                *old = day;
                old.minutes.union(&minutes);
            }
            None => {
                days.insert(day.day, day);
            }
        }
    }
    days.into_values().collect()
}

/// A session's minutes (oldest first, as [`TokenMeter::activity`] gives them) grouped by local
/// day. A silence of [`ACTIVITY_GAP_MS`] or less between two minutes of work counts as work.
pub fn days_of<Tz: TimeZone>(
    session_id: &str,
    cwd: &str,
    minutes: &[ActivityMinute],
    tz: &Tz,
) -> Vec<DayUsage> {
    let mut days: BTreeMap<NaiveDate, DayUsage> = BTreeMap::new();
    let new_day = |date: NaiveDate| DayUsage {
        day: date,
        session_id: session_id.to_string(),
        cwd: cwd.to_string(),
        tokens: 0,
        cost: 0.0,
        unpriced: false,
        answers: 0,
        minutes: DayMinutes::default(),
        hours: Some(HourTokens::default()),
    };
    let mut previous: Option<&ActivityMinute> = None;
    for minute in minutes {
        if let Some(previous) = previous.filter(|p| minute.first - p.last <= ACTIVITY_GAP_MS) {
            let mut at = previous.minute + MINUTE_MS;
            while at < minute.minute {
                if let Some((date, index)) = local_minute(at, tz) {
                    days.entry(date)
                        .or_insert_with(|| new_day(date))
                        .minutes
                        .set(index);
                }
                at += MINUTE_MS;
            }
        }
        if let Some((date, index)) = local_minute(minute.minute, tz) {
            let day = days.entry(date).or_insert_with(|| new_day(date));
            day.minutes.set(index);
            day.tokens += minute.tokens;
            day.cost += minute.cost;
            day.unpriced |= minute.unpriced;
            day.answers += minute.answers;
            day.hours
                .get_or_insert_with(HourTokens::default)
                .add(index / 60, minute.tokens);
        }
        previous = Some(minute);
    }
    days.into_values().collect()
}

/// The local date of a moment and its minute in that day, read from the local time (a change
/// of hour gives the same minute twice, or skips some).
pub fn local_minute<Tz: TimeZone>(at: i64, tz: &Tz) -> Option<(NaiveDate, usize)> {
    let local = tz.timestamp_millis_opt(at).single()?;
    let index = (local.hour() * 60 + local.minute()) as usize;
    Some((local.date_naive(), index.min(MINUTES_PER_DAY - 1)))
}

/// Runs `f` on the store, under whatever lock guards it.
pub trait StoreAccess {
    fn with_store<T>(&self, f: impl FnOnce(&Store) -> T) -> T;
}

impl StoreAccess for Store {
    fn with_store<T>(&self, f: impl FnOnce(&Store) -> T) -> T {
        f(self)
    }
}

/// Where the transcripts are, and the folders whose sessions are left out.
#[derive(Debug, Clone)]
pub struct Source {
    projects: PathBuf,
    ignored: Vec<PathBuf>,
}

impl Source {
    /// `projects`: Claude Code's `projects` folder. `ignored`: as `DetectConfig::ignored`.
    pub fn new(projects: PathBuf, ignored: &[PathBuf]) -> Self {
        let mut all: Vec<PathBuf> = Vec::new();
        for folder in ignored {
            all.push(folder.clone());
            // `/tmp` is `/private/tmp` on macOS, and transcripts hold the real path.
            if let Ok(real) = crate::paths::canonical(folder) {
                if &real != folder {
                    all.push(real);
                }
            }
        }
        Self {
            projects,
            ignored: all,
        }
    }

    /// A script (`claude -p`, the Agent SDK), or a session in an ignored folder.
    fn left_out(&self, head: &Head) -> bool {
        let scripted = head
            .entrypoint
            .as_deref()
            .is_some_and(|e| e.starts_with("sdk"));
        let ignored = head
            .cwd
            .as_deref()
            .is_some_and(|cwd| self.ignored.iter().any(|f| Path::new(cwd).starts_with(f)));
        scripted || ignored
    }
}

/// How a sync spends its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// Rests after each file read, about as long as reading it took: the first backfill reads
    /// gigabytes, the machine stays quiet.
    Gentle,
    /// As fast as it goes (tests, measures).
    Full,
}

/// What a sync did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Main transcripts found.
    pub listed: usize,
    /// Read again (their signature changed).
    pub read: usize,
    /// Bytes read from disk (the live meter's transcripts cost nothing).
    pub bytes: u64,
    /// The kept days changed.
    pub changed: bool,
}

/// A main transcript found.
struct Listed {
    session_id: String,
    path: PathBuf,
    signature: Signature,
}

/// Reads the transcripts whose signature changed and keeps their days. `live`: the minutes the
/// live token meter holds for a transcript, read up to now (`None`: read it here). `progress` is
/// called now and then during a long sync when the kept days changed.
pub fn sync(
    access: &impl StoreAccess,
    source: &Source,
    live: &dyn Fn(&Path) -> Option<Vec<ActivityMinute>>,
    pace: Pace,
    progress: &mut dyn FnMut(),
) -> Result<SyncReport, StoreError> {
    sync_in(access, source, live, pace, progress, &chrono::Local)
}

fn sync_in<Tz: TimeZone>(
    access: &impl StoreAccess,
    source: &Source,
    live: &dyn Fn(&Path) -> Option<Vec<ActivityMinute>>,
    pace: Pace,
    progress: &mut dyn FnMut(),
    tz: &Tz,
) -> Result<SyncReport, StoreError> {
    let listed = list(&source.projects);
    let mut report = SyncReport {
        listed: listed.len(),
        ..SyncReport::default()
    };
    let (known, new_prices, unpriced) = access.with_store(|store| {
        let new_prices = store.setting(PRICES_KEY)?.as_deref() != Some(PRICES_DATE);
        let unpriced = if new_prices {
            store.unpriced_sessions()?
        } else {
            HashSet::new()
        };
        Ok::<_, StoreError>((store.usage_signatures()?, new_prices, unpriced))
    })?;
    let mut changed: Vec<Listed> = listed
        .into_iter()
        .filter(|t| {
            known.get(&path_key(&t.path)) != Some(&t.signature) || unpriced.contains(&t.session_id)
        })
        .collect();
    // The latest first: the current weeks fill before the old months.
    changed.sort_by_key(|t| std::cmp::Reverse(t.signature.modified));

    let mut batch: Vec<SessionRead> = Vec::new();
    let mut batch_started = Instant::now();
    let mut told = Instant::now();
    let mut untold = false;
    for transcript in changed {
        let started = Instant::now();
        let head = read_head(&transcript.path);
        let minutes = if source.left_out(&head) {
            Vec::new()
        } else if let Some(minutes) = live(&transcript.path) {
            minutes
        } else {
            let mut meter = TokenMeter::default();
            meter.update(&transcript.path);
            report.bytes += transcript.signature.size;
            meter.activity(&transcript.path, 0)
        };
        let cwd = head.cwd.unwrap_or_default();
        batch.push(SessionRead {
            path: path_key(&transcript.path),
            signature: transcript.signature,
            days: days_of(&transcript.session_id, &cwd, &minutes, tz),
            session_id: transcript.session_id,
        });
        report.read += 1;
        if batch.len() >= BATCH_FILES || batch_started.elapsed() >= BATCH_TIME {
            let saved = save(access, std::mem::take(&mut batch))?;
            report.changed |= saved;
            untold |= saved;
            batch_started = Instant::now();
            if untold && told.elapsed() >= PROGRESS_EVERY {
                progress();
                told = Instant::now();
                untold = false;
            }
        }
        if pace == Pace::Gentle {
            std::thread::sleep(started.elapsed().max(Duration::from_millis(2)));
        }
    }
    if !batch.is_empty() {
        report.changed |= save(access, batch)?;
    }
    // Last: a sync cut short reads them again next time.
    if new_prices {
        access.with_store(|store| store.set_setting(PRICES_KEY, PRICES_DATE))?;
    }
    Ok(report)
}

/// Merges each transcript's days with those kept, in one transaction. True when a day changed.
fn save(access: &impl StoreAccess, batch: Vec<SessionRead>) -> Result<bool, StoreError> {
    access.with_store(|store| {
        let mut merged = Vec::with_capacity(batch.len());
        for read in batch {
            let kept = store.session_days(&read.session_id)?;
            let days = merge(kept.clone(), read.days);
            let changed = days != kept;
            merged.push((
                SessionRead {
                    days: if changed { days } else { Vec::new() },
                    ..read
                },
                changed,
            ));
        }
        store.save_session_days(&merged)
    })
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The main transcripts (`<projects>/<folder>/<session>.jsonl`) with their signature; for a
/// session found in two folders, the latest.
fn list(projects: &Path) -> Vec<Listed> {
    let mut by_session: HashMap<String, Listed> = HashMap::new();
    let folders = std::fs::read_dir(projects).into_iter().flatten().flatten();
    for folder in folders {
        if !folder.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            let Some(session_id) = session_id_of(&path) else {
                continue;
            };
            let Ok(meta) = file.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let mut signature = Signature {
                size: meta.len(),
                modified: modified_ms(&meta),
            };
            for (size, modified) in subagent_files(&path) {
                signature.size += size;
                signature.modified = signature.modified.max(modified);
            }
            let listed = Listed {
                session_id: session_id.clone(),
                path,
                signature,
            };
            match by_session.get_mut(&session_id) {
                Some(other)
                    if (other.signature.modified, &other.path)
                        >= (listed.signature.modified, &listed.path) => {}
                Some(other) => *other = listed,
                None => {
                    by_session.insert(session_id, listed);
                }
            }
        }
    }
    by_session.into_values().collect()
}

fn modified_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

/// The size and date of each subagent's file (`<folder>/<session>/subagents/*.jsonl`).
fn subagent_files(transcript: &Path) -> Vec<(u64, i64)> {
    let Some(stem) = transcript.file_stem() else {
        return Vec::new();
    };
    let folder = transcript.with_file_name(stem).join("subagents");
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "jsonl"))
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| (meta.len(), modified_ms(&meta)))
        .collect()
}

/// What the first lines of a transcript say about its session.
#[derive(Debug, Default)]
struct Head {
    cwd: Option<String>,
    entrypoint: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct HeadLine {
    cwd: Option<String>,
    entrypoint: Option<String>,
    #[serde(rename = "isSidechain")]
    sidechain: Option<bool>,
}

/// The folder and the entry point of the first line of the main conversation that has a folder.
fn read_head(path: &Path) -> Head {
    let mut head = Head::default();
    lines_forward(path, HEAD_BUDGET, |bytes| {
        if !contains(bytes, b"\"cwd\"") {
            return true;
        }
        let Ok(line) = serde_json::from_slice::<HeadLine>(bytes) else {
            return true;
        };
        let Some(cwd) = line.cwd.filter(|c| !c.is_empty()) else {
            return true;
        };
        if line.sidechain == Some(true) {
            return true;
        }
        head.cwd = Some(cwd);
        head.entrypoint = line.entrypoint.filter(|e| !e.is_empty());
        false
    });
    head
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, Utc};
    use serde_json::json;

    /// 7 December 2026, 0:00 UTC.
    const MIDNIGHT: i64 = 1_796_601_600_000;

    fn minute(at: i64, tokens: u64) -> ActivityMinute {
        ActivityMinute {
            minute: at - at.rem_euclid(MINUTE_MS),
            first: at,
            last: at,
            tokens,
            cost: tokens as f64 / 1e6,
            unpriced: false,
            answers: 1,
            main_last: Some(at),
            main_finished: Some(true),
        }
    }

    #[test]
    fn minutes_count_once_and_unite() {
        let mut a = DayMinutes::default();
        a.set(0);
        a.set(1439);
        a.set(5000);
        assert!(a.contains(0) && a.contains(1439) && !a.contains(1));
        assert_eq!(a.count(), 2, "past the end: the last minute");
        let mut b = DayMinutes::default();
        b.set(1439);
        b.set(600);
        a.union(&b);
        assert_eq!(a.count(), 3);
        assert_eq!(DayMinutes::from_bytes(a.as_bytes()), a);
        assert_eq!(DayMinutes::from_bytes(&[0b11]).count(), 2);
        assert_eq!(DayMinutes::from_bytes(&[0xff; 400]).count(), 1440);
    }

    #[test]
    fn hours_add_up_and_round_trip() {
        let mut hours = HourTokens::default();
        hours.add(0, 5);
        hours.add(9, 1_000);
        hours.add(9, 24);
        hours.add(99, 7);
        assert_eq!((hours.get(9), hours.get(23), hours.get(24)), (1_024, 7, 0));
        assert_eq!(
            (hours.until(0), hours.until(9), hours.until(50)),
            (5, 1_029, 1_036)
        );
        let bytes = hours.to_bytes();
        assert_eq!(bytes.len(), HourTokens::BYTES);
        assert_eq!(HourTokens::from_bytes(&bytes), hours);
        // A shorter blob leaves the last hours empty, a longer one is cut.
        assert_eq!(HourTokens::from_bytes(&bytes[..80]).get(9), 1_024);
        assert_eq!(HourTokens::from_bytes(&bytes[..80]).get(23), 0);
        assert_eq!(
            HourTokens::from_bytes(&[bytes.clone(), vec![1; 9]].concat()),
            hours
        );
        let mut both = hours;
        both.add_all(&hours);
        assert_eq!(both.get(9), 2_048);
    }

    #[test]
    fn minutes_go_to_their_local_day() {
        // 23:58 to 00:02 in Paris (UTC+1): two days; the silence of 3 min at 23:59 is work.
        let paris = FixedOffset::east_opt(3600).unwrap();
        let late = MIDNIGHT - 2 * MINUTE_MS - 3600 * 1000; // 22:58 UTC: 23:58 in Paris.
        let minutes = [
            minute(late, 100),
            minute(late + 4 * MINUTE_MS, 50),
            // 20 min later: a new stretch, the silence is not work.
            minute(late + 24 * MINUTE_MS, 7),
        ];
        let days = days_of("s1", "/w/a", &minutes, &paris);
        assert_eq!(days.len(), 2);
        let (first, second) = (&days[0], &days[1]);
        assert_eq!(first.day, NaiveDate::from_ymd_opt(2026, 12, 6).unwrap());
        assert_eq!(
            (first.tokens, first.answers, first.minutes.count()),
            (100, 1, 2)
        );
        assert!(first.minutes.contains(23 * 60 + 58) && first.minutes.contains(23 * 60 + 59));
        assert_eq!(first.hours.unwrap().get(23), 100);
        assert_eq!(second.day, NaiveDate::from_ymd_opt(2026, 12, 7).unwrap());
        assert_eq!((second.tokens, second.answers), (57, 2));
        // 0:02 and 0:22: the first hour.
        assert_eq!(second.hours.unwrap().get(0), 57);
        assert_eq!(second.hours.unwrap().until(23), 57);
        // 0:00, 0:01 (silence), 0:02 (work), then 0:22 alone.
        assert_eq!(second.minutes.count(), 4);
        assert!(second.minutes.contains(22) && !second.minutes.contains(10));
        assert_eq!(second.cwd, "/w/a");
        // In UTC, all on the 6th.
        assert_eq!(days_of("s1", "", &minutes, &Utc).len(), 1);
    }

    #[test]
    fn a_change_of_hour_keeps_the_local_minutes() {
        use crate::recap::tests::Paris2026;
        // 25 October 2026, Paris goes back from 3:00 to 2:00: 2:30 happens twice (0:30 and
        // 1:30 UTC) and counts once.
        let first = 1_792_888_200_000_i64;
        let days = days_of(
            "s",
            "",
            &[minute(first, 1), minute(first + 3_600_000, 1)],
            &Paris2026,
        );
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].day, NaiveDate::from_ymd_opt(2026, 10, 25).unwrap());
        assert!(days[0].minutes.contains(150));
        assert_eq!((days[0].minutes.count(), days[0].tokens), (1, 2));
        // 29 March 2026, from 2:00 to 3:00: 1:30 UTC is 3:30.
        let spring = 1_774_747_800_000_i64;
        assert_eq!(
            local_minute(spring, &Paris2026),
            Some((NaiveDate::from_ymd_opt(2026, 3, 29).unwrap(), 3 * 60 + 30))
        );
    }

    #[test]
    fn hours_follow_the_local_clock_across_a_change_of_hour() {
        use crate::recap::tests::Paris2026;
        const HOUR: i64 = 3_600_000;
        // 25 October 2026: 0:30 and 1:30 UTC are both 2:30 in Paris, 2:30 UTC is 3:30.
        let autumn = 1_792_888_200_000_i64;
        let days = days_of(
            "s",
            "",
            &[
                minute(autumn, 10),
                minute(autumn + HOUR, 20),
                minute(autumn + 2 * HOUR, 5),
            ],
            &Paris2026,
        );
        assert_eq!(days.len(), 1);
        let hours = days[0].hours.unwrap();
        assert_eq!((hours.get(1), hours.get(2), hours.get(3)), (0, 30, 5));
        assert_eq!(hours.until(23), days[0].tokens);
        // 29 March 2026: 0:30 UTC is 1:30, 1:30 UTC already 3:30; no 2:00 that day.
        let spring = 1_774_747_800_000_i64;
        let days = days_of(
            "s",
            "",
            &[minute(spring - HOUR, 4), minute(spring, 6)],
            &Paris2026,
        );
        let hours = days[0].hours.unwrap();
        assert_eq!((hours.get(1), hours.get(2), hours.get(3)), (4, 0, 6));
        // 23:30 UTC on the 28th is 0:30 on the 29th in Paris (UTC+1).
        let late = days_of("s", "", &[minute(spring - 2 * HOUR, 9)], &Paris2026);
        assert_eq!(late[0].day, NaiveDate::from_ymd_opt(2026, 3, 29).unwrap());
        assert_eq!(late[0].hours.unwrap().get(0), 9);
    }

    fn day(date: u32, tokens: u64, minutes: &[usize]) -> DayUsage {
        let mut bits = DayMinutes::default();
        for m in minutes {
            bits.set(*m);
        }
        DayUsage {
            day: NaiveDate::from_ymd_opt(2026, 12, date).unwrap(),
            session_id: "s".into(),
            cwd: "/w".into(),
            tokens,
            cost: tokens as f64,
            unpriced: false,
            answers: 1,
            minutes: bits,
            hours: None,
        }
    }

    #[test]
    fn a_reading_never_lowers_a_kept_day() {
        let kept = vec![day(1, 500, &[1]), day(2, 100, &[2]), day(3, 80, &[3])];
        let read = vec![day(2, 300, &[4]), day(3, 10, &[5]), day(4, 9, &[6])];
        let merged = merge(kept, read);
        let figures: Vec<(u32, u64, u32)> = merged
            .iter()
            .map(|d| (chrono::Datelike::day(&d.day), d.tokens, d.minutes.count()))
            .collect();
        // The 1st, no longer read, stays; the 3rd keeps its 80 tokens and adds the minute.
        assert_eq!(
            figures,
            vec![(1, 500, 1), (2, 300, 2), (3, 80, 2), (4, 9, 1)]
        );
    }

    fn with_hours(mut day: DayUsage, hour: usize) -> DayUsage {
        let mut hours = HourTokens::default();
        hours.add(hour, day.tokens);
        day.hours = Some(hours);
        day
    }

    #[test]
    fn a_reading_that_wins_brings_its_hours() {
        let kept = vec![
            day(1, 500, &[1]),
            day(2, 100, &[2]),
            with_hours(day(3, 80, &[3]), 1),
        ];
        let read = vec![
            // As many tokens: the reading wins, its hours with it.
            with_hours(day(1, 500, &[1]), 9),
            // Fewer: the day kept stays, without hours (they would not add up).
            with_hours(day(2, 90, &[2]), 10),
            with_hours(day(3, 120, &[4]), 4),
        ];
        let merged = merge(kept, read);
        let hours: Vec<Option<(u64, u64)>> = merged
            .iter()
            .map(|d| d.hours.map(|h| (h.get(9), h.get(4))))
            .collect();
        assert_eq!(hours, vec![Some((500, 0)), None, Some((0, 120))]);
        assert_eq!(merged[1].tokens, 100);
        assert_eq!(merged[2].minutes.count(), 2, "the minutes of both");
        // A day kept with its hours keeps them against a smaller reading.
        let kept = vec![with_hours(day(5, 300, &[5]), 7)];
        let merged = merge(kept.clone(), vec![with_hours(day(5, 200, &[5]), 8)]);
        assert_eq!(merged[0].hours, kept[0].hours);
    }

    /// A line of Claude's answer, as Claude Code writes it.
    fn answer(id: &str, at: &str, output: u64, cwd: &str, sidechain: bool) -> String {
        json!({
            "type": "assistant",
            "cwd": cwd,
            "isSidechain": sidechain,
            "timestamp": at,
            "message": {"id": id, "model": "claude-opus-5-5", "stop_reason": "end_turn",
                        "content": [{"type": "text", "text": "usage"}],
                        "usage": {"input_tokens": 10, "output_tokens": output}}
        })
        .to_string()
            + "\n"
    }

    fn prompt(at: &str, cwd: &str, entrypoint: &str) -> String {
        json!({"type": "user", "cwd": cwd, "entrypoint": entrypoint, "timestamp": at,
               "message": {"role": "user", "content": "go"}})
        .to_string()
            + "\n"
    }

    fn write(path: &Path, lines: &[String]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, lines.concat()).unwrap();
    }

    fn no_live(_: &Path) -> Option<Vec<ActivityMinute>> {
        None
    }

    fn sync_utc(store: &Store, source: &Source) -> SyncReport {
        sync_in(store, source, &no_live, Pace::Full, &mut || {}, &Utc).unwrap()
    }

    #[test]
    fn keeps_the_days_of_the_transcripts_even_once_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let a = projects.join("-w-a/aaaa-1.jsonl");
        write(
            &a,
            &[
                prompt("2026-12-06T23:50:00Z", "/w/a", "claude-vscode"),
                answer("m1", "2026-12-06T23:51:00Z", 90, "/w/a", false),
                answer("m2", "2026-12-07T09:00:00Z", 190, "/w/a", false),
            ],
        );
        write(
            &projects.join("-w-a/aaaa-1/subagents/agent-x.jsonl"),
            &[answer("x1", "2026-12-07T09:01:00Z", 40, "/w/a", true)],
        );
        let b = projects.join("-w-b/bbbb-2.jsonl");
        write(
            &b,
            &[
                prompt("2026-12-07T10:00:00Z", "/w/b", "cli"),
                answer("m3", "2026-12-07T10:00:30Z", 1, "/w/b", false),
            ],
        );
        // A script and a session in an ignored folder: left out, read once.
        write(
            &projects.join("-w-a/cccc-3.jsonl"),
            &[
                prompt("2026-12-07T11:00:00Z", "/w/a", "sdk-cli"),
                answer("m4", "2026-12-07T11:00:10Z", 5_000, "/w/a", false),
            ],
        );
        let tmp = dir.path().join("tmp");
        write(
            &projects.join("-tmp/dddd-4.jsonl"),
            &[
                prompt("2026-12-07T12:00:00Z", &tmp.to_string_lossy(), "cli"),
                answer("m5", "2026-12-07T12:00:10Z", 5_000, "/x", false),
            ],
        );
        // Not a transcript.
        write(&projects.join("-w-a/notes.txt"), &["hello".to_string()]);

        let store = Store::open_in_memory().unwrap();
        let source = Source::new(projects.clone(), std::slice::from_ref(&tmp));
        let report = sync_utc(&store, &source);
        assert_eq!((report.listed, report.read), (4, 4));
        assert!(report.changed);
        assert!(report.bytes > 0);

        let all = |store: &Store| {
            store
                .day_usage_between(
                    NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                    NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
                )
                .unwrap()
        };
        let rows = all(&store);
        let summary: Vec<(String, String, u64, u32)> = rows
            .iter()
            .map(|r| (r.day.to_string(), r.session_id.clone(), r.tokens, r.answers))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("2026-12-06".to_string(), "aaaa-1".to_string(), 100, 1),
                ("2026-12-07".to_string(), "aaaa-1".to_string(), 200 + 50, 2),
                ("2026-12-07".to_string(), "bbbb-2".to_string(), 11, 1),
            ]
        );
        assert_eq!(rows[1].cwd, "/w/a");
        assert_eq!(rows[1].minutes.count(), 2, "9:00 and the subagent's 9:01");
        // The tokens hour by hour, the subagent's with them.
        assert_eq!(rows[0].hours.unwrap().get(23), 100);
        assert_eq!(rows[1].hours.unwrap().get(9), 250);
        assert_eq!(rows[2].hours.unwrap().get(10), 11);
        assert_eq!(
            store
                .usage_tokens_between(
                    NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
                    NaiveDate::from_ymd_opt(2026, 12, 8).unwrap()
                )
                .unwrap(),
            261
        );
        assert_eq!(
            store.first_usage_day().unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 6)
        );

        // Nothing changed: nothing read.
        let again = sync_utc(&store, &source);
        assert_eq!((again.listed, again.read, again.changed), (4, 0, false));

        // The session goes on: only it is read again.
        let mut more = std::fs::read_to_string(&b).unwrap();
        more.push_str(&answer("m6", "2026-12-08T08:00:00Z", 9, "/w/b", false));
        std::fs::write(&b, more).unwrap();
        let grown = sync_utc(&store, &source);
        assert_eq!((grown.read, grown.changed), (1, true));
        assert_eq!(all(&store).len(), 4);

        // Claude Code's cleanup deletes a transcript: its days stay.
        std::fs::remove_file(&a).unwrap();
        std::fs::remove_dir_all(projects.join("-w-a/aaaa-1")).unwrap();
        let cleaned = sync_utc(&store, &source);
        assert_eq!(
            (cleaned.listed, cleaned.read, cleaned.changed),
            (3, 0, false)
        );
        let rows = all(&store);
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().any(|r| r.session_id == "aaaa-1"));
    }

    #[test]
    fn after_migration_14_the_next_sync_gives_the_days_their_hours() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        write(
            &projects.join("-w-a/aaaa-1.jsonl"),
            &[
                prompt("2026-12-07T09:00:00Z", "/w/a", "cli"),
                answer("m1", "2026-12-07T09:00:30Z", 90, "/w/a", false),
                answer("m2", "2026-12-07T14:10:00Z", 40, "/w/a", false),
            ],
        );
        // A base of migration 13: this transcript's day as it read then, its signature (so
        // that it would not be read again), and a session whose transcript is gone.
        let path = dir.path().join("mirador.db");
        let old = crate::store::base_at_version(&path, 13);
        let mut bits = DayMinutes::default();
        bits.set(9 * 60);
        bits.set(14 * 60 + 10);
        for (day, session, tokens) in [("2026-12-07", "aaaa-1", 150), ("2026-11-02", "gone", 70)] {
            old.execute(
                "INSERT INTO day_usage (day, session_id, cwd, tokens, cost, unpriced, answers,
                    minutes) VALUES (?1, ?2, '/w/a', ?3, 0.0, 0, 2, ?4)",
                rusqlite::params![day, session, tokens, bits.as_bytes()],
            )
            .unwrap();
        }
        let listed = list(&projects);
        assert_eq!(listed.len(), 1);
        old.execute(
            "INSERT INTO usage_files (path, size, modified) VALUES (?1, ?2, ?3)",
            rusqlite::params![
                path_key(&listed[0].path),
                listed[0].signature.size as i64,
                listed[0].signature.modified
            ],
        )
        .unwrap();
        drop(old);

        let store = Store::open(&path).unwrap();
        let source = Source::new(projects, &[]);
        let report = sync_utc(&store, &source);
        assert_eq!((report.listed, report.read, report.changed), (1, 1, true));
        let read = store.session_days("aaaa-1").unwrap();
        assert_eq!(read.len(), 1);
        assert_eq!(read[0].tokens, 150);
        let hours = read[0].hours.unwrap();
        assert_eq!((hours.get(9), hours.get(14)), (100, 50));
        // The session gone keeps its day, without hours.
        let gone = store.session_days("gone").unwrap();
        assert_eq!((gone[0].tokens, gone[0].hours), (70, None));
        // Once is enough.
        assert_eq!(sync_utc(&store, &source).read, 0);
    }

    #[test]
    fn new_prices_reach_the_sessions_already_over() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let session = |name: &str, model: &str| {
            let line = answer("m1", "2026-12-07T09:00:30Z", 90, "/w/a", false);
            write(
                &projects.join(format!("-w-a/{name}.jsonl")),
                &[
                    prompt("2026-12-07T09:00:00Z", "/w/a", "cli"),
                    line.replace("claude-opus-5-5", model),
                ],
            );
        };
        session("aaaa-1", "claude-opus-5-5");
        session("bbbb-2", "claude-opus-5-5");
        session("cccc-3", "claude-of-tomorrow");
        let store = Store::open_in_memory().unwrap();
        let source = Source::new(projects, &[]);
        assert_eq!(sync_utc(&store, &source).read, 3);
        let priced = store.session_days("aaaa-1").unwrap();
        assert!(!priced[0].unpriced && priced[0].cost > 0.0);
        // A model without a price is not read again and again.
        assert_eq!(sync_utc(&store, &source).read, 0);

        // As a Mirador that did not know its model kept the first one.
        store
            .connection()
            .execute(
                "UPDATE day_usage SET cost = 0.0, unpriced = 1 WHERE session_id = 'aaaa-1'",
                [],
            )
            .unwrap();
        assert_eq!(sync_utc(&store, &source).read, 0, "same prices: as kept");
        store.set_setting(PRICES_KEY, "1er décembre 2026").unwrap();
        let report = sync_utc(&store, &source);
        assert_eq!((report.read, report.changed), (2, true), "not bbbb-2");
        assert_eq!(store.session_days("aaaa-1").unwrap(), priced);
        assert!(store.session_days("cccc-3").unwrap()[0].unpriced);
        assert_eq!(sync_utc(&store, &source).read, 0, "once is enough");
    }

    #[test]
    fn the_live_meter_spares_a_reading() {
        let dir = tempfile::tempdir().unwrap();
        let projects = dir.path().join("projects");
        let a = projects.join("-w-a/aaaa-1.jsonl");
        write(
            &a,
            &[
                prompt("2026-12-07T09:00:00Z", "/w/a", "claude-vscode"),
                answer("m1", "2026-12-07T09:00:10Z", 90, "/w/a", false),
            ],
        );
        let store = Store::open_in_memory().unwrap();
        let source = Source::new(projects, &[]);
        let at = MIDNIGHT + 9 * 3600 * 1000;
        let live = move |_: &Path| Some(vec![minute(at, 1_234)]);
        let report = sync_in(&store, &source, &live, Pace::Full, &mut || {}, &Utc).unwrap();
        assert_eq!((report.read, report.bytes), (1, 0));
        assert_eq!(
            store
                .usage_tokens_between(
                    NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
                    NaiveDate::from_ymd_opt(2026, 12, 8).unwrap()
                )
                .unwrap(),
            1_234
        );
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// The backfill of this machine's transcripts into a temporary base, timed (reads
    /// `~/.claude/projects`, writes nothing of Mirador's):
    /// `cargo test --release -p mirador-core -- --ignored --nocapture live_history_backfill`.
    #[test]
    #[ignore]
    fn live_history_backfill() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("recap.db")).unwrap();
        let config = crate::detect::DetectConfig::for_current_user(Vec::new());
        let source = Source::new(config.claude_home.join("projects"), &config.ignored);
        let no_live = |_: &Path| -> Option<Vec<ActivityMinute>> { None };
        let start = Instant::now();
        let report = sync(&store, &source, &no_live, Pace::Full, &mut || {}).unwrap();
        let first = start.elapsed();
        let start = Instant::now();
        let again = sync(&store, &source, &no_live, Pace::Full, &mut || {}).unwrap();
        let second = start.elapsed();
        let rows = store
            .day_usage_between(
                NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
                NaiveDate::from_ymd_opt(2100, 1, 1).unwrap(),
            )
            .unwrap();
        // What migration 14 costs: the days kept without hours, every transcript read again
        // and merged with them.
        rusqlite::Connection::open(dir.path().join("recap.db"))
            .unwrap()
            .execute_batch("UPDATE day_usage SET hour_tokens = NULL; DELETE FROM usage_files;")
            .unwrap();
        let start = Instant::now();
        let reread = sync(&store, &source, &no_live, Pace::Full, &mut || {}).unwrap();
        let third = start.elapsed();
        let without_hours = store
            .day_usage_between(
                NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
                NaiveDate::from_ymd_opt(2100, 1, 1).unwrap(),
            )
            .unwrap()
            .iter()
            .filter(|r| r.hours.is_none())
            .count();
        println!(
            "after migration 14: {} read, {} MB in {third:?}, changed {}, {without_hours} rows \
             still without hours",
            reread.read,
            reread.bytes / 1_000_000,
            reread.changed
        );
        let size = std::fs::metadata(dir.path().join("recap.db")).map_or(0, |m| m.len());
        println!(
            "{} transcripts, {} read, {} MB in {first:?}; again: {} read in {second:?}; {} rows, \
             first day {:?}, base {} kB",
            report.listed,
            report.read,
            report.bytes / 1_000_000,
            again.read,
            rows.len(),
            store.first_usage_day().unwrap(),
            size / 1000
        );
        let now = chrono::Local::now().naive_local();
        let today = now.date();
        for kind in [
            super::super::RecapKind::Week,
            super::super::RecapKind::Month,
        ] {
            let period = super::super::Period::of(kind, 0, today);
            let data = super::super::RecapData::read(&store, &period, now, &chrono::Local).unwrap();
            let recap = super::super::recap(&period, &data, now, &chrono::Local, false);
            println!(
                "{}: {} tokens, {}, active {}, {} sessions, {} answers, {} active days",
                recap.label,
                recap.tokens_short,
                recap.cost_short,
                recap.active_label,
                recap.sessions,
                recap.answers,
                recap.active_days
            );
            for day in recap.days.iter().filter(|d| d.tokens > 0) {
                println!("  {} {}", day.label, day.summary);
            }
        }
        for offset in [0, -1] {
            let period = super::super::Period::of(super::super::RecapKind::Day, offset, today);
            let data = super::super::RecapData::read(&store, &period, now, &chrono::Local).unwrap();
            let recap = super::super::recap(&period, &data, now, &chrono::Local, false);
            let figures: Vec<String> = recap
                .figures
                .iter()
                .map(|f| {
                    format!(
                        "{} {} ({})",
                        f.label,
                        f.value,
                        f.detail.as_deref().unwrap_or("")
                    )
                })
                .collect();
            println!(
                "{}: {}; hour tokens {}",
                recap.label,
                figures.join(", "),
                recap.has_hour_tokens
            );
            for hour in recap
                .hours
                .iter()
                .filter(|h| h.tokens > 0 || h.active_minutes > 0)
            {
                println!("  {}", hour.summary);
            }
            for line in &recap.timeline {
                let segments: Vec<&str> = line.segments.iter().map(|s| s.label.as_str()).collect();
                println!(
                    "  {} {} {}: {}",
                    line.label,
                    line.active_label,
                    line.tokens_short,
                    segments.join(", ")
                );
            }
        }
    }
}
