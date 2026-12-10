// « Activité » (the Mac's ActivityView): a day, a week or a month of Claude Code at a glance, and
// the ones before. The core keeps the history, counts and words everything (core/src/recap,
// src-tauri/src/recap.rs); this page only lays it out: the figures, « Tokens par jour » (a week, a
// month) or « Tokens par heure » and « Fil de la journée » (a day), « Tokens par workspace »,
// « Forfait Claude », then the notes. The toolbar holds the period (MainWindow): « Jour »,
// « Semaine » or « Mois », and the arrows to the ones before.
//
// Reading a period only reads Mirador's base: it is asked again at each arrow and with every new
// state of the core. When the page opens, the conversations that changed are read into the
// history in the background; the core sends a new state when the history grew.
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { api, errorText } from "../api";
import { t, tc } from "../i18n";
import type {
  AppState,
  RecapDayView,
  RecapHourView,
  RecapKind,
  RecapQuotaView,
  RecapQuotaWindowView,
  RecapTimelineRowView,
  RecapView,
  RecapWorkspaceView,
  WorkspaceView,
} from "../types";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Segmented } from "../components/Segmented";
import { Callsign, ControlSection, Panel } from "../components/Tower";
import "../styles/activity.css";

/** The period asked for, and the last one the core read (shown while the next one is read). */
export interface Recap {
  kind: RecapKind;
  offset: number;
  view: RecapView | null;
  /** The core could not read the history: its sentence. */
  error: string | null;
  choose: (kind: RecapKind) => void;
  previous: () => void;
  next: () => void;
}

/**
 * « Activité »'s period and its figures, kept by the main window so the period stays chosen
 * while another page is open. Reads only while the page is `open`.
 */
export function useRecap(open: boolean, state: AppState): Recap {
  const [kind, setKind] = useState<RecapKind>("week");
  const [offset, setOffset] = useState(0);
  const [view, setView] = useState<RecapView | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Counts the syncs asked for: the first read waits for the first one to start. */
  const [synced, setSynced] = useState(0);
  const asked = useRef(0);
  const shown = useRef(0);

  // The page opens: the conversations that changed are read into the history, in the background.
  useEffect(() => {
    if (!open) return undefined;
    let current = true;
    api
      .refreshRecap()
      .catch(() => undefined)
      .finally(() => {
        if (current) setSynced((n) => n + 1);
      });
    return () => {
      current = false;
    };
  }, [open]);

  // The period, read again with every new state (the sync sends one when the history grew, and
  // when it ends). An answer older than the one shown is dropped.
  useEffect(() => {
    if (!open || synced === 0) return;
    const id = ++asked.current;
    api
      .recap(kind, offset)
      .then((next) => {
        if (id < shown.current) return;
        shown.current = id;
        setView(next);
        setError(null);
      })
      .catch((failure) => {
        if (id < shown.current) return;
        shown.current = id;
        setError(errorText(failure));
      });
  }, [open, synced, kind, offset, state]);

  // The arrows act on the period shown only: two quick clicks do not run past the history.
  const showing = view !== null && view.kind === kind && view.offset === offset ? view : null;
  return {
    kind,
    offset,
    view,
    error,
    // Another kind starts again from the current period.
    choose: (next) => {
      if (next === kind) return;
      setKind(next);
      setOffset(0);
    },
    previous: () => {
      if (showing?.hasPrevious) setOffset(offset - 1);
    },
    next: () => {
      if (showing?.hasNext) setOffset(Math.min(0, offset + 1));
    },
  };
}

/** The toolbar's controls: « Jour | Semaine | Mois », then the arrows to the period before and after. */
export function RecapControls(props: { recap: Recap }) {
  const { recap } = props;
  const view = recap.view;
  if (!view) return null;
  return (
    <div className="mi-recap-controls">
      <Segmented
        label={t("Période")}
        value={recap.kind}
        options={[
          { value: "day", label: view.dayLabel },
          { value: "week", label: view.weekLabel },
          { value: "month", label: view.monthLabel },
        ]}
        onChange={recap.choose}
      />
      <div className="mi-recap-arrows" role="group" aria-label={view.label}>
        <Button
          variant="secondary"
          className="mi-btn--icon"
          title={view.previousLabel}
          ariaLabel={view.previousLabel}
          disabled={!view.hasPrevious}
          onClick={recap.previous}
        >
          <Icon name="back" size={16} w={1.5} />
        </Button>
        <Button
          variant="secondary"
          className="mi-btn--icon"
          title={view.nextLabel}
          ariaLabel={view.nextLabel}
          disabled={!view.hasNext}
          onClick={recap.next}
        >
          <Icon name="chevron" size={16} w={1.5} />
        </Button>
      </div>
    </div>
  );
}

export function ActivityPage(props: {
  recap: Recap;
  /** The workspaces shown in the sidebar: a line of one of them opens its page. */
  workspaces: WorkspaceView[];
  onOpenWorkspace: (id: number) => void;
}) {
  const { view, error } = props.recap;
  if (!view) {
    return <div className="mi-tower">{error ? <div className="mi-calm">{error}</div> : null}</div>;
  }
  // The same words as the core's empty page while the first sync runs: said once.
  const reading = t("Lecture de l'historique des conversations…");
  const syncLine = view.syncing && view.emptyLabel !== reading ? reading : null;
  const quota = view.quota;
  const quotaShown = view.emptyLabel === null || quota.windows.length > 0 || quota.weeks.length > 0;
  const openable = new Set(props.workspaces.map((w) => w.id));

  return (
    <div className="mi-tower mi-recap">
      {view.emptyLabel !== null ? (
        <div className="mi-recap-empty">
          <Period label={view.label} />
          <div className="mi-calm">{view.emptyLabel}</div>
          {syncLine ? (
            <div className="mi-recap-quiet" role="status">
              {syncLine}
            </div>
          ) : null}
        </div>
      ) : (
        <>
          <section className="mi-tower-section" aria-label={view.label}>
            <Period label={view.label} />
            <Figures view={view} />
          </section>

          {view.kind === "day" ? (
            <>
              <ControlSection
                id="recap-hours"
                title={view.hoursTitle}
                trailing={syncLine ? <span role="status">{syncLine}</span> : null}
              >
                <HoursChart view={view} />
                {view.hasHourTokens ? null : (
                  <p className="mi-recap-note">
                    {t("Ce jour-là ne détaille pas ses tokens heure par heure : les barres montrent le temps actif.")}
                  </p>
                )}
              </ControlSection>

              {view.timeline.length > 0 ? (
                <ControlSection id="recap-timeline" title={view.timelineTitle}>
                  <DayTimeline view={view} openable={openable} onOpen={props.onOpenWorkspace} />
                </ControlSection>
              ) : null}
            </>
          ) : (
            <ControlSection
              id="recap-days"
              title={view.daysTitle}
              trailing={syncLine ? <span role="status">{syncLine}</span> : null}
            >
              <DaysChart view={view} />
            </ControlSection>
          )}

          {view.workspaces.length > 0 ? (
            <ControlSection id="recap-workspaces" title={view.workspacesTitle}>
              <WorkspaceRanking view={view} openable={openable} onOpen={props.onOpenWorkspace} />
            </ControlSection>
          ) : null}
        </>
      )}

      {quotaShown ? <QuotaSection quota={quota} /> : null}

      {view.historyNote ? <p className="mi-recap-note">{view.historyNote}</p> : null}
    </div>
  );
}

/** The period's words at the top of the page, when the toolbar is too narrow to hold them. */
function Period(props: { label: string }) {
  return <h2 className="mi-recap-period">{props.label}</h2>;
}

/**
 * The head of the page: tokens, API equivalent, active time, sessions, active days, each in its
 * box, ruled like the workspace's card. The API equivalent says what it means on hover.
 */
function Figures(props: { view: RecapView }) {
  const { view } = props;
  return (
    <Panel>
      <dl className={cx("mi-recap-figures", view.kind === "day" && "is-day")}>
        {view.figures.map((figure, index) => (
          <div
            key={figure.label}
            className="mi-recap-figure"
            title={index === 1 && view.costNote ? view.costNote : undefined}
          >
            <dt>{figure.label}</dt>
            <dd className="mi-recap-figure-value">{figure.value}</dd>
            {figure.detail ? <dd className="mi-recap-figure-detail">{figure.detail}</dd> : null}
          </div>
        ))}
      </dl>
    </Panel>
  );
}

/**
 * « Tokens par jour »: a bar per day, its height against the period's busiest day, the day under
 * it, on a track of the full height. Today in the accent; the days to come keep their track
 * empty. A week writes each day's tokens over
 * its bar; a month only the busiest day's, and thins its days' numbers when they would touch.
 */
function DaysChart(props: { view: RecapView }) {
  const { view } = props;
  const week = view.kind === "week";
  const todayIndex = view.days.findIndex((day) => day.isToday);
  const peakIndex = view.days.findIndex((day) => !day.isFuture && day.tokens > 0 && day.ratio >= 1);
  return (
    <Panel className="mi-recap-chart-panel">
      <div
        className={cx("mi-recap-chart", week ? "is-week" : "is-month")}
        role="group"
        aria-label={view.daysTitle}
        style={{ "--days": view.days.length } as CSSProperties}
      >
        {view.days.map((day, index) => (
          <DayBar
            key={day.date}
            day={day}
            figureShown={!day.isFuture && day.tokens > 0 && (week || index === peakIndex)}
            className={
              week
                ? undefined
                : cx(
                    (index + 1) % 2 === 1 && "is-odd",
                    (index === 0 || (index + 1) % 5 === 0) && "is-tick",
                    todayIndex >= 0 && Math.abs(index - todayIndex) === 1 && "is-near-today",
                  )
            }
          />
        ))}
      </div>
    </Panel>
  );
}

function DayBar(props: { day: RecapDayView; figureShown: boolean; className?: string }) {
  const { day } = props;
  const empty = !day.isFuture && day.tokens === 0;
  const help = t("{0} : {1}", day.longLabel, day.summary);
  return (
    <div
      className={cx(
        "mi-recap-day",
        day.isToday && "is-today",
        day.isFuture && "is-future",
        empty && "is-empty",
        props.className,
      )}
      role="img"
      aria-label={help}
      title={help}
    >
      <div className="mi-recap-plot" style={{ "--ratio": Math.min(Math.max(day.ratio, 0), 1) } as CSSProperties}>
        <span className="mi-recap-day-track">
          <span className="mi-recap-bar" />
        </span>
        {props.figureShown ? <span className="mi-recap-bar-figure">{day.tokensShort}</span> : null}
      </div>
      <span className="mi-recap-day-label">{day.label}</span>
    </div>
  );
}

/**
 * « Tokens par heure » (a day), drawn like « Tokens par jour »: a bar per hour against the day's
 * busiest, the hour now in the accent, the hours to come an empty track, every third hour named,
 * the busiest hour's figure over its bar. A day that does not tell its hours' tokens draws their
 * active time instead; the note under the chart says so.
 */
function HoursChart(props: { view: RecapView }) {
  const { view } = props;
  const byTokens = view.hasHourTokens;
  const amount = (hour: RecapHourView) => (byTokens ? hour.tokens : hour.activeMinutes);
  const height = (hour: RecapHourView) => (byTokens ? hour.ratio : hour.activeRatio);
  const peakIndex = view.hours.findIndex((hour) => !hour.isFuture && amount(hour) > 0 && height(hour) >= 1);
  return (
    <Panel className="mi-recap-chart-panel">
      <div
        className="mi-recap-chart is-day"
        role="group"
        aria-label={view.hoursTitle}
        style={{ "--days": view.hours.length } as CSSProperties}
      >
        {view.hours.map((hour, index) => (
          <div
            key={hour.hour}
            className={cx(
              "mi-recap-day",
              hour.isNow && "is-today",
              hour.isFuture && "is-future",
              !hour.isFuture && amount(hour) === 0 && "is-empty",
              hour.hour % 3 === 0 && "is-tick",
              hour.hour % 6 === 0 && "is-major",
            )}
            role="img"
            aria-label={hour.summary}
            title={hour.summary}
          >
            <div className="mi-recap-plot" style={{ "--ratio": unit(height(hour)) } as CSSProperties}>
              <span className="mi-recap-day-track">
                <span className="mi-recap-bar" />
              </span>
              {index === peakIndex ? (
                <span className="mi-recap-bar-figure">{byTokens ? hour.tokensShort : hour.activeLabel}</span>
              ) : null}
            </div>
            <span className="mi-recap-day-label">{hour.label}</span>
          </div>
        ))}
      </div>
    </Panel>
  );
}

/** The minutes of a day: the thread runs from 0 h to 24 h. */
const DAY_MINUTES = 1440;
/** The hours named on the thread's axis; the ones between them rule the rows. */
const AXIS_HOURS = [0, 6, 12, 18, 24];

/**
 * « Fil de la journée » (a day): a line per workspace, ruled like « Tokens par workspace »: its
 * callsign, its stretches at work as rounded bars on a 0–24 h thread (the look of the Mac's
 * « Journée »), its active time and its tokens. One hour axis heads the threads; today, a thin
 * line stands at the minute now. A workspace's line opens its page.
 */
function DayTimeline(props: { view: RecapView; openable: Set<number>; onOpen: (id: number) => void }) {
  const { view } = props;
  const [tokens, , active] = view.figures;
  const now = view.nowMinute;
  return (
    <Panel className="mi-table mi-recap-timeline">
      <div className="mi-table-row mi-table-head" aria-hidden="true">
        <span className="mi-cell">
          <span className="mi-ellipsis">{t("Workspace")}</span>
        </span>
        <span className="mi-cell mi-recap-lane">
          <span className="mi-recap-thread">
            {AXIS_HOURS.map((hour) => (
              <span key={hour} className="mi-recap-axis-hour" style={{ "--at": hour / 24 } as CSSProperties}>
                {tc("heure du jour", "{0} h", hour)}
              </span>
            ))}
          </span>
        </span>
        <span className="mi-cell is-num">
          <span className="mi-ellipsis">{active?.label}</span>
        </span>
        <span className="mi-cell is-num is-end">
          <span className="mi-ellipsis">{tokens?.label}</span>
        </span>
      </div>
      {view.timeline.map((row) => {
        const id = row.workspaceId;
        return id !== null && props.openable.has(id) ? (
          <button key={row.id} type="button" className="mi-table-row is-button" onClick={() => props.onOpen(id)}>
            <TimelineCells row={row} />
          </button>
        ) : (
          <div key={row.id} className="mi-table-row">
            <TimelineCells row={row} />
          </div>
        );
      })}
      {/* Under the rows: the hours between the axis's, across every row. */}
      <div className="mi-recap-timeline-layer" aria-hidden="true">
        <span className="mi-recap-thread">
          {AXIS_HOURS.slice(1, -1).map((hour) => (
            <span key={hour} className="mi-recap-hour-rule" style={{ "--at": hour / 24 } as CSSProperties} />
          ))}
        </span>
      </div>
      {/* Over the rows: the minute now, today. */}
      {now !== null ? (
        <div className="mi-recap-timeline-layer is-over" aria-hidden="true">
          <span className="mi-recap-thread">
            <span className="mi-recap-now" style={{ "--at": unit(now / DAY_MINUTES) } as CSSProperties} />
          </span>
        </div>
      ) : null}
    </Panel>
  );
}

function TimelineCells(props: { row: RecapTimelineRowView }) {
  const { row } = props;
  return (
    <>
      <span className={cx("mi-cell is-call", row.workspaceId === null && "is-state")} title={row.label}>
        {row.workspaceId !== null ? <Callsign text={row.label} /> : <span className="mi-ellipsis">{row.label}</span>}
      </span>
      <span className="mi-cell mi-recap-lane">
        <span
          className="mi-recap-thread"
          role="img"
          aria-label={row.segments.map((segment) => segment.label).join(", ")}
        >
          {row.segments.map((segment) => (
            <span
              key={segment.startMinute}
              className="mi-recap-segment"
              title={segment.label}
              style={
                {
                  "--at": unit(segment.startMinute / DAY_MINUTES),
                  "--length": unit((segment.endMinute - segment.startMinute) / DAY_MINUTES),
                } as CSSProperties
              }
            />
          ))}
        </span>
      </span>
      <span className="mi-cell is-num">{row.activeLabel}</span>
      <span className="mi-cell is-num is-strong is-end">{row.tokensShort}</span>
    </>
  );
}

/**
 * « Tokens par workspace »: most tokens first, a thin bar against the first line, its tokens, API
 * equivalent and active time under the figures' own words. A workspace's line opens its page.
 */
function WorkspaceRanking(props: { view: RecapView; openable: Set<number>; onOpen: (id: number) => void }) {
  const { view } = props;
  const [tokens, cost, active] = view.figures;
  return (
    <Panel className="mi-table mi-recap-ranking">
      <div className="mi-table-row mi-table-head" aria-hidden="true">
        <span className="mi-cell">
          <span className="mi-ellipsis">{t("Workspace")}</span>
        </span>
        <span className="mi-cell" />
        <span className="mi-cell is-num">
          <span className="mi-ellipsis">{tokens?.label}</span>
        </span>
        <span className="mi-cell is-num">
          <span className="mi-ellipsis">{cost?.label}</span>
        </span>
        <span className="mi-cell is-num is-end">
          <span className="mi-ellipsis">{active?.label}</span>
        </span>
      </div>
      {view.workspaces.map((line) => {
        const id = line.workspaceId;
        return id !== null && props.openable.has(id) ? (
          <button key={line.id} type="button" className="mi-table-row is-button" onClick={() => props.onOpen(id)}>
            <RankingCells line={line} />
          </button>
        ) : (
          <div key={line.id} className="mi-table-row">
            <RankingCells line={line} />
          </div>
        );
      })}
    </Panel>
  );
}

function RankingCells(props: { line: RecapWorkspaceView }) {
  const { line } = props;
  const share = Math.min(Math.max(line.share, 0), 1);
  return (
    <>
      <span className={cx("mi-cell is-call", line.workspaceId === null && "is-state")} title={line.label}>
        {line.workspaceId !== null ? <Callsign text={line.label} /> : <span className="mi-ellipsis">{line.label}</span>}
      </span>
      <span className="mi-cell mi-recap-share">
        <span className="mi-recap-track">
          <span className="mi-recap-fill" style={{ width: `${share * 100}%` }} />
        </span>
      </span>
      <span className="mi-cell is-num is-strong">{line.tokensShort}</span>
      <span className="mi-cell is-num">{line.costShort}</span>
      <span className="mi-cell is-num is-end">{line.activeLabel}</span>
    </>
  );
}

/**
 * « Forfait Claude »: the 5-hour windows of the period as small bars by their peak (the signal
 * color for those that reached the limit) and the core's lines under them; the weekly windows as
 * gauges. Known only from Claude Code's readings: the note says so.
 */
function QuotaSection(props: { quota: RecapQuotaView }) {
  const { quota } = props;
  const lines = [quota.windowsLabel, quota.peaksLabel].filter((line): line is string => Boolean(line));
  return (
    <ControlSection id="recap-quota" title={quota.title}>
      <Panel className="mi-recap-quota">
        <div className="mi-recap-quota-part">
          <h3 className="mi-recap-quota-title">{quota.fiveHourTitle}</h3>
          {quota.windows.length > 0 ? (
            <>
              <div className="mi-recap-windows" role="group" aria-label={quota.fiveHourTitle}>
                {quota.windows.map((slot) => (
                  <WindowBar key={slot.start} slot={slot} />
                ))}
              </div>
              <div className="mi-recap-lines">
                {lines.map((line) => (
                  <div key={line}>{line}</div>
                ))}
                {quota.limitLabel ? (
                  <div className={cx("mi-recap-limit", quota.limitReached > 0 && "is-reached")}>
                    {quota.limitReached > 0 ? <span className="mi-recap-key" aria-hidden="true" /> : null}
                    {quota.limitLabel}
                  </div>
                ) : null}
              </div>
            </>
          ) : quota.emptyLabel ? (
            <div className="mi-recap-lines">{quota.emptyLabel}</div>
          ) : null}
          {quota.sinceLabel ? <div className="mi-recap-lines">{quota.sinceLabel}</div> : null}
        </div>
        {quota.weeks.length > 0 ? (
          <div className="mi-recap-quota-part">
            <h3 className="mi-recap-quota-title">{quota.weeklyTitle}</h3>
            <div className="mi-recap-weeks">
              {quota.weeks.map((week) => (
                <WeekGauge key={week.start} week={week} />
              ))}
            </div>
          </div>
        ) : null}
      </Panel>
      <p className="mi-recap-note">{quota.note}</p>
    </ControlSection>
  );
}

/** A 5-hour window: a small track filled to its peak. */
function WindowBar(props: { slot: RecapQuotaWindowView }) {
  const { slot } = props;
  const help = t("{0} : {1}", slot.label, slot.percentLabel);
  return (
    <span className={cx("mi-recap-window", slot.reachedLimit && "is-limit")} role="img" aria-label={help} title={help}>
      <span className="mi-recap-window-fill" style={{ height: `${percent(slot.peak)}%` }} />
    </span>
  );
}

/** A weekly window: its words and its share at the right, a thin gauge under them. */
function WeekGauge(props: { week: RecapQuotaWindowView }) {
  const { week } = props;
  return (
    <div className="mi-recap-week" title={t("{0} : {1}", week.label, week.percentLabel)}>
      <div className="mi-recap-week-line">
        <span className="mi-ellipsis">{week.label}</span>
        <span className="mi-recap-week-percent">{week.percentLabel}</span>
      </div>
      <span className="mi-recap-track">
        <span
          className={cx("mi-recap-fill", week.reachedLimit && "is-limit")}
          style={{ width: `${percent(week.peak)}%` }}
        />
      </span>
    </div>
  );
}

function percent(value: number): number {
  return Math.min(Math.max(value, 0), 100);
}

/** `value` kept between 0 and 1. */
function unit(value: number): number {
  return Math.min(Math.max(value, 0), 1);
}
