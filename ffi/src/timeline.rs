//! « Journée », the day's timeline, as Swift sees it. The work is in
//! `mirador_core::timeline`; this file only crosses the bridge.

use super::{CoreError, MiradorCore, failed};
use mirador_core::timeline::{Day, Row, RowKey, Span};

/// A stretch of time, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct TimelineSpanView {
    pub start: i64,
    pub end: i64,
    /// A segment still going on, a decision still awaited.
    pub live: bool,
}

/// An hour marked on the axis.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TimelineTickView {
    pub at: i64,
    /// « 8 h ».
    pub label: String,
}

/// One row: a workspace (its sessions together, on « Vue d'ensemble ») or a session (on a
/// workspace's page).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TimelineRowView {
    /// Stable between two readings: `workspace-12`, `unsorted`, `one-off`, `session-<id>`.
    pub id: String,
    /// « COO·TOURNÉES », « Non classé », « Ponctuel », or a session's title.
    pub label: String,
    /// The workspace of the row; `None` for « Non classé », « Ponctuel » and a session's row.
    pub workspace_id: Option<i64>,
    /// The session of the row, on a workspace's page.
    pub session_id: Option<String>,
    /// When Claude worked, in order, never overlapping.
    pub segments: Vec<TimelineSpanView>,
    /// When a decision was awaited, in order of arrival.
    pub waits: Vec<TimelineSpanView>,
    /// When a turn ended (« Réponse terminée »), in milliseconds.
    pub finishes: Vec<i64>,
    /// « Actif 2 h 10 · 3 décisions attendues, 2 min en moyenne · 4,2 M tokens · ≈ 7,40 $ ».
    pub summary: String,
    /// The day's tokens.
    pub tokens: u64,
    /// « 24 M ».
    pub tokens_short: String,
    /// « ≈ 41,00 $ ».
    pub cost_short: String,
}

/// A row of « Tokens par workspace », most tokens first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TimelineRankView {
    /// The row's id (`TimelineRowView.id`).
    pub id: String,
    pub label: String,
    pub workspace_id: Option<i64>,
    pub session_id: Option<String>,
    /// « 24 M ».
    pub tokens_short: String,
    /// « ≈ 41,00 $ ».
    pub cost_short: String,
    /// Its tokens over the first row's, from 0 to 1: the length of its bar.
    pub share: f64,
}

/// A day's timeline, ready to draw: the axis, the rows, and their figures in words.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DayTimelineView {
    /// The axis, in milliseconds: its first and last tick.
    pub start: i64,
    pub end: i64,
    /// « 8:00 – 20:00 ».
    pub range_label: String,
    /// Every hour marked, the first and the last included.
    pub ticks: Vec<TimelineTickView>,
    /// Now, when it falls on the axis.
    pub now: Option<i64>,
    /// « 18:20 ».
    pub now_label: String,
    /// What waits first, then what runs, then the earliest; « Non classé » last.
    pub rows: Vec<TimelineRowView>,
    pub ranked: Vec<TimelineRankView>,
    /// « 41,7 M », « ≈ 68,50 $ »: the day's tokens and their API price.
    pub tokens_short: String,
    pub cost_short: String,
    /// « 41,7 M tokens · ≈ 68,50 $ au tarif de l'API »; `None` before the first token.
    pub tokens_label: Option<String>,
    /// « Actif 6 h 45 · 4 décisions attendues, 3 min en moyenne ».
    pub activity_label: String,
}

#[uniffi::export]
impl MiradorCore {
    /// « Journée » of « Vue d'ensemble »: one row per workspace that worked or waited today,
    /// « Non classé » last. Quick: reads no file (call it from a view).
    pub fn day_timeline(&self, now_ms: i64) -> Result<DayTimelineView, CoreError> {
        let day = self.handle.day_timeline(now_ms).map_err(failed)?;
        Ok(day_view(&day))
    }

    /// « Journée » of a workspace's page: one row per session that worked or waited today.
    pub fn workspace_timeline(
        &self,
        workspace_id: i64,
        now_ms: i64,
    ) -> Result<DayTimelineView, CoreError> {
        let day = self
            .handle
            .workspace_timeline(workspace_id, now_ms)
            .map_err(failed)?;
        Ok(day_view(&day))
    }
}

fn day_view(day: &Day) -> DayTimelineView {
    let figures = day.figures();
    DayTimelineView {
        start: day.start,
        end: day.end,
        range_label: day.range_label.clone(),
        ticks: day
            .ticks
            .iter()
            .map(|t| TimelineTickView {
                at: t.at,
                label: t.label.clone(),
            })
            .collect(),
        now: day.now,
        now_label: day.now_label.clone(),
        rows: day.rows.iter().map(row_view).collect(),
        ranked: day
            .ranked()
            .into_iter()
            .map(|rank| TimelineRankView {
                id: rank
                    .key
                    .as_ref()
                    .map_or_else(|| "others".to_string(), RowKey::id),
                workspace_id: rank.key.as_ref().and_then(workspace_of),
                session_id: rank.key.as_ref().and_then(session_of),
                tokens_short: rank.figures.tokens_short(),
                cost_short: rank.figures.cost_short(),
                label: rank.label,
                share: rank.share,
            })
            .collect(),
        tokens_short: figures.tokens_short(),
        cost_short: figures.cost_short(),
        tokens_label: day.tokens_label(),
        activity_label: day.activity_label(),
    }
}

fn row_view(row: &Row) -> TimelineRowView {
    let spans = |spans: &[Span]| {
        spans
            .iter()
            .map(|s| TimelineSpanView {
                start: s.start,
                end: s.end,
                live: s.live,
            })
            .collect()
    };
    TimelineRowView {
        id: row.key.id(),
        label: row.label.clone(),
        workspace_id: workspace_of(&row.key),
        session_id: session_of(&row.key),
        segments: spans(&row.segments),
        waits: spans(&row.waits),
        finishes: row.finishes.clone(),
        summary: row.summary(),
        tokens: row.figures.tokens,
        tokens_short: row.figures.tokens_short(),
        cost_short: row.figures.cost_short(),
    }
}

fn workspace_of(key: &RowKey) -> Option<i64> {
    match key {
        RowKey::Workspace(id) => Some(*id),
        _ => None,
    }
}

fn session_of(key: &RowKey) -> Option<String> {
    match key {
        RowKey::Session(id) => Some(id.clone()),
        _ => None,
    }
}
