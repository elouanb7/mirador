// A workspace's page (the mockup « Workspace »): its card (callsign, folders, tags, editor,
// sessions), what waits in it, its sessions in a table, its isolated copies, the state of the project
// read from its STATUS.md. The toolbar holds « Nouvelle session », « Ouvrir dans… » and « ⋯ » (MainWindow).
// No window thumbnails here: the desktop app does not capture the editors' windows.
import { Fragment, useEffect, useState } from "react";
import { api, errorText } from "../api";
import { t, tn } from "../i18n";
import type { Shell } from "../shell";
import type { AppState, Platform, RequestAction, RequestView, SessionView, WorkspaceView } from "../types";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Pager, usePaged } from "../components/Pager";
import { SessionMarks, useSessionNaming } from "../components/SessionNaming";
import { SessionTokens } from "../components/SessionTokens";
import { StateGlyph } from "../components/StatusBadge";
import { TagChips, TagPickerButton, withoutTag } from "../components/TagPicker";
import { Callsign, ControlSection, Panel, rowAction, stopRow } from "../components/Tower";
import { CopiesSection } from "../copies/CopiesSection";
import { SessionRowNotes } from "../wrapup/SessionNotes";
import { TaskQueueSection } from "../wrapup/TaskQueueSection";
import { LinearToLaunch } from "../linear/LinearToLaunch";
import { WorkspaceLinearSection } from "../linear/Settings";
import { PendingSection } from "./Overview";
import { ProjectStatusSection } from "./ProjectStatusSection";

export function WorkspacePage(props: {
  shell: Shell;
  state: AppState;
  workspace: WorkspaceView;
  onRequest: (request: RequestView, action: RequestAction) => void;
  onOpenSession: (sessionId: string) => void;
  /** A session's row: its conversation in the chat. */
  onOpenConversation: (sessionId: string) => void;
  onRevealFolder: (folder: string) => void;
  /** « Renommer… » or « Épingler » failed: the core's sentence. */
  onError: (message: string) => void;
}) {
  const { workspace, state } = props;
  const [requests, setRequests] = useState<RequestView[]>([]);
  const [sessions, setSessions] = useState<SessionView[]>([]);

  // The core's lists for this workspace, read again with every new state.
  useEffect(() => {
    let current = true;
    Promise.all([api.workspaceRequests(workspace.id), api.workspaceSessions(workspace.id)])
      .then(([nextRequests, nextSessions]) => {
        if (!current) return;
        setRequests(nextRequests);
        setSessions(nextSessions);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [workspace.id, state]);

  return (
    <div className="mi-tower">
      <section className="mi-tower-section" aria-label={t("Fiche du workspace")}>
        <WorkspaceCard
          workspace={workspace}
          sessions={sessions}
          platform={state.platform}
          onRevealFolder={props.onRevealFolder}
          onError={props.onError}
        />
      </section>

      {requests.length > 0 ? (
        <PendingSection
          pageKey={`workspace.${workspace.id}.pending`}
          requests={requests}
          sessions={sessions}
          onRequest={props.onRequest}
        />
      ) : null}

      {/* TODO(timeline): « Journée » for this workspace (a lane per session: activity segments,
          decisions waited for, ends of answers, the « now » line, « Actif 6 h 45 · 4 décisions
          attendues ») once the core keeps the day's segments and waits. See Workspace.tpl.html,
          section `h-journee`. */}

      <SessionsSection
        shell={props.shell}
        sessions={sessions}
        workspace={workspace}
        onOpenSession={props.onOpenSession}
        onOpenConversation={props.onOpenConversation}
        onError={props.onError}
      />

      {/* The copies its tasks were launched in; nothing without one. */}
      <CopiesSection shell={props.shell} workspaceId={workspace.id} sessions={sessions} />

      {/* The tasks written ahead for it, then the user's Linear issues that go here. */}
      <TaskQueueSection shell={props.shell} workspace={workspace}>
        <LinearToLaunch shell={props.shell} workspaceId={workspace.id} />
      </TaskQueueSection>

      {/* Each folder's STATUS.md, « En cours » first (ProjectStatusSection.tsx). */}
      <ProjectStatusSection workspace={workspace} onOpenSession={props.onOpenConversation} />

      {/* Its Linear team and project, once a Linear key is saved. */}
      <WorkspaceLinearSection workspaceId={workspace.id} onError={props.onError} />
    </div>
  );
}

/**
 * The workspace's card, ruled like a strip: its callsign, its folders (a click shows one in the
 * file manager), its tags (each with its « × », and the picker that adds one), its editor, its
 * sessions.
 */
function WorkspaceCard(props: {
  workspace: WorkspaceView;
  sessions: SessionView[];
  platform: Platform;
  onRevealFolder: (folder: string) => void;
  onError: (message: string) => void;
}) {
  const { workspace, onError } = props;
  const live = props.sessions.filter((s) => s.state === "running" || s.state === "waiting").length;
  const reveal = revealLabel(props.platform);
  const removeTag = (tag: string) => {
    api.setWorkspaceTags(workspace.id, withoutTag(workspace.tags, tag)).catch((error) => onError(errorText(error)));
  };
  return (
    <dl className="mi-panel mi-fiche" style={{ ["--cells" as string]: 4 }}>
      <div className="mi-fiche-call">
        <dt className={cx("mi-fiche-callsign", workspace.state === "waiting" && "is-waiting")}>
          <Callsign text={workspace.callsign} />
        </dt>
        <dd>{t("Indicatif du workspace")}</dd>
      </div>
      <div className="mi-fiche-cell">
        <dt>{workspace.folders.length > 1 ? t("Dossiers") : t("Dossier")}</dt>
        <dd className="mi-fiche-folders">
          {workspace.folders.length === 0 ? (
            <span className="mi-muted">{t("Aucun dossier enregistré")}</span>
          ) : (
            workspace.folders.map((folder) => (
              <button
                key={folder}
                type="button"
                className="mi-fiche-folder"
                title={`${reveal} · ${folder}`}
                onClick={() => props.onRevealFolder(folder)}
              >
                {folderName(folder)}
              </button>
            ))
          )}
        </dd>
      </div>
      <div className="mi-fiche-cell">
        <dt>{t("Tags")}</dt>
        <dd className="mi-fiche-tags">
          <TagChips tags={workspace.tags} onRemove={removeTag} />
          <TagPickerButton
            workspace={workspace}
            onError={onError}
            trigger={(open, toggle) => {
              const label = workspace.tags.length === 0 ? t("Ajouter un tag") : t("Tags");
              return (
                <Button
                  size="sm"
                  variant="quiet"
                  className={cx("mi-tag-add", workspace.tags.length > 0 && "is-icon", open && "is-open")}
                  title={t(
                    "Les tags rangent les workspaces par usage (Freelance, Perso…) et filtrent la vue d’ensemble.",
                  )}
                  ariaLabel={label}
                  onClick={toggle}
                >
                  <Icon name="plus" size={11} w={1.8} />
                  {workspace.tags.length === 0 ? label : null}
                </Button>
              );
            }}
          />
        </dd>
      </div>
      <div className="mi-fiche-cell">
        <dt>{t("Éditeur")}</dt>
        <dd>{workspace.editorName}</dd>
      </div>
      <div className="mi-fiche-cell">
        <dt>{t("Sessions")}</dt>
        <dd>{sessionsLine(props.sessions.length, live)}</dd>
      </div>
    </dl>
  );
}

/** Rows per page of the sessions table. */
const SESSIONS_PER_PAGE = 10;

/**
 * « Sessions » : a row per session, most recent first, ten by page: its state, its title and when
 * it was last active, its latest action, its tokens (a click shows the API equivalent), cost,
 * duration, the editor's icon (« Ouvrir dans Cursor »). A row opens the conversation in the chat;
 * its right-click, « Renommer… » and « Épingler ».
 */
function SessionsSection(props: {
  shell: Shell;
  sessions: SessionView[];
  workspace: WorkspaceView;
  onOpenSession: (sessionId: string) => void;
  onOpenConversation: (sessionId: string) => void;
  onError: (message: string) => void;
}) {
  // The core's order: what waits first, then by the user's last message.
  const sorted = props.sessions;
  const paged = usePaged(`workspace.${props.workspace.id}.sessions`, sorted, SESSIONS_PER_PAGE);
  const naming = useSessionNaming(props.onError);
  return (
    <ControlSection
      id="sessions"
      title={t("Sessions")}
      count={sorted.length > 0 ? sorted.length : null}
      pager={<Pager paged={paged} label={t("Pages des sessions")} />}
    >
      {sorted.length === 0 ? (
        <Panel className="mi-panel-row">
          <div className="mi-panel-sub">{t("Aucune session ces derniers jours.")}</div>
        </Panel>
      ) : (
        <Panel className="mi-table mi-table--ws-sessions">
          {paged.items.map((session) => (
            <Fragment key={session.sessionId}>
              <div
                className="mi-table-row is-tall is-button"
                title={naming.renaming === session.sessionId ? undefined : t("Ouvrir la conversation")}
                {...rowAction(() => {
                  if (naming.renaming !== session.sessionId) props.onOpenConversation(session.sessionId);
                })}
                onContextMenu={(event) => naming.openMenu(event, session)}
              >
                <span className={cx("mi-cell is-call is-state", session.state === "waiting" && "is-waiting")}>
                  <StateGlyph state={session.state} />
                  {session.stateLabel}
                </span>
                <span className="mi-cell is-title is-stacked">
                  {naming.renaming === session.sessionId ? (
                    naming.field(session.sessionId, sessionTitle(session, props.workspace))
                  ) : (
                    <span className="mi-session-title-line">
                      <span className="mi-ellipsis">
                        {naming.title(session.sessionId, sessionTitle(session, props.workspace))}
                      </span>
                      <SessionMarks pinned={session.pinned} bookmarked={session.bookmarked} />
                    </span>
                  )}
                  <span className="mi-cell-when">{session.lastActivityLabel}</span>
                </span>
                <span className="mi-cell is-wide is-quiet">
                  <span className="mi-ellipsis">{session.summary ?? ""}</span>
                </span>
                <span className="mi-cell is-num" onClick={stopRow}>
                  {session.tokens ? <SessionTokens tokens={session.tokens} label={session.tokens.totalShort} /> : "—"}
                </span>
                <span className="mi-cell is-num is-medium">{session.tokens?.costShort ?? "—"}</span>
                <span className="mi-cell is-num is-medium">{session.durationLabel ?? "—"}</span>
                <span className="mi-cell is-end" onClick={stopRow}>
                  {/* The editor's icon, as on the Overview's workspace rows. */}
                  <Button
                    size="sm"
                    variant="secondary"
                    className="mi-btn--icon"
                    title={t("Ouvrir dans {0}", session.opensIn)}
                    ariaLabel={t("Ouvrir dans {0}", session.opensIn)}
                    onClick={() => props.onOpenSession(session.sessionId)}
                  >
                    <Icon name="editor" size={15} w={1.4} />
                  </Button>
                </span>
              </div>
              <SessionRowNotes
                shell={props.shell}
                sessionId={session.sessionId}
                waiting={session.state === "waiting"}
              />
            </Fragment>
          ))}
        </Panel>
      )}
      {naming.menu}
    </ControlSection>
  );
}

/** « 2 sessions, 1 ouverte ». */
function sessionsLine(count: number, live: number): string {
  if (count === 0) return t("Aucune ces derniers jours");
  const total = tn(count, "{0} session", "{0} sessions");
  if (live === 0) return total;
  return tn(live, "{1}, {0} ouverte", "{1}, {0} ouvertes", total);
}

/** The last part of a path, whatever its separator. */
function folderName(folder: string): string {
  const parts = folder.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? folder;
}

/**
 * The session's own title: its name (Claude Code's, else its first prompt), else the core's
 * « Projet · session » without the workspace in front.
 */
function sessionTitle(session: SessionView, workspace: WorkspaceView): string {
  if (session.title) return session.title;
  const prefix = `${workspace.name} · `;
  return session.label.startsWith(prefix) ? session.label.slice(prefix.length) : session.label;
}

function revealLabel(platform: Platform): string {
  switch (platform) {
    case "windows":
      return t("Afficher dans l’Explorateur");
    case "macos":
      return t("Afficher dans le Finder");
    default:
      return t("Ouvrir le dossier");
  }
}
