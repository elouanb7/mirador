// The sidebar, a glass panel at the left of the window: « Vue d’ensemble » and its sections (« En
// attente », « Sessions »), « À relire », « Suivi », « Activité » and « Linear », the workspaces (pinned
// first, then in the core's order) with the shape of their state, « Non classé » when sessions run
// outside every workspace, then « Forfait Claude » and « Réglages » at the foot. The signal
// counter appears only when something waits.
// With « Masquer les workspaces au repos », those at rest go, unless pinned or open.
import { useState, type ReactElement, type ReactNode } from "react";
import { api } from "../api";
import { t } from "../i18n";
import { useLinearCount } from "../linear/hooks";
import { LinearLogo } from "../linear/LinearLogo";
import type { AppState, UpdateStatus, UsageView, WorkspaceView } from "../types";
import { toolWaits, useToolVersions } from "../tools";
import { useUpdateStatus } from "../updates";
import { useValidationCount } from "../wrapup/hooks";
import { Button } from "./Button";
import { cx } from "./cx";
import { Icon, type IconName } from "./Icon";
import { Mark } from "./Mark";
import { SignalCount, StateGlyph } from "./StatusBadge";

export type Destination =
  | { page: "today" }
  | { page: "review" }
  | { page: "wrapup" }
  | { page: "activity" }
  | { page: "linear" }
  | { page: "workspace"; id: number }
  | { page: "settings" };

/** A section of « Vue d’ensemble » the sidebar scrolls to. */
export type TodaySection = "en-attente" | "sessions" | "non-classe";

export function Sidebar(props: {
  state: AppState;
  destination: Destination;
  onNavigate: (destination: Destination) => void;
  onShowSection: (section: TodaySection) => void;
}) {
  const { state, destination } = props;
  const { snapshot } = state;
  const shared = sharedNames(state.workspaces);
  const openId = destination.page === "workspace" ? destination.id : null;
  const listed = state.settings?.sidebarHideIdle
    ? state.workspaces.filter((w) => w.state !== "idle" || w.pinned || w.id === openId)
    : state.workspaces;
  const pinned = inSidebarOrder(listed.filter((w) => w.pinned));
  const others = inSidebarOrder(listed.filter((w) => !w.pinned));
  const pendingCount = snapshot.pending.length;
  // The one-off sessions are not in « Non classé ».
  const unsorted = snapshot.sessions.filter((s) => s.workspaceId === null && !s.oneOff).length;
  const update = useUpdateStatus();
  const toolUpdate = toolWaits(useToolVersions(state));
  /** « Plus tard » : the version whose notice is hidden, until a newer one. */
  const [postponed, setPostponed] = useState(() => localStorage.getItem(POSTPONED_KEY));
  const postpone = (version: string) => {
    localStorage.setItem(POSTPONED_KEY, version);
    setPostponed(version);
  };
  const validationCount = useValidationCount(state);
  const linearCount = useLinearCount(state);
  const count = (value: number) => (value > 0 ? <span className="mi-nav-count">{value}</span> : null);

  const item = (workspace: WorkspaceView) => {
    const active = destination.page === "workspace" && destination.id === workspace.id;
    const client = shared.has(workspace.name) ? workspace.client : null;
    return (
      <button
        key={workspace.id}
        type="button"
        className={cx("mi-nav", active && "is-active")}
        aria-current={active ? "page" : undefined}
        title={[workspace.name, client, workspace.stateLabel].filter(Boolean).join(" · ")}
        onClick={() => props.onNavigate({ page: "workspace", id: workspace.id })}
      >
        <span className="mi-nav-lead">
          <StateGlyph state={workspace.state} />
        </span>
        <span className="mi-nav-label">
          {workspace.name}
          {client ? <span className="mi-nav-client"> {client}</span> : null}
        </span>
        {workspace.waitingCount > 0 ? (
          <SignalCount count={workspace.waitingCount} label={workspace.badgeLabel} />
        ) : null}
      </button>
    );
  };

  return (
    <nav className="mi-side" aria-label={t("Navigation")}>
      <div className="mi-side-brand">
        <Mark size={18} tone="mono" />
        <span>Mirador</span>
      </div>
      <div className="mi-side-scroll">
        <div className="mi-nav-group">
          <NavItem
            icon="grid"
            label={t("Vue d’ensemble")}
            active={destination.page === "today"}
            onClick={() => props.onNavigate({ page: "today" })}
          />
          <NavItem
            icon="inbox"
            label={t("En attente")}
            trailing={pendingCount > 0 ? <SignalCount count={pendingCount} label={snapshot.pendingLabel} /> : null}
            onClick={() => props.onShowSection("en-attente")}
          />
          <NavItem
            icon="terminal"
            label={t("Sessions")}
            trailing={count(snapshot.sessions.length)}
            onClick={() => props.onShowSection("sessions")}
          />
          <NavItem
            icon="review"
            label={t("À relire")}
            trailing={count(snapshot.reviewCount)}
            active={destination.page === "review"}
            onClick={() => props.onNavigate({ page: "review" })}
          />
          <NavItem
            icon="list"
            label={t("Suivi")}
            trailing={count(validationCount)}
            active={destination.page === "wrapup"}
            onClick={() => props.onNavigate({ page: "wrapup" })}
          />
          <NavItem
            icon="chart"
            label={t("Activité")}
            active={destination.page === "activity"}
            onClick={() => props.onNavigate({ page: "activity" })}
          />
          <NavItem
            icon={<LinearLogo size={14} />}
            label="Linear"
            trailing={count(linearCount)}
            active={destination.page === "linear"}
            onClick={() => props.onNavigate({ page: "linear" })}
          />
        </div>
        {pinned.length > 0 ? (
          <div className="mi-nav-group">
            <span className="mi-nav-title">{t("Épinglés")}</span>
            {pinned.map(item)}
          </div>
        ) : null}
        {others.length > 0 || unsorted > 0 ? (
          <div className="mi-nav-group">
            <span className="mi-nav-title">{t("Workspaces")}</span>
            {others.map(item)}
            {unsorted > 0 ? (
              <button type="button" className="mi-nav is-quiet" onClick={() => props.onShowSection("non-classe")}>
                <span className="mi-nav-lead">
                  <StateGlyph state="idle" />
                </span>
                <span className="mi-nav-label">{t("Non classé")}</span>
                <span className="mi-nav-count">{unsorted}</span>
              </button>
            ) : null}
          </div>
        ) : null}
      </div>
      {update?.ready && update.ready !== postponed ? (
        <UpdateNotice status={update} version={update.ready} onPostpone={postpone} />
      ) : null}
      <div className="mi-side-foot">
        {state.usage ? <PlanUsage usage={state.usage} /> : null}
        <NavItem
          icon="sliders"
          label={t("Réglages")}
          quiet
          waits={
            update?.ready
              ? t("Une mise à jour de Mirador attend dans Réglages")
              : toolUpdate
                ? t("Une nouvelle version d’un outil d’IA attend dans Réglages › Outils d’IA")
                : null
          }
          active={destination.page === "settings"}
          onClick={() => props.onNavigate({ page: "settings" })}
        />
      </div>
    </nav>
  );
}

function NavItem(props: {
  /** A name of ours, or another service's logo. */
  icon: IconName | ReactElement;
  label: string;
  active?: boolean;
  quiet?: boolean;
  trailing?: ReactNode;
  /** A dot on the icon: what waits there. */
  waits?: string | null;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className={cx("mi-nav", props.active && "is-active", props.quiet && "is-quiet")}
      aria-current={props.active ? "page" : undefined}
      title={props.waits ?? undefined}
      onClick={props.onClick}
    >
      <span className="mi-nav-lead">
        {typeof props.icon === "string" ? (
          <Icon name={props.icon} size={16} w={1.5} className="mi-nav-icon" />
        ) : (
          <span className="mi-nav-icon is-logo">{props.icon}</span>
        )}
        {props.waits ? <span className="mi-update-dot is-corner" /> : null}
      </span>
      <span className="mi-nav-label">{props.label}</span>
      {props.trailing}
    </button>
  );
}

const POSTPONED_KEY = "mirador.update.postponed";

/**
 * A version downloaded in the background (src-tauri/src/updates.rs), at the foot of the sidebar
 * where it is seen: its notes, « Installer et relancer », and « Plus tard » (×), which hides it
 * until a newer one; the dot on « Réglages » stays.
 */
function UpdateNotice(props: { status: UpdateStatus; version: string; onPostpone: (version: string) => void }) {
  const { status, version } = props;
  const notes = status.notesUrl;
  return (
    <div className="mi-update-notice" role="status" aria-label={t("Mise à jour de Mirador")}>
      <div className="mi-update-notice-head">
        <Mark size={28} />
        <div className="mi-update-notice-words">
          <div className="mi-update-notice-title">{t("Mirador {0}", version)}</div>
          {status.installing ? (
            <div className="mi-update-notice-sub">{t("Installation…")}</div>
          ) : notes ? (
            <button
              type="button"
              className="mi-update-notice-link"
              title={t("Les notes de la version {0}, sur GitHub", version)}
              onClick={() => void api.openLink(notes)}
            >
              {t("Nouveautés")}
              <Icon name="out" size={9} w={1.8} />
            </button>
          ) : null}
        </div>
        <button
          type="button"
          className="mi-update-notice-close"
          title={t("Plus tard : la mise à jour reste dans Réglages")}
          aria-label={t("Plus tard")}
          onClick={() => props.onPostpone(version)}
        >
          <Icon name="close" size={10} w={2} />
        </button>
      </div>
      {status.installing ? null : (
        <Button size="sm" variant="accent" onClick={() => void api.installUpdate()}>
          {t("Installer et relancer")}
        </Button>
      )}
    </div>
  );
}

/**
 * « Forfait Claude » : each usage window of the plan, its share, a thin bar and when it resets,
 * in the core's words.
 */
function PlanUsage(props: { usage: UsageView }) {
  return (
    <button
      type="button"
      className="mi-plan"
      aria-label={t("Forfait Claude, ouvrir l’usage sur claude.ai")}
      title={t("Ouvrir l’usage sur claude.ai")}
      onClick={() => void api.openLink(props.usage.pageUrl)}
    >
      <div className="mi-plan-title">{t("Forfait Claude")}</div>
      {props.usage.windows.map((window) => (
        <div key={window.name} className="mi-plan-window">
          <div className="mi-plan-line">
            <span>{window.name}</span>
            {window.percentLabel ? <span className="mi-plan-percent">{window.percentLabel}</span> : null}
          </div>
          {window.usedPercent !== null ? (
            <div className="mi-plan-track" aria-hidden="true">
              <div className="mi-plan-fill" style={{ width: `${Math.min(Math.max(window.usedPercent, 0), 100)}%` }} />
            </div>
          ) : null}
          {window.resetLabel ? <div className="mi-plan-reset">{window.resetLabel}</div> : null}
        </div>
      ))}
    </button>
  );
}

/** The core's sidebar order: by activity (waiting, running, review, error, idle), then by name. */
function inSidebarOrder(workspaces: WorkspaceView[]): WorkspaceView[] {
  return [...workspaces].sort((a, b) => a.sidebarRank - b.sidebarRank);
}

/** Names worn by more than one workspace (two « frontend »): those rows add their client. */
function sharedNames(workspaces: WorkspaceView[]): Set<string> {
  const counts = new Map<string, number>();
  for (const w of workspaces) counts.set(w.name, (counts.get(w.name) ?? 0) + 1);
  return new Set([...counts].filter(([, n]) => n > 1).map(([name]) => name));
}
