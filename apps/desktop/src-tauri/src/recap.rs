//! « Activité » for the web interface: a week or a month of work, the ones before, and the plan's
//! quotas. The core keeps the history, counts and words everything (`mirador_ffi::RecapView`);
//! this module only lays it out for TypeScript, with the Mac's names in camelCase.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use serde::{Deserialize, Serialize};
use tauri::State;

/// A week (Monday to Sunday, local time) or a calendar month: `"week"`, `"month"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecapKind {
    Week,
    Month,
}

impl From<RecapKind> for ffi::RecapKind {
    fn from(kind: RecapKind) -> Self {
        match kind {
            RecapKind::Week => Self::Week,
            RecapKind::Month => Self::Month,
        }
    }
}

impl From<ffi::RecapKind> for RecapKind {
    fn from(kind: ffi::RecapKind) -> Self {
        match kind {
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

/// « Activité » for one week or month (the Mac's `RecapView`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapView {
    pub kind: RecapKind,
    pub offset: i32,
    pub title: String,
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

/// « Activité » for the week or month `offset` steps back (0: the current one). Reads Mirador's
/// base only.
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
        let json = serde_json::to_value(view(recap)).unwrap();
        assert_eq!(json["kind"], "week");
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
    }
}
