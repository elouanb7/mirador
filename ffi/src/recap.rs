//! « Activité », a week or a month of work, as Swift and the Tauri shell see it. The history,
//! the figures and every word are in `mirador_core::recap`; this file only crosses the bridge.

use super::{CoreError, MiradorCore, failed};
use mirador_core::recap::{
    self, Recap, RecapDay, RecapFigure, RecapQuota, RecapQuotaWindow, RecapWorkspace,
};

/// A week (Monday to Sunday, local time) or a calendar month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RecapKind {
    Week,
    Month,
}

impl From<RecapKind> for recap::RecapKind {
    fn from(kind: RecapKind) -> Self {
        match kind {
            RecapKind::Week => Self::Week,
            RecapKind::Month => Self::Month,
        }
    }
}

impl From<recap::RecapKind> for RecapKind {
    fn from(kind: recap::RecapKind) -> Self {
        match kind {
            recap::RecapKind::Week => Self::Week,
            recap::RecapKind::Month => Self::Month,
        }
    }
}

/// One figure of the head of the page: « Temps actif », « 23 h 40 ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RecapFigureView {
    /// « Tokens », « Équivalent API », « Temps actif », « Sessions », « Jours actifs ».
    pub label: String,
    /// « 51,2 M », « ≈ 84,70 $ », « 23 h 40 », « 12 », « 5 ».
    pub value: String,
    /// Under the value: « +12 % par rapport à la semaine précédente » (tokens), « 1 240
    /// réponses » (sessions), « sur 7 » (active days); `None` for the others.
    pub detail: Option<String>,
}

/// The tokens against the period before, over as many days as have passed of this one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RecapComparisonView {
    /// Rounded and signed: 12, −8, 0 (for an arrow up or down).
    pub percent: i32,
    /// « +12 % par rapport à la semaine précédente », « Autant que le mois précédent ».
    pub label: String,
}

/// One day of the period: a bar of the chart.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecapDayView {
    /// `2026-12-07`: stable, for the chart's identity.
    pub date: String,
    /// Under the bar: « lun. 7 » in a week, « 7 » in a month.
    pub label: String,
    /// « lundi 7 décembre » (help, screen reader).
    pub long_label: String,
    pub tokens: u64,
    /// « 4,2 M ».
    pub tokens_short: String,
    /// Dollars, API equivalent.
    pub cost: f64,
    /// « ≈ 7,40 $ ».
    pub cost_short: String,
    /// Minutes Claude was at work that day, every session together.
    pub active_minutes: u32,
    /// « 2 h 10 ».
    pub active_label: String,
    pub sessions: u32,
    /// Its tokens against the period's busiest day, 0 to 1: the bar's height.
    pub ratio: f64,
    /// Its active time against the period's most active day, 0 to 1.
    pub active_ratio: f64,
    pub is_today: bool,
    /// A day still to come: shown, empty.
    pub is_future: bool,
    /// « 4,2 M tokens · ≈ 7,40 $ · actif 2 h 10 », « Pas d'activité », « À venir ».
    pub summary: String,
}

/// A line of « Tokens par workspace », most tokens first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecapWorkspaceView {
    /// `workspace-12`, `unsorted` (« Non classé »), `others` (the smallest together, last).
    pub id: String,
    /// « COO·TOURNÉES », « Non classé », « 4 autres ».
    pub label: String,
    /// The workspace, to open its page; `None` for `unsorted` and `others`.
    pub workspace_id: Option<i64>,
    pub tokens: u64,
    /// « 24 M ».
    pub tokens_short: String,
    pub cost: f64,
    /// « ≈ 41,00 $ ».
    pub cost_short: String,
    pub active_minutes: u32,
    /// « 6 h 20 ».
    pub active_label: String,
    pub sessions: u32,
    /// Its tokens over the first line's, 0 to 1: the length of its bar.
    pub share: f64,
}

/// A window of the plan: 5 hours, or a week.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecapQuotaWindowView {
    /// When it started and when it resets, in milliseconds.
    pub start: i64,
    pub end: i64,
    /// The highest use read in it, 0 to 100.
    pub peak: f64,
    /// « 46 % ».
    pub percent_label: String,
    /// « lun. 7 · 09:00–14:00 » (5 hours), « Semaine du 1er déc. » (a week).
    pub label: String,
    /// Its peak reached the limit (99.5 % or more).
    pub reached_limit: bool,
}

/// « Forfait Claude »: how the period used the plan's windows. Known only from the readings
/// Claude Code handed over while it ran: a window without one does not show.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecapQuotaView {
    /// « Forfait Claude ».
    pub title: String,
    /// « Fenêtres de 5 heures ».
    pub five_hour_title: String,
    /// « Quota hebdomadaire ».
    pub weekly_title: String,
    /// 5-hour windows that started in the period.
    pub windows_used: u32,
    /// Their average and highest peaks, 0 to 100; `None` without a window.
    pub average_peak: Option<f64>,
    pub highest_peak: Option<f64>,
    /// 5-hour windows that reached the limit.
    pub limit_reached: u32,
    /// « 14 fenêtres de 5 heures utilisées »; `None` without a window.
    pub windows_label: Option<String>,
    /// « Pic moyen 46 % · plus haut 100 % ».
    pub peaks_label: Option<String>,
    /// « Limite atteinte dans 2 fenêtres », « Limite jamais atteinte ».
    pub limit_label: Option<String>,
    /// The 5-hour windows, oldest first (a strip of peaks).
    pub windows: Vec<RecapQuotaWindowView>,
    /// The weekly windows overlapping the period, oldest first.
    pub weeks: Vec<RecapQuotaWindowView>,
    /// Instead of the 5-hour figures when there is no window: no reading yet, the history
    /// starting later, or no reading in this period.
    pub empty_label: Option<String>,
    /// « Historique des quotas depuis le 9 décembre. » when the readings began within the period.
    pub since_label: Option<String>,
    /// Where these figures come from (a footnote).
    pub note: String,
}

/// « Activité » for one week or month, ready to show.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecapView {
    pub kind: RecapKind,
    /// The offset shown: 0 the current period, −1 the one before… (never positive).
    pub offset: i32,
    /// « Activité ».
    pub title: String,
    /// « Semaine », « Mois »: the page's two choices.
    pub week_label: String,
    pub month_label: String,
    /// « Semaine du 1er au 7 décembre », « Décembre 2026 ».
    pub label: String,
    /// The first and the last day: `2026-12-01`, `2026-12-07`.
    pub first_day: String,
    pub last_day: String,
    /// Something is kept before this period: the « previous » arrow is on.
    pub has_previous: bool,
    /// A later period exists: the « next » arrow is on.
    pub has_next: bool,
    /// « Semaine précédente », « Mois suivant »: the arrows' help.
    pub previous_label: String,
    pub next_label: String,
    pub tokens: u64,
    /// « 51,2 M ».
    pub tokens_short: String,
    /// Dollars, API equivalent of the answers that could be priced.
    pub cost: f64,
    /// « ≈ 84,70 $ », « ≈ 84,70 $ + ? » when a model's prices are unknown.
    pub cost_short: String,
    /// What the API equivalent means (help on the cost).
    pub cost_note: String,
    /// Minutes Claude was at work, every session together (two at once count once).
    pub active_minutes: u32,
    /// « 23 h 40 ».
    pub active_label: String,
    pub sessions: u32,
    /// Claude's answers (API calls).
    pub answers: u64,
    pub active_days: u32,
    /// Days of the period up to today (all of them for a past period).
    pub elapsed_days: u32,
    /// Days of the period: 7, or 28 to 31.
    pub day_count: u32,
    /// The head of the page, in order: tokens, API equivalent, active time, sessions, active
    /// days.
    pub figures: Vec<RecapFigureView>,
    /// `None` when the period before used no token.
    pub comparison: Option<RecapComparisonView>,
    /// « Tokens par jour ».
    pub days_title: String,
    /// Every day of the period, in order, those to come included (`is_future`).
    pub days: Vec<RecapDayView>,
    /// « Tokens par workspace ».
    pub workspaces_title: String,
    /// At most eight lines, the smallest together on the last one.
    pub workspaces: Vec<RecapWorkspaceView>,
    pub quota: RecapQuotaView,
    /// « Historique depuis le 3 novembre : Mirador garde ces chiffres… » (a footnote); `None`
    /// before anything is kept.
    pub history_note: Option<String>,
    /// Instead of the figures and charts when the period has no activity.
    pub empty_label: Option<String>,
    /// Mirador is reading the conversations: the figures may still grow (the listener is told
    /// when it ends).
    pub syncing: bool,
}

#[uniffi::export]
impl MiradorCore {
    /// « Activité » for the week or month `offset` steps back (0: the current one; a positive
    /// offset gives the current one). Reads Mirador's base only: quick enough to call when the
    /// page opens and at each arrow.
    pub fn recap(&self, kind: RecapKind, offset: i32) -> Result<RecapView, CoreError> {
        let recap = self.handle.recap(kind.into(), offset).map_err(failed)?;
        Ok(view(recap))
    }

    /// Reads the conversations that changed into the history, in the background: call it when
    /// the page opens. Returns at once; nothing when a reading runs already. The listener is
    /// told when the history grew (then call `recap` again).
    pub fn refresh_recap(&self) {
        self.handle.refresh_recap();
    }
}

fn view(recap: Recap) -> RecapView {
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
        figures: recap.figures.into_iter().map(figure_view).collect(),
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

fn figure_view(figure: RecapFigure) -> RecapFigureView {
    RecapFigureView {
        label: figure.label,
        value: figure.value,
        detail: figure.detail,
    }
}

fn day_view(day: RecapDay) -> RecapDayView {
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

fn workspace_view(line: RecapWorkspace) -> RecapWorkspaceView {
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

fn window_view(window: RecapQuotaWindow) -> RecapQuotaWindowView {
    RecapQuotaWindowView {
        start: window.start,
        end: window.end,
        peak: window.peak,
        percent_label: window.percent_label,
        label: window.label,
        reached_limit: window.reached_limit,
    }
}

fn quota_view(quota: RecapQuota) -> RecapQuotaView {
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
