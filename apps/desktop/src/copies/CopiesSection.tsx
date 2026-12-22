// « Copies isolées » on a workspace's page (the Mac's CopiesSection.swift): each copy a task was
// launched in, what it holds, its session, its preparation; « Ouvrir », « Intégrer », « Supprimer ».
// Nothing when there is none.
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Busy, Help } from "../components/Layout";
import { StateGlyph } from "../components/StatusBadge";
import { ControlSection, Panel } from "../components/Tower";
import { t } from "../i18n";
import type { Shell } from "../shell";
import { timeAgo, useNow } from "../time";
import type { SessionView } from "../types";
import type { CopyView } from "./types";
import { removalSentence, useCopies, type CopyActions } from "./useCopies";
import "../styles/copies.css";

export function CopiesSection(props: {
  shell: Shell;
  workspaceId: number;
  /** The workspace's: a turn that ends changes what its copy holds. */
  sessions: SessionView[];
}) {
  const { shell } = props;
  const { copies, confirming, busy, errors, notice, actions } = useCopies(shell, props.workspaceId, props.sessions);
  const now = useNow();
  if (copies.length === 0 && notice === null) return null;
  return (
    <ControlSection id="copies" title={t("Copies isolées")} count={copies.length > 0 ? copies.length : null}>
      {copies.length > 0 ? (
        <Panel className="mi-copies">
          {copies.map((copy) => (
            <CopyRow
              key={copy.folder}
              copy={copy}
              now={now}
              confirming={confirming === copy.folder}
              busy={busy.includes(copy.folder)}
              error={errors[copy.folder]}
              actions={actions}
              onOpenSession={shell.openConversation}
            />
          ))}
        </Panel>
      ) : null}
      {notice !== null ? (
        <div className="mi-copies-notice" role="status">
          <Help>{notice}</Help>
        </div>
      ) : null}
    </ControlSection>
  );
}

/** A copy: its request, its branch, what it holds and its session; its three buttons. */
function CopyRow(props: {
  copy: CopyView;
  now: number;
  confirming: boolean;
  busy: boolean;
  /** Why the last action did nothing. */
  error: string | undefined;
  actions: CopyActions;
  onOpenSession: (sessionId: string) => void;
}) {
  const { copy, busy, error, actions } = props;
  const { session } = copy;
  const asked = props.confirming ? removalSentence(copy) : "";
  // Just refused by its cleanup: the error says why too, once is enough.
  const saysTeardown = copy.teardownFailed !== null && error?.includes(copy.teardownFailed) === true;
  const started = t("depuis {0} · {1}", copy.base, timeAgo(props.now, copy.createdAt));
  return (
    <div className="mi-copy" role="group" aria-label={copy.title} aria-busy={busy}>
      <div className="mi-copy-main">
        <div className="mi-copy-words">
          <div className="mi-copy-title" title={copy.title}>
            {copy.title}
          </div>
          <div className="mi-copy-line" title={`${copy.branch}\n${copy.folderLabel}`}>
            <span className="mi-copy-branch">{copy.branch}</span>
            <span className="mi-copy-started">
              {copy.portsLabel === null ? started : `${started} · ${copy.portsLabel}`}
            </span>
          </div>
          <div className="mi-copy-line is-state">
            {session ? (
              <>
                <button
                  type="button"
                  className={cx("mi-copy-session", session.state === "waiting" && "is-waiting")}
                  title={t("Voir la conversation : {0}", session.title)}
                  onClick={() => props.onOpenSession(session.sessionId)}
                >
                  <StateGlyph state={session.state} />
                  {session.stateLabel}
                </button>
                <span className="mi-muted" aria-hidden="true">
                  ·
                </span>
              </>
            ) : null}
            <span className="mi-copy-state">{copy.stateLabel}</span>
          </div>
        </div>
        <div className="mi-copy-buttons">
          {busy ? <Busy /> : null}
          <Button
            size="sm"
            disabled={busy}
            title={t("Ouvrir la copie dans l’éditeur")}
            onClick={() => actions.open(copy)}
          >
            {t("Ouvrir")}
          </Button>
          <Button
            size="sm"
            disabled={busy || copy.cannotIntegrate !== null}
            title={
              copy.cannotIntegrate ??
              t("Fusionner {0} dans {1}, dans le projet. Rien n’est poussé.", copy.branch, copy.base)
            }
            onClick={() => actions.integrate(copy)}
          >
            {t("Intégrer")}
          </Button>
          <Button
            size="sm"
            disabled={busy || asked !== ""}
            title={t("Supprimer le dossier de la copie et sa branche, y compris les fichiers ignorés par git")}
            onClick={() => actions.askToRemove(copy)}
          >
            {t("Supprimer")}
          </Button>
        </div>
      </div>
      {copy.preparation.state === "ready" ? null : <Preparation copy={copy} busy={busy} actions={actions} />}
      {copy.teardownFailed !== null ? (
        <div className="mi-copy-more">
          <p className="mi-copy-more-words is-error">{saysTeardown ? error : copy.teardownFailed}</p>
          <Button
            size="sm"
            variant="deny"
            disabled={busy || (copy.loss !== null && asked === "")}
            title={
              copy.loss === null
                ? t("Supprimer la copie sans relancer son script de fin")
                : t("Cliquer d’abord sur « Supprimer » : ce qui serait perdu est demandé avant")
            }
            onClick={() => actions.removeWithoutTeardown(copy)}
          >
            {t("Supprimer sans le script de fin")}
          </Button>
        </div>
      ) : null}
      {asked !== "" ? (
        <div className="mi-copy-more is-question" role="alert">
          <p className="mi-copy-more-words">{asked}</p>
          <Button size="sm" disabled={busy} onClick={actions.cancelRemoval}>
            {t("Annuler")}
          </Button>
          <Button size="sm" variant="deny" disabled={busy} onClick={() => actions.remove(copy)}>
            {copy.loss === null ? t("Supprimer") : t("Supprimer définitivement")}
          </Button>
        </div>
      ) : null}
      {error !== undefined && !saysTeardown ? (
        <p className="mi-copy-more-words is-error" role="alert">
          {error}
        </p>
      ) : null}
    </div>
  );
}

/** The command running and what it said last; or why it failed, and « Préparer à nouveau ». */
function Preparation(props: { copy: CopyView; busy: boolean; actions: CopyActions }) {
  const { copy, busy, actions } = props;
  const { state, sentence, lastLine, log } = copy.preparation;
  const isRunning = state === "running" || state === "runningElsewhere";
  return (
    <div className="mi-copy-preparation">
      <div className="mi-copy-more">
        <p className={cx("mi-copy-more-words", state === "failed" && "is-error")}>
          {isRunning ? <Busy /> : null}
          <span>{sentence}</span>
        </p>
        {log !== null ? (
          <Button
            size="sm"
            variant="quiet"
            disabled={busy}
            title={t("Ce que les commandes de préparation ont écrit")}
            onClick={() => actions.openLog(copy)}
          >
            {t("Journal")}
          </Button>
        ) : null}
        {isRunning ? null : (
          <Button
            size="sm"
            disabled={busy}
            title={t("Recopier les fichiers ignorés et relancer les commandes de préparation")}
            onClick={() => actions.prepareAgain(copy)}
          >
            {t("Préparer à nouveau")}
          </Button>
        )}
      </div>
      {isRunning && lastLine !== "" ? <div className="mi-copy-last">{lastLine}</div> : null}
    </div>
  );
}
