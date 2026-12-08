// A workspace's page (the mockup « Workspace »): its card (callsign, folders, tags, editor,
// sessions), what waits in it, its sessions in a table, the state of the project read from its
// STATUS.md. The toolbar holds « Nouvelle session », « Ouvrir dans… » and « ⋯ » (MainWindow).
// No window thumbnails here: the desktop app does not capture the editors' windows.
import { useEffect, useState } from "react";
import { api } from "../api";
import type { AppState, Platform, RequestAction, RequestView, SessionView, WorkspaceView } from "../types";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Pager, usePaged } from "../components/Pager";
import { SessionTokens } from "../components/SessionTokens";
import { StateGlyph } from "../components/StatusBadge";
import { Callsign, ControlSection, Panel, rowAction, stopRow } from "../components/Tower";
import { PendingSection } from "./Overview";

export function WorkspacePage(props: {
  state: AppState;
  workspace: WorkspaceView;
  onRequest: (request: RequestView, action: RequestAction) => void;
  onOpenSession: (sessionId: string) => void;
  /** A session's row: its conversation in the chat. */
  onOpenConversation: (sessionId: string) => void;
  onRevealFolder: (folder: string) => void;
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
      <section className="mi-tower-section" aria-label="Fiche du workspace">
        <WorkspaceCard
          workspace={workspace}
          sessions={sessions}
          platform={state.platform}
          onRevealFolder={props.onRevealFolder}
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
        sessions={sessions}
        workspace={workspace}
        onOpenSession={props.onOpenSession}
        onOpenConversation={props.onOpenConversation}
      />

      <ProjectStatus workspace={workspace} />
    </div>
  );
}

/**
 * The workspace's card, ruled like a strip: its callsign, its folders (a click shows one in the
 * file manager), its tags, its editor, its sessions.
 */
function WorkspaceCard(props: {
  workspace: WorkspaceView;
  sessions: SessionView[];
  platform: Platform;
  onRevealFolder: (folder: string) => void;
}) {
  const { workspace } = props;
  const live = props.sessions.filter((s) => s.state === "running" || s.state === "waiting").length;
  const reveal = revealLabel(props.platform);
  const cells = workspace.tags.length > 0 ? 4 : 3;
  return (
    <dl className="mi-panel mi-fiche" style={{ ["--cells" as string]: cells }}>
      <div className="mi-fiche-call">
        <dt className={cx("mi-fiche-callsign", workspace.state === "waiting" && "is-waiting")}>
          <Callsign text={workspace.callsign} />
        </dt>
        <dd>Indicatif du workspace</dd>
      </div>
      <div className="mi-fiche-cell">
        <dt>{workspace.folders.length > 1 ? "Dossiers" : "Dossier"}</dt>
        <dd className="mi-fiche-folders">
          {workspace.folders.length === 0 ? (
            <span className="mi-muted">Aucun dossier enregistré</span>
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
      {workspace.tags.length > 0 ? (
        <div className="mi-fiche-cell">
          <dt>Tags</dt>
          <dd>{workspace.tags.join(", ")}</dd>
        </div>
      ) : null}
      <div className="mi-fiche-cell">
        <dt>Éditeur</dt>
        <dd>{workspace.editorName}</dd>
      </div>
      <div className="mi-fiche-cell">
        <dt>Sessions</dt>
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
 * duration, « Ouvrir dans Cursor ». A row opens the conversation in the chat.
 */
function SessionsSection(props: {
  sessions: SessionView[];
  workspace: WorkspaceView;
  onOpenSession: (sessionId: string) => void;
  onOpenConversation: (sessionId: string) => void;
}) {
  // The core's order: what waits first, then by the user's last message.
  const sorted = props.sessions;
  const paged = usePaged(`workspace.${props.workspace.id}.sessions`, sorted, SESSIONS_PER_PAGE);
  return (
    <ControlSection
      id="sessions"
      title="Sessions"
      count={sorted.length > 0 ? sorted.length : null}
      pager={<Pager paged={paged} label="Pages des sessions" />}
    >
      {sorted.length === 0 ? (
        <Panel className="mi-panel-row">
          <div className="mi-panel-sub">Aucune session ces derniers jours.</div>
        </Panel>
      ) : (
        <Panel className="mi-table mi-table--ws-sessions">
          {paged.items.map((session) => (
            <div
              key={session.sessionId}
              className="mi-table-row is-tall is-button"
              title="Ouvrir la conversation"
              {...rowAction(() => props.onOpenConversation(session.sessionId))}
            >
              <span className={cx("mi-cell is-call is-state", session.state === "waiting" && "is-waiting")}>
                <StateGlyph state={session.state} />
                {session.stateLabel}
              </span>
              <span className="mi-cell is-title is-stacked">
                <span className="mi-ellipsis">{sessionTitle(session, props.workspace)}</span>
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
                <Button size="sm" variant="secondary" onClick={() => props.onOpenSession(session.sessionId)}>
                  Ouvrir dans {session.opensIn}
                </Button>
              </span>
            </div>
          ))}
        </Panel>
      )}
    </ControlSection>
  );
}

/** « État du projet » : the four lists of its STATUS.md, two by two. */
function ProjectStatus(props: { workspace: WorkspaceView }) {
  const status = props.workspace.projectStatus;
  return (
    <ControlSection
      id="etat"
      title="État du projet"
      count={null}
      trailing={status?.updatedLabel ? `Mis à jour ${status.updatedLabel}` : null}
    >
      {status ? (
        <Panel className="mi-status-grid">
          <StatusList title="Fait récemment" items={status.done} />
          <StatusList title="À valider" items={status.toValidate} signal />
          <StatusList title="Prochaine étape" items={status.next} />
          <StatusList title="Bloquants" items={status.blockers} />
        </Panel>
      ) : (
        <Panel className="mi-panel-row">
          <div className="mi-panel-text">
            <div className="mi-panel-title">Pas de STATUS.md</div>
            <div className="mi-panel-sub">Mirador le lit à la racine du premier dossier du workspace.</div>
          </div>
        </Panel>
      )}
    </ControlSection>
  );
}

function StatusList(props: { title: string; items: string[]; signal?: boolean }) {
  return (
    <div className="mi-status-cell">
      <h3 className={cx("mi-status-title", props.signal && props.items.length > 0 && "is-signal")}>{props.title}</h3>
      {props.items.length === 0 ? (
        <p className="mi-muted">Aucun élément.</p>
      ) : (
        <ul>
          {props.items.map((item, index) => (
            <li key={index}>{item}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** « 2 sessions, 1 ouverte ». */
function sessionsLine(count: number, live: number): string {
  if (count === 0) return "Aucune ces derniers jours";
  const total = count === 1 ? "1 session" : `${count} sessions`;
  if (live === 0) return total;
  return `${total}, ${live} ${live === 1 ? "ouverte" : "ouvertes"}`;
}

/** The last part of a path, whatever its separator. */
function folderName(folder: string): string {
  const parts = folder.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? folder;
}

/** The session's own title: the core's « Projet · session » without the workspace in front. */
function sessionTitle(session: SessionView, workspace: WorkspaceView): string {
  const prefix = `${workspace.name} · `;
  return session.label.startsWith(prefix) ? session.label.slice(prefix.length) : session.label;
}

function revealLabel(platform: Platform): string {
  switch (platform) {
    case "windows":
      return "Afficher dans l’Explorateur";
    case "macos":
      return "Afficher dans le Finder";
    default:
      return "Ouvrir le dossier";
  }
}
