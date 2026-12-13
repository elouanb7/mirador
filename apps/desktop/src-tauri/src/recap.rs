//! « Activité » for the web interface: a day, a week or a month of work, the ones before, and the
//! plan's quotas. The core keeps the history, counts and words everything (`mirador_ffi::RecapView`);
//! this module only lays it out for TypeScript, with the Mac's names in camelCase.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use serde::{Deserialize, Serialize};
use tauri::State;

/// A local day, a week (Monday to Sunday, local time) or a calendar month: `"day"`, `"week"`,
/// `"month"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecapKind {
    Day,
    Week,
    Month,
}

impl From<RecapKind> for ffi::RecapKind {
    fn from(kind: RecapKind) -> Self {
        match kind {
            RecapKind::Day => Self::Day,
            RecapKind::Week => Self::Week,
            RecapKind::Month => Self::Month,
        }
    }
}

impl From<ffi::RecapKind> for RecapKind {
    fn from(kind: ffi::RecapKind) -> Self {
        match kind {
            ffi::RecapKind::Day => Self::Day,
            ffi::RecapKind::Week => Self::Week,
            ffi::RecapKind::Month => Self::Month,
        }
    }
}

/// One figure of the head of the page: « Temps actif », « 23 h 40 ».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapFigureView {
    pub label: String,
    pub value: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapComparisonView {
    /// Rounded and signed: 12, −8, 0.
    pub percent: i32,
    pub label: String,
}

/// One day of the period: a bar of the chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapDayView {
    pub date: String,
    pub label: String,
    pub long_label: String,
    pub tokens: u64,
    pub tokens_short: String,
    pub cost: f64,
    pub cost_short: String,
    pub active_minutes: u32,
    pub active_label: String,
    pub sessions: u32,
    pub ratio: f64,
    pub active_ratio: f64,
    pub is_today: bool,
    pub is_future: bool,
    pub summary: String,
}

/// One hour of a day: a bar of « Tokens par heure ».
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapHourView {
    pub hour: u32,
    pub label: String,
    pub tokens: u64,
    pub tokens_short: String,
    pub active_minutes: u32,
    pub active_label: String,
    pub ratio: f64,
    pub active_ratio: f64,
    pub is_now: bool,
    pub is_future: bool,
    pub summary: String,
}

/// A stretch of a day at work, in local minutes of the day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapSegmentView {
    pub start_minute: u32,
    pub end_minute: u32,
    pub label: String,
}

/// A line of « Fil de la journée ».
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapTimelineRowView {
    pub id: String,
    pub label: String,
    pub workspace_id: Option<i64>,
    pub segments: Vec<RecapSegmentView>,
    pub tokens: u64,
    pub tokens_short: String,
    pub active_minutes: u32,
    pub active_label: String,
}

/// A line of « Tokens par workspace ».
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapWorkspaceView {
    pub id: String,
    pub label: String,
    pub workspace_id: Option<i64>,
    pub tokens: u64,
    pub tokens_short: String,
    pub cost: f64,
    pub cost_short: String,
    pub active_minutes: u32,
    pub active_label: String,
    pub sessions: u32,
    pub share: f64,
}

/// A window of the plan: 5 hours, or a week.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapQuotaWindowView {
    pub start: i64,
    pub end: i64,
    pub peak: f64,
    pub percent_label: String,
    pub label: String,
    pub reached_limit: bool,
}

/// « Forfait Claude ».
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapQuotaView {
    pub title: String,
    pub five_hour_title: String,
    pub weekly_title: String,
    pub windows_used: u32,
    pub average_peak: Option<f64>,
    pub highest_peak: Option<f64>,
    pub limit_reached: u32,
    pub windows_label: Option<String>,
    pub peaks_label: Option<String>,
    pub limit_label: Option<String>,
    pub windows: Vec<RecapQuotaWindowView>,
    pub weeks: Vec<RecapQuotaWindowView>,
    pub empty_label: Option<String>,
    pub since_label: Option<String>,
    pub note: String,
}

/// « Activité » for one day, week or month (the Mac's `RecapView`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapView {
    pub kind: RecapKind,
    pub offset: i32,
    pub title: String,
    pub day_label: String,
    pub week_label: String,
    pub month_label: String,
    pub label: String,
    pub first_day: String,
    pub last_day: String,
    pub has_previous: bool,
    pub has_next: bool,
    pub previous_label: String,
    pub next_label: String,
    pub tokens: u64,
    pub tokens_short: String,
    pub cost: f64,
    pub cost_short: String,
    pub cost_note: String,
    pub active_minutes: u32,
    pub active_label: String,
    pub sessions: u32,
    pub answers: u64,
    pub active_days: u32,
    pub elapsed_days: u32,
    pub day_count: u32,
    pub figures: Vec<RecapFigureView>,
    pub comparison: Option<RecapComparisonView>,
    pub days_title: String,
    pub days: Vec<RecapDayView>,
    pub hours_title: String,
    pub hours: Vec<RecapHourView>,
    pub has_hour_tokens: bool,
    pub timeline_title: String,
    pub timeline: Vec<RecapTimelineRowView>,
    pub now_minute: Option<u32>,
    pub workspaces_title: String,
    pub workspaces: Vec<RecapWorkspaceView>,
    pub quota: RecapQuotaView,
    pub history_note: Option<String>,
    pub empty_label: Option<String>,
    pub syncing: bool,
}

pub fn view(recap: ffi::RecapView) -> RecapView {
    RecapView {
        kind: recap.kind.into(),
        offset: recap.offset,
        title: recap.title,
        day_label: recap.day_label,
        week_label: recap.week_label,
        month_label: recap.month_label,
        label: recap.label,
        first_day: recap.first_day,
        last_day: recap.last_day,
        has_previous: recap.has_previous,
        has_next: recap.has_next,
        previous_label: recap.previous_label,
        next_label: recap.next_label,
        tokens: recap.tokens,
        tokens_short: recap.tokens_short,
        cost: recap.cost,
        cost_short: recap.cost_short,
        cost_note: recap.cost_note,
        active_minutes: recap.active_minutes,
        active_label: recap.active_label,
        sessions: recap.sessions,
        answers: recap.answers,
        active_days: recap.active_days,
        elapsed_days: recap.elapsed_days,
        day_count: recap.day_count,
        figures: recap
            .figures
            .into_iter()
            .map(|f| RecapFigureView {
                label: f.label,
                value: f.value,
                detail: f.detail,
            })
            .collect(),
        comparison: recap.comparison.map(|c| RecapComparisonView {
            percent: c.percent,
            label: c.label,
        }),
        days_title: recap.days_title,
        days: recap.days.into_iter().map(day_view).collect(),
        hours_title: recap.hours_title,
        hours: recap.hours.into_iter().map(hour_view).collect(),
        has_hour_tokens: recap.has_hour_tokens,
        timeline_title: recap.timeline_title,
        timeline: recap.timeline.into_iter().map(timeline_view).collect(),
        now_minute: recap.now_minute,
        workspaces_title: recap.workspaces_title,
        workspaces: recap.workspaces.into_iter().map(workspace_view).collect(),
        quota: quota_view(recap.quota),
        history_note: recap.history_note,
        empty_label: recap.empty_label,
        syncing: recap.syncing,
    }
}

fn day_view(day: ffi::RecapDayView) -> RecapDayView {
    RecapDayView {
        date: day.date,
        label: day.label,
        long_label: day.long_label,
        tokens: day.tokens,
        tokens_short: day.tokens_short,
        cost: day.cost,
        cost_short: day.cost_short,
        active_minutes: day.active_minutes,
        active_label: day.active_label,
        sessions: day.sessions,
        ratio: day.ratio,
        active_ratio: day.active_ratio,
        is_today: day.is_today,
        is_future: day.is_future,
        summary: day.summary,
    }
}

fn hour_view(hour: ffi::RecapHourView) -> RecapHourView {
    RecapHourView {
        hour: hour.hour,
        label: hour.label,
        tokens: hour.tokens,
        tokens_short: hour.tokens_short,
        active_minutes: hour.active_minutes,
        active_label: hour.active_label,
        ratio: hour.ratio,
        active_ratio: hour.active_ratio,
        is_now: hour.is_now,
        is_future: hour.is_future,
        summary: hour.summary,
    }
}

fn timeline_view(line: ffi::RecapTimelineRowView) -> RecapTimelineRowView {
    RecapTimelineRowView {
        id: line.id,
        label: line.label,
        workspace_id: line.workspace_id,
        segments: line
            .segments
            .into_iter()
            .map(|segment| RecapSegmentView {
                start_minute: segment.start_minute,
                end_minute: segment.end_minute,
                label: segment.label,
            })
            .collect(),
        tokens: line.tokens,
        tokens_short: line.tokens_short,
        active_minutes: line.active_minutes,
        active_label: line.active_label,
    }
}

fn workspace_view(line: ffi::RecapWorkspaceView) -> RecapWorkspaceView {
    RecapWorkspaceView {
        id: line.id,
        label: line.label,
        workspace_id: line.workspace_id,
        tokens: line.tokens,
        tokens_short: line.tokens_short,
        cost: line.cost,
        cost_short: line.cost_short,
        active_minutes: line.active_minutes,
        active_label: line.active_label,
        sessions: line.sessions,
        share: line.share,
    }
}

fn window_view(window: ffi::RecapQuotaWindowView) -> RecapQuotaWindowView {
    RecapQuotaWindowView {
        start: window.start,
        end: window.end,
        peak: window.peak,
        percent_label: window.percent_label,
        label: window.label,
        reached_limit: window.reached_limit,
    }
}

fn quota_view(quota: ffi::RecapQuotaView) -> RecapQuotaView {
    RecapQuotaView {
        title: quota.title,
        five_hour_title: quota.five_hour_title,
        weekly_title: quota.weekly_title,
        windows_used: quota.windows_used,
        average_peak: quota.average_peak,
        highest_peak: quota.highest_peak,
        limit_reached: quota.limit_reached,
        windows_label: quota.windows_label,
        peaks_label: quota.peaks_label,
        limit_label: quota.limit_label,
        windows: quota.windows.into_iter().map(window_view).collect(),
        weeks: quota.weeks.into_iter().map(window_view).collect(),
        empty_label: quota.empty_label,
        since_label: quota.since_label,
        note: quota.note,
    }
}

/// « Activité » for the day, week or month `offset` steps back (0: the current one). Reads
/// Mirador's base only.
#[tauri::command]
pub async fn recap(
    mirador: State<'_, Mirador>,
    kind: RecapKind,
    offset: i32,
) -> CommandResult<RecapView> {
    off_main(&mirador, move |core| {
        core.recap(kind.into(), offset).map(view)
    })
    .await
}

/// Reads the conversations that changed into the history, in the background: the page asks when
/// it opens. The usual refresh follows when the history grew.
#[tauri::command]
pub async fn refresh_recap(mirador: State<'_, Mirador>) -> CommandResult<()> {
    off_main(&mirador, |core| {
        core.refresh_recap();
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(label: &str) -> ffi::RecapQuotaWindowView {
        ffi::RecapQuotaWindowView {
            start: 1,
            end: 2,
            peak: 100.0,
            percent_label: "100 %".into(),
            label: label.into(),
            reached_limit: true,
        }
    }

    #[test]
    fn lays_the_recap_out_for_typescript() {
        let recap = ffi::RecapView {
            kind: ffi::RecapKind::Week,
            offset: -1,
            title: "Activité".into(),
            day_label: "Jour".into(),
            week_label: "Semaine".into(),
            month_label: "Mois".into(),
            label: "Semaine du 30 novembre au 6 décembre".into(),
            first_day: "2026-11-30".into(),
            last_day: "2026-12-06".into(),
            has_previous: true,
            has_next: true,
            previous_label: "Semaine précédente".into(),
            next_label: "Semaine suivante".into(),
            tokens: 51_200_000,
            tokens_short: "51\u{a0}M".into(),
            cost: 84.7,
            cost_short: "≈ 84,70\u{a0}$".into(),
            cost_note: String::new(),
            active_minutes: 1420,
            active_label: "23 h 40".into(),
            sessions: 12,
            answers: 1240,
            active_days: 5,
            elapsed_days: 7,
            day_count: 7,
            figures: vec![ffi::RecapFigureView {
                label: "Tokens".into(),
                value: "51\u{a0}M".into(),
                detail: None,
            }],
            comparison: Some(ffi::RecapComparisonView {
                percent: 12,
                label: "+12 % par rapport à la semaine précédente".into(),
            }),
            days_title: "Tokens par jour".into(),
            days: vec![ffi::RecapDayView {
                date: "2026-11-30".into(),
                label: "lun. 30".into(),
                long_label: "lundi 30 novembre".into(),
                tokens: 1,
                tokens_short: "1".into(),
                cost: 0.0,
                cost_short: "≈ 0,00\u{a0}$".into(),
                active_minutes: 1,
                active_label: "1 min".into(),
                sessions: 1,
                ratio: 1.0,
                active_ratio: 1.0,
                is_today: false,
                is_future: false,
                summary: String::new(),
            }],
            hours_title: "Tokens par heure".into(),
            hours: Vec::new(),
            has_hour_tokens: false,
            timeline_title: "Fil de la journée".into(),
            timeline: Vec::new(),
            now_minute: None,
            workspaces_title: "Tokens par workspace".into(),
            workspaces: vec![ffi::RecapWorkspaceView {
                id: "unsorted".into(),
                label: "Non classé".into(),
                workspace_id: None,
                tokens: 1,
                tokens_short: "1".into(),
                cost: 0.0,
                cost_short: String::new(),
                active_minutes: 1,
                active_label: "1 min".into(),
                sessions: 1,
                share: 1.0,
            }],
            quota: ffi::RecapQuotaView {
                title: "Forfait Claude".into(),
                five_hour_title: String::new(),
                weekly_title: String::new(),
                windows_used: 1,
                average_peak: Some(100.0),
                highest_peak: Some(100.0),
                limit_reached: 1,
                windows_label: None,
                peaks_label: None,
                limit_label: None,
                windows: vec![window("lun. 30 · 09:00–14:00")],
                weeks: vec![window("Semaine du 1er déc.")],
                empty_label: None,
                since_label: None,
                note: String::new(),
            },
            history_note: None,
            empty_label: None,
            syncing: true,
        };
        let json = serde_json::to_value(view(recap.clone())).unwrap();
        assert_eq!(json["kind"], "week");
        assert_eq!(json["dayLabel"], "Jour");
        assert_eq!(json["hours"], serde_json::json!([]));
        assert_eq!(json["nowMinute"], serde_json::Value::Null);
        assert_eq!(json["hasPrevious"], true);
        assert_eq!(json["activeLabel"], "23 h 40");
        assert_eq!(json["comparison"]["percent"], 12);
        assert_eq!(json["days"][0]["longLabel"], "lundi 30 novembre");
        assert_eq!(json["days"][0]["isFuture"], false);
        assert_eq!(
            json["workspaces"][0]["workspaceId"],
            serde_json::Value::Null
        );
        assert_eq!(json["quota"]["windows"][0]["reachedLimit"], true);
        assert_eq!(json["quota"]["weeks"][0]["percentLabel"], "100 %");
        assert_eq!(json["historyNote"], serde_json::Value::Null);
        assert_eq!(json["syncing"], true);
        let kind: RecapKind = serde_json::from_str("\"month\"").unwrap();
        assert_eq!(kind, RecapKind::Month);

        // A day: its hours and its thread.
        let day = ffi::RecapView {
            kind: ffi::RecapKind::Day,
            offset: 0,
            label: "Aujourd’hui".into(),
            days: Vec::new(),
            hours: vec![ffi::RecapHourView {
                hour: 9,
                label: "9 h".into(),
                tokens: 1_200_000,
                tokens_short: "1,2\u{a0}M".into(),
                active_minutes: 42,
                active_label: "42 min".into(),
                ratio: 1.0,
                active_ratio: 1.0,
                is_now: true,
                is_future: false,
                summary: "9 h – 10 h : 1,2\u{a0}M tokens · actif 42 min".into(),
            }],
            has_hour_tokens: true,
            timeline: vec![ffi::RecapTimelineRowView {
                id: "workspace-1".into(),
                label: "MIRADOR".into(),
                workspace_id: Some(1),
                segments: vec![ffi::RecapSegmentView {
                    start_minute: 540,
                    end_minute: 620,
                    label: "09:00 – 10:20".into(),
                }],
                tokens: 1_200_000,
                tokens_short: "1,2\u{a0}M".into(),
                active_minutes: 42,
                active_label: "42 min".into(),
            }],
            now_minute: Some(560),
            ..recap
        };
        let json = serde_json::to_value(view(day)).unwrap();
        assert_eq!(json["kind"], "day");
        assert_eq!(json["hasHourTokens"], true);
        assert_eq!(json["nowMinute"], 560);
        assert_eq!(json["hours"][0]["isNow"], true);
        assert_eq!(json["hours"][0]["activeRatio"], 1.0);
        assert_eq!(json["timeline"][0]["workspaceId"], 1);
        assert_eq!(json["timeline"][0]["segments"][0]["startMinute"], 540);
        assert_eq!(json["timeline"][0]["segments"][0]["endMinute"], 620);
        assert_eq!(json["timelineTitle"], "Fil de la journée");
        let kind: RecapKind = serde_json::from_str("\"day\"").unwrap();
        assert_eq!(kind, RecapKind::Day);
    }
}
