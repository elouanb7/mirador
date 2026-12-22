// « Vue d’ensemble », the control tower (the Mac's OverviewView): what waits for the user (one strip
// per request, most recent first), the sessions of the last days in a table, every workspace in a
// compact list with its filters, and the sessions no workspace covers (« Non classé »; the
// one-off ones are not there). Each list has pages, so the page keeps its length with forty
// workspaces.
import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api } from "../api";
import { compareNames, currentLanguage, t, tk, tn } from "../i18n";
import type { Shell } from "../shell";
import type { AppState, RequestAction, RequestView, SessionState, SessionView, WorkspaceView } from "../types";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { DetectButton, Help } from "../components/Layout";
import { MenuButton } from "../components/Menu";
import { Pager, usePaged } from "../components/Pager";
import { RequestCard } from "../components/RequestCard";
import { SessionMarks, useSessionNaming } from "../components/SessionNaming";
import { Segmented } from "../components/Segmented";
import { Select } from "../components/Select";
import type { TodaySection } from "../components/Sidebar";
import { StateGlyph, StateLabel } from "../components/StatusBadge";
import { hasTag, mergedTags, sameTag } from "../components/TagPicker";
import { compactTask, TaskProgressButton } from "../components/TaskProgress";
import { Callsign, ControlSection, Panel, rowAction, stopRow, Strip } from "../components/Tower";
import { PlanAlertNote, SessionRowNotes } from "../wrapup/SessionNotes";

export function Overview(props: {
  shell: Shell;
  state: AppState;
  detecting: boolean;
  /** A section the sidebar asked for, scrolled to (the counter re-triggers the same one). */
  section: { id: TodaySection; count: number } | null;
  onRequest: (request: RequestView, action: RequestAction) => void;
  onOpenWorkspace: (id: number) => void;
  /** « Ouvrir dans Cursor » on a workspace row: the whole workspace in its editor. */
  onOpenInEditor: (id: number) => void;
  /** A session's row: its conversation in the chat. */
  onOpenConversation: (sessionId: string) => void;
  onDetect: () => void;
  /** « Créer un workspace » on a session of « Non classé » (its id). */
  onCreateWorkspace: (sessionId: string) => void;
  /** « Ponctuelle » (true) on a session of « Non classé », or back to it (false). */
  onSetOneOff: (sessionId: string, oneOff: boolean) => void;
  /** « Toujours ponctuel dans ce dossier ». */
  onKeepFolderOneOff: (sessionId: string) => void;
  /** « Renommer… » or « Épingler » failed: the core's sentence. */
  onError: (message: string) => void;
}) {
  const { snapshot, workspaces } = props.state;
  const pending = snapshot.pending;
  const sessions = snapshot.sessions;
  const unsorted = sessions.filter((s) => s.workspaceId === null && !s.oneOff);

  useEffect(() => {
    if (!props.section) return;
    document.getElementById(props.section.id)?.scrollIntoView({ block: "start" });
  }, [props.section]);

  return (
    <div className="mi-tower">
      <PlanAlertNote shell={props.shell} />
      {pending.length > 0 ? (
        <PendingSection
          pageKey="today.pending"
          requests={pending}
          sessions={sessions}
          onRequest={props.onRequest}
          onOpenWorkspace={props.onOpenWorkspace}
        />
      ) : (
        // The sidebar's « En attente » lands here when nothing waits.
        <div id="en-attente" className="mi-calm">
          <StateGlyph state="idle" />
          {t("Aucune demande en attente.")}
        </div>
      )}

      {/* TODO(timeline): « Journée » goes here (8:00 – 20:00, a row per workspace: activity
          segments, decisions waited for, ends of sessions, the « now » line; « Tokens par
          workspace » at its right) once the core keeps the day's segments, waits and tokens.
          See Main.tpl.html, section `journee`. */}

      {sessions.length > 0 ? (
        <SessionsSection
          shell={props.shell}
          sessions={sessions}
          workspaces={workspaces}
          onOpenWorkspace={props.onOpenWorkspace}
          onOpenConversation={props.onOpenConversation}
          onSetOneOff={props.onSetOneOff}
          onError={props.onError}
        />
      ) : (
        <span id="sessions" />
      )}

      <WorkspacesSection
        workspaces={workspaces}
        sessions={sessions}
        detecting={props.detecting}
        onDetect={props.onDetect}
        onOpenWorkspace={props.onOpenWorkspace}
        onOpenInEditor={props.onOpenInEditor}
      />

      {unsorted.length > 0 ? (
        <UnsortedSection
          sessions={unsorted}
          workspaces={workspaces}
          onCreateWorkspace={props.onCreateWorkspace}
          onSetOneOff={props.onSetOneOff}
          onKeepFolderOneOff={props.onKeepFolderOneOff}
        />
      ) : (
        <span id="non-classe" />
      )}
    </div>
  );
}

/** Strips per page of « En attente »; past four, the section has pages. */
export const PENDING_PER_PAGE = 4;
const SESSIONS_PER_PAGE = 10;
const WORKSPACES_PER_PAGE = 12;
const UNSORTED_PER_PAGE = 6;

/**
 * « En attente » : the requests as strips, one under the other, with their session's figures,
 * four by page; « La plus ancienne il y a 4 min » at the right.
 */
export function PendingSection(props: {
  /** Where its page is kept: « today.pending », « workspace.3.pending ». */
  pageKey: string;
  requests: RequestView[];
  sessions: SessionView[];
  onRequest: (request: RequestView, action: RequestAction) => void;
  /** Links each strip's title to its workspace page (« Vue d’ensemble » only). */
  onOpenWorkspace?: (id: number) => void;
}) {
  const paged = usePaged(props.pageKey, props.requests, PENDING_PER_PAGE);
  return (
    <ControlSection
      id="en-attente"
      title={t("En attente")}
      count={props.requests.length}
      trailing={oldestLabel(props.requests)}
      pager={<Pager paged={paged} label={t("Pages des demandes")} />}
    >
      <div className="mi-stack">
        {paged.items.map((request) => {
          const workspaceId = request.workspaceId;
          return (
            <RequestCard
              key={request.id}
              request={request}
              session={props.sessions.find((s) => s.sessionId === request.sessionId)}
              onSelectWorkspace={
                props.onOpenWorkspace && workspaceId !== null ? () => props.onOpenWorkspace?.(workspaceId) : undefined
              }
              onAction={(action) => props.onRequest(request, action)}
            />
          );
        })}
      </div>
    </ControlSection>
  );
}

/** « La plus ancienne il y a 4 min », with two or more. */
function oldestLabel(requests: RequestView[]): string | null {
  if (requests.length < 2) return null;
  const oldest = requests.reduce((a, b) => (b.receivedAt < a.receivedAt ? b : a));
  return t("La plus ancienne {0}", oldest.receivedLabel);
}

// MARK: - Sessions

/**
 * A row per session: callsign, title, latest action, state, tokens, API cost, duration, editor.
 * What waits first, then what runs, then the rest, most recent first. The latest action, the
 * cost, the duration and the editor go when the table is narrow (the stylesheet's container
 * queries). A row opens the conversation in the chat; its callsign, the workspace's page; its
 * right-click, « Renommer… » and « Épingler ».
 */
function SessionsSection(props: {
  shell: Shell;
  sessions: SessionView[];
  workspaces: WorkspaceView[];
  onOpenWorkspace: (id: number) => void;
  onOpenConversation: (sessionId: string) => void;
  /** The « × » of a session's « Ponctuelle » mark: back to « Non classé ». */
  onSetOneOff: (sessionId: string, oneOff: boolean) => void;
  onError: (message: string) => void;
}) {
  // The core's order: what waits first, then by the user's last message (Claude's activity
  // does not move a row).
  const sorted = props.sessions;
  const paged = usePaged("today.sessions", sorted, SESSIONS_PER_PAGE);
  const naming = useSessionNaming(props.onError);
  return (
    <ControlSection
      id="sessions"
      title={t("Sessions")}
      count={props.sessions.length}
      pager={<Pager paged={paged} label={t("Pages des sessions")} />}
    >
      <Panel className="mi-table mi-table--sessions">
        <div className="mi-table-row mi-table-head" aria-hidden="true">
          <span className="mi-cell">{t("Workspace")}</span>
          <span className="mi-cell is-title">{t("Session")}</span>
          <span className="mi-cell is-wide">{t("Dernière action")}</span>
          <span className="mi-cell">{t("État")}</span>
          <span className="mi-cell is-num">{t("Tokens")}</span>
          <span className="mi-cell is-num is-medium">{t("Coût API")}</span>
          <span className="mi-cell is-num is-medium">{t("Durée")}</span>
          <span className="mi-cell is-wide">{t("Éditeur")}</span>
        </div>
        {paged.items.map((session) => {
          const waiting = session.state === "waiting";
          const workspaceId = session.workspaceId;
          const listed = sessionTitle(session, props.workspaces);
          const isRenaming = naming.renaming === session.sessionId;
          return (
            <Fragment key={session.sessionId}>
              <div
                className="mi-table-row is-button"
                title={isRenaming ? undefined : t("Ouvrir la conversation")}
                {...rowAction(() => {
                  if (!isRenaming) props.onOpenConversation(session.sessionId);
                })}
                onContextMenu={(event) => naming.openMenu(event, session)}
              >
                <span className={cx("mi-cell is-call", waiting && "is-waiting")}>
                  {workspaceId !== null ? (
                    <button
                      type="button"
                      className="mi-call-link"
                      title={t("Ouvrir la page du workspace")}
                      onClick={(event) => {
                        stopRow(event);
                        props.onOpenWorkspace(workspaceId);
                      }}
                    >
                      <Callsign text={session.callsign} />
                    </button>
                  ) : (
                    <Callsign text={session.callsign} />
                  )}
                </span>
                <span className="mi-cell is-title">
                  {isRenaming ? (
                    naming.field(session.sessionId, listed)
                  ) : (
                    <>
                      <span className="mi-ellipsis">{naming.title(session.sessionId, listed)}</span>
                      <SessionMarks pinned={session.pinned} bookmarked={session.bookmarked} />
                    </>
                  )}
                  {session.oneOff ? <OneOffMark onRemove={() => props.onSetOneOff(session.sessionId, false)} /> : null}
                </span>
                <span className="mi-cell is-wide is-quiet">
                  <span className="mi-ellipsis">{session.summary ?? ""}</span>
                </span>
                <span className="mi-cell">
                  <StateLabel state={session.state} label={session.stateLabel} />
                </span>
                <span className="mi-cell is-num is-strong">{session.tokens?.totalShort ?? "—"}</span>
                <span className="mi-cell is-num is-medium">{session.tokens?.costShort ?? "—"}</span>
                <span className="mi-cell is-num is-medium">{session.durationLabel ?? "—"}</span>
                <span className="mi-cell is-wide is-faint">
                  <span className="mi-ellipsis">{session.hostName ?? session.opensIn}</span>
                </span>
              </div>
              {/* Its alert, then its workspace's next task once it has finished. */}
              <SessionRowNotes
                shell={props.shell}
                sessionId={session.sessionId}
                waiting={session.state === "waiting"}
                proposesNextTask
              />
            </Fragment>
          );
        })}
      </Panel>
      {naming.menu}
    </ControlSection>
  );
}

// MARK: - Workspaces

type StateFilter = "all" | "running" | "review" | "idle" | "error";

const STATE_FILTERS: Array<{ value: StateFilter; word: string; matches: (state: SessionState) => boolean }> = [
  { value: "all", word: tk("Tous"), matches: () => true },
  { value: "running", word: tk("En cours"), matches: (s) => s === "running" },
  { value: "review", word: tk("À relire"), matches: (s) => s === "review" },
  { value: "idle", word: tk("Au repos"), matches: (s) => s === "idle" },
  { value: "error", word: tk("Erreur"), matches: (s) => s === "error" },
];

/** A client's name; "" for every client, NO_CLIENT for those without one. */
const NO_CLIENT = "\u0000none";
/** A tag; "" for every workspace, NO_TAG for those without one. */
const NO_TAG = "\u0000none";
const FILTER_KEY = { state: "overview.filter.state", client: "overview.filter.client", tag: "overview.filter.tag" };

/** A filter kept between launches (the text is not). */
function useStoredFilter<T extends string>(key: string, fallback: T): [T, (value: T) => void] {
  const [value, setValue] = useState<T>(() => (localStorage.getItem(key) as T | null) ?? fallback);
  const set = (next: T) => {
    setValue(next);
    localStorage.setItem(key, next);
  };
  return [value, set];
}

/**
 * « Workspaces » : every workspace in a compact table (callsign, name and client, folders,
 * state, sessions, last activity, the editor's button), in the core's order, twelve by
 * page. Filters (state, tag, client, text) past four workspaces; a filter brings back the first
 * page.
 */
function WorkspacesSection(props: {
  workspaces: WorkspaceView[];
  sessions: SessionView[];
  detecting: boolean;
  onDetect: () => void;
  onOpenWorkspace: (id: number) => void;
  onOpenInEditor: (id: number) => void;
}) {
  const [stateFilter, setStateFilter] = useStoredFilter<StateFilter>(FILTER_KEY.state, "all");
  const [clientFilter, setClientFilter] = useStoredFilter<string>(FILTER_KEY.client, "");
  const [storedTag, setTagFilter] = useStoredFilter<string>(FILTER_KEY.tag, "");
  const [text, setText] = useState("");

  // The core's order: what waits, then what runs, then what has an editor window open (not
  // detected on Windows and Linux), then the rest.
  const ordered = useOverviewOrder(props.workspaces);
  // Sorted the way the interface's language sorts: again when it changes.
  const language = currentLanguage();
  const clients = useMemo(
    () =>
      [...new Set(props.workspaces.map(clientName).filter((c): c is string => c !== null))].sort((a, b) =>
        compareNames(a, b),
      ),
    [props.workspaces, language],
  );
  const matchesClient = (w: WorkspaceView) =>
    clientFilter === "" || (clientFilter === NO_CLIENT ? clientName(w) === null : clientName(w) === clientFilter);
  // The tags in use, by name; a tag kept from before that no workspace carries any more filters nothing.
  const tags = useMemo(
    () => mergedTags(...props.workspaces.map((w) => w.tags)).sort((a, b) => compareNames(a, b)),
    [props.workspaces, language],
  );
  const tagFilter =
    storedTag === "" || storedTag === NO_TAG ? storedTag : (tags.find((tag) => sameTag(tag, storedTag)) ?? "");
  const untagged = props.workspaces.some((w) => w.tags.length === 0);
  const matchesTag = (w: WorkspaceView) =>
    tagFilter === "" || (tagFilter === NO_TAG ? w.tags.length === 0 : hasTag(w.tags, tagFilter));
  const words = fold(text).split(/\s+/).filter(Boolean);
  const matchesText = (w: WorkspaceView) => {
    if (words.length === 0) return true;
    const haystack = fold([w.name, w.client ?? "", w.reposLabel, ...w.folders].join(" "));
    return words.every((word) => haystack.includes(word));
  };
  const filter = STATE_FILTERS.find((f) => f.value === stateFilter) ?? STATE_FILTERS[0];
  const shown = ordered.filter((w) => filter.matches(w.state) && matchesClient(w) && matchesTag(w) && matchesText(w));
  const paged = usePaged("today.workspaces", shown, WORKSPACES_PER_PAGE);
  const list = useTallest();
  const countOf = (f: (typeof STATE_FILTERS)[number]) =>
    props.workspaces.filter((w) => f.matches(w.state) && matchesClient(w) && matchesTag(w)).length;
  const pickState = (value: StateFilter) => {
    setStateFilter(value);
    paged.first();
  };
  const pickClient = (value: string) => {
    setClientFilter(value);
    paged.first();
  };
  const pickTag = (value: string) => {
    setTagFilter(value);
    paged.first();
  };
  const type = (value: string) => {
    setText(value);
    paged.first();
  };
  const clear = () => {
    pickState("all");
    pickClient("");
    pickTag("");
    type("");
  };

  return (
    <ControlSection
      id="workspaces"
      title={t("Workspaces")}
      count={props.workspaces.length > 0 ? props.workspaces.length : null}
      pager={<Pager paged={paged} label={t("Pages des workspaces")} />}
    >
      {props.workspaces.length === 0 ? (
        <Panel className="mi-panel-row">
          <div className="mi-panel-text">
            <div className="mi-panel-title">{t("Aucun workspace pour l’instant")}</div>
            <div className="mi-panel-sub">
              {t("Mirador les trouve dans les dossiers récents des éditeurs et de Claude Code.")}
            </div>
          </div>
          <DetectButton detecting={props.detecting} onClick={props.onDetect} />
        </Panel>
      ) : (
        <div className="mi-stack">
          {props.workspaces.length > 4 ? (
            <div className="mi-filters">
              {/* The states some workspace is in, whatever the other filters: « En cours 0 » under a
                  client, rather than a segment less and the others moved. */}
              <Segmented
                label={t("État")}
                value={stateFilter}
                options={STATE_FILTERS.filter(
                  (f) => f.value === stateFilter || props.workspaces.some((w) => f.matches(w.state)),
                ).map((f) => ({ value: f.value, label: f.value === "all" ? t(f.word) : `${t(f.word)} ${countOf(f)}` }))}
                onChange={pickState}
              />
              {tags.length > 0 ? (
                <Select
                  label={t("Filtrer par tag")}
                  value={tagFilter}
                  options={[
                    { value: "", label: t("Tous les tags") },
                    ...tags.map((tag) => ({ value: tag, label: tag })),
                    ...(untagged || tagFilter === NO_TAG ? [{ value: NO_TAG, label: t("Sans tag") }] : []),
                  ]}
                  onChange={pickTag}
                />
              ) : null}
              {clients.length > 0 ? (
                <Select
                  label={t("Client")}
                  value={clientFilter}
                  options={[
                    { value: "", label: t("Tous les clients") },
                    ...clients.map((c) => ({ value: c, label: c })),
                    ...(props.workspaces.some((w) => clientName(w) === null)
                      ? [{ value: NO_CLIENT, label: t("Sans client") }]
                      : []),
                  ]}
                  onChange={pickClient}
                />
              ) : null}
              <label className="mi-filter-field">
                <Icon name="search" size={14} w={1.5} />
                <input
                  value={text}
                  placeholder={t("Filtrer")}
                  aria-label={t("Filtrer les workspaces")}
                  spellCheck={false}
                  onChange={(event) => type(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Escape") type("");
                  }}
                />
              </label>
            </div>
          ) : null}
          <div style={{ minHeight: list.tallest }}>
            <div ref={list.ref}>
              {shown.length === 0 ? (
                <Panel className="mi-panel-row">
                  <div className="mi-panel-text">
                    <div className="mi-panel-sub">{t("Les filtres cachent tous les workspaces.")}</div>
                  </div>
                  <Button size="sm" variant="secondary" onClick={clear}>
                    {t("Effacer les filtres")}
                  </Button>
                </Panel>
              ) : (
                <Panel className="mi-table mi-table--workspaces">
                  {paged.items.map((workspace) => (
                    <WorkspaceRow
                      key={workspace.id}
                      workspace={workspace}
                      sessions={props.sessions.filter((s) => s.workspaceId === workspace.id)}
                      onOpen={() => props.onOpenWorkspace(workspace.id)}
                      onOpenInEditor={() => props.onOpenInEditor(workspace.id)}
                    />
                  ))}
                </Panel>
              )}
            </div>
          </div>
        </div>
      )}
    </ControlSection>
  );
}

/**
 * The tallest the list has been since the page opened. It keeps that room under a filter that
 * shortens it: a page suddenly shorter would scroll on its own.
 */
function useTallest() {
  const ref = useRef<HTMLDivElement>(null);
  const [tallest, setTallest] = useState(0);
  useLayoutEffect(() => {
    const height = ref.current?.offsetHeight ?? 0;
    setTallest((known) => Math.max(known, height));
  });
  return { ref, tallest };
}

/** The workspaces in the core's « Vue d’ensemble » order; as the core listed them until it answers. */
function useOverviewOrder(workspaces: WorkspaceView[]): WorkspaceView[] {
  const key = workspaces.map((w) => `${w.id}:${w.waitingCount > 0 ? 1 : 0}${w.runningCount > 0 ? 1 : 0}`).join(",");
  const [order, setOrder] = useState<{ key: string; indexes: number[] } | null>(null);
  useEffect(() => {
    let alive = true;
    api
      .overviewOrder(workspaces.map((w) => ({ waits: w.waitingCount > 0, runs: w.runningCount > 0, open: false })))
      .then((indexes) => {
        if (alive) setOrder({ key, indexes });
      })
      .catch(() => {
        if (alive) setOrder(null);
      });
    return () => {
      alive = false;
    };
    // The key holds each workspace and what decides its place.
  }, [key]);
  if (!order || order.key !== key) return workspaces;
  const sorted = order.indexes.map((index) => workspaces[index]).filter((w): w is WorkspaceView => w !== undefined);
  return sorted.length === workspaces.length ? sorted : workspaces;
}

function WorkspaceRow(props: {
  workspace: WorkspaceView;
  sessions: SessionView[];
  onOpen: () => void;
  onOpenInEditor: () => void;
}) {
  const { workspace } = props;
  const waiting = workspace.state === "waiting";
  const task = compactTask(workspace);
  return (
    // A row of cells that opens the page, with its own button at the end: a div, not a button.
    <div
      className="mi-table-row is-button is-tall"
      role="link"
      tabIndex={0}
      aria-label={`${workspace.name}, ${workspace.badgeLabel}`}
      onClick={props.onOpen}
      onKeyDown={(event) => {
        if (event.key === "Enter" && event.target === event.currentTarget) props.onOpen();
      }}
    >
      <span className={cx("mi-cell is-call", waiting && "is-waiting")}>
        <Callsign text={workspace.callsign} />
      </span>
      <span className="mi-cell is-title is-stacked">
        <span className="mi-ws-row-name">
          <span className="mi-ellipsis">{workspace.name}</span>
          {workspace.pinned ? <Icon name="pin" size={11} className="mi-ws-row-pin" /> : null}
        </span>
        {workspace.client ? <span className="mi-ws-row-client mi-ellipsis">{workspace.client}</span> : null}
      </span>
      <span className="mi-cell is-medium is-mono is-faint">
        <span className="mi-ellipsis">{workspace.foldersLabel || workspace.reposLabel}</span>
      </span>
      <span className="mi-cell is-stacked">
        <StateLabel state={workspace.state} label={workspace.badgeLabel} />
        {/* « En cours » of its newest STATUS.md under its state: the gauge and « 3/7 », a click
            shows every task under way and its steps (components/TaskProgress.tsx). */}
        {task ? (
          <TaskProgressButton inRow tasks={workspace.tasksInProgress.length > 0 ? workspace.tasksInProgress : [task]} />
        ) : null}
      </span>
      <span className="mi-cell is-wide is-quiet">{sessionCount(props.sessions.length)}</span>
      <span className="mi-cell is-wide is-faint mi-ellipsis">{workspace.activityLabel}</span>
      <span className="mi-cell is-end">
        {/* The editor's icon (a generic one here: the app's own is not read on Windows and Linux);
            no dot for an open window, which is not detected on these systems. */}
        <Button
          size="sm"
          variant="secondary"
          className="mi-btn--icon"
          title={t("Ouvrir dans {0}", workspace.editorName)}
          ariaLabel={t("Ouvrir dans {0}", workspace.editorName)}
          onClick={(event) => {
            event.stopPropagation();
            props.onOpenInEditor();
          }}
        >
          <Icon name="editor" size={15} w={1.4} />
        </Button>
      </span>
    </div>
  );
}

/** « 2 sessions », « Aucune session ». */
function sessionCount(count: number): string {
  if (count === 0) return t("Aucune session");
  return tn(count, "{0} session", "{0} sessions");
}

function clientName(workspace: WorkspaceView): string | null {
  const client = workspace.client?.trim();
  return client ? client : null;
}

/** Case and accents ignored. */
function fold(text: string): string {
  return text.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
}

// MARK: - Non classé

/** « Non classé » : the sessions no workspace covers, quiet strips, six by page. */
function UnsortedSection(props: {
  sessions: SessionView[];
  workspaces: WorkspaceView[];
  onCreateWorkspace: (sessionId: string) => void;
  onSetOneOff: (sessionId: string, oneOff: boolean) => void;
  onKeepFolderOneOff: (sessionId: string) => void;
}) {
  const paged = usePaged("today.unsorted", props.sessions, UNSORTED_PER_PAGE);
  return (
    <ControlSection
      id="non-classe"
      title={t("Non classé")}
      count={props.sessions.length}
      pager={<Pager paged={paged} label={t("Pages des sessions non classées")} />}
    >
      <div className="mi-stack">
        {paged.items.map((session) => (
          <Strip key={session.sessionId} callsign={session.callsign} tone="quiet" compact>
            <div className="mi-unsorted">
              <div className="mi-unsorted-text">
                <span className="mi-unsorted-title">{sessionTitle(session, props.workspaces)}</span>
                <span className="mi-unsorted-line">{unsortedLine(session)}</span>
              </div>
              <MenuButton
                align="end"
                items={[
                  { label: t("Cette session seulement"), onSelect: () => props.onSetOneOff(session.sessionId, true) },
                  {
                    label: t("Toujours ponctuel dans ce dossier"),
                    onSelect: () => props.onKeepFolderOneOff(session.sessionId),
                  },
                ]}
                trigger={(open, toggle) => (
                  <Button
                    size="sm"
                    variant="secondary"
                    selected={open}
                    title={t("Sortir cette session de « Non classé » sans créer de workspace")}
                    onClick={toggle}
                  >
                    {t("Ponctuelle")}
                    <Icon name="chevron" size={10} w={2} className="mi-one-off-chevron" />
                  </Button>
                )}
              />
              <Button
                size="sm"
                variant="secondary"
                title={t("Créer un workspace pour ce dossier")}
                onClick={() => props.onCreateWorkspace(session.sessionId)}
              >
                {t("Créer un workspace")}
              </Button>
            </div>
          </Strip>
        ))}
        <Help>
          {t(
            "Ces sessions tournent dans un dossier qu’aucun workspace ne couvre. Le nouveau workspace prend le dépôt git du dossier. Une session ponctuelle quitte cette liste sans workspace ; ses demandes arrivent toujours dans la fenêtre flottante.",
          )}
        </Help>
      </div>
    </ControlSection>
  );
}

/**
 * The session's own name (Claude Code's, else its first prompt), else the session part of
 * « Projet · session », else the whole label.
 */
export function sessionTitle(session: SessionView, workspaces: WorkspaceView[]): string {
  if (session.title) return session.title;
  for (const workspace of workspaces) {
    const prefix = `${workspace.name} · `;
    if (session.label.startsWith(prefix)) return session.label.slice(prefix.length);
  }
  // The core's labels, in the interface's language.
  for (const prefix of [`${t("Non classé")} · `, `${t("Ponctuelle")} · `]) {
    if (session.label.startsWith(prefix)) return session.label.slice(prefix.length);
  }
  return session.label;
}

/** « Ponctuelle » beside a session's title; its « × » puts the session back in « Non classé ». */
function OneOffMark(props: { onRemove: () => void }) {
  return (
    <span className="mi-one-off-mark">
      {t("Ponctuelle")}
      <button
        type="button"
        className="mi-one-off-remove"
        title={t("Remettre dans Non classé")}
        aria-label={t("Remettre dans Non classé")}
        onClick={(event) => {
          stopRow(event);
          props.onRemove();
        }}
      >
        <Icon name="close" size={9} w={2.2} />
      </button>
    </span>
  );
}

/** « ~/scripts · Ghostty · En cours · 0,2 M tokens ». */
function unsortedLine(session: SessionView): string {
  const parts = [session.folder];
  if (session.hostName) parts.push(session.hostName);
  parts.push(session.stateLabel);
  if (session.tokens) parts.push(session.tokens.totalLabel);
  return parts.join(" · ");
}
