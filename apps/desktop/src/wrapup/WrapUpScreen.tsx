// « Suivi » (the Mac's WrapUpPage): what is done but not finished, every project together. « À
// valider » of each STATUS.md, to tick, the pull requests, then « Non publié »: files not committed
// and branches to push. The core reads and words everything; what was not touched for two weeks is
// folded, old repositories would hide today's.
import { useState } from "react";
import { api } from "../api";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Busy, Help } from "../components/Layout";
import { NewTaskButton } from "../components/NewTaskButton";
import { PageBar } from "../components/PageBar";
import { ControlSection, Panel } from "../components/Tower";
import { t, tn } from "../i18n";
import { LinearLogo } from "../linear/LinearLogo";
import type { Shell } from "../shell";
import { shortcutText } from "../state";
import { timeAgo, useNow } from "../time";
import { wrapUpApi } from "./api";
import { setValidated, useValidationCount, useValidations, useWritesIssues } from "./hooks";
import { EmptyPanel, Fold, ProjectLine } from "./parts";
import type { PullRequestView, ValidationGroupView, ValidationItemView, WorkLeftView, WorkLineView } from "./types";
import { mergePullRequest, removeCopy, useUnpublished, type MergedPullRequest } from "./unpublished";
import "../styles/wrapup.css";

/** Not touched for longer: folded. */
const RECENT_MS = 14 * 24 * 3_600_000;

function byAge<T extends { at: number | null }>(items: T[], now: number): { recent: T[]; older: T[] } {
  const isRecent = (item: T) => now - (item.at ?? 0) <= RECENT_MS;
  return { recent: items.filter(isRecent), older: items.filter((item) => !isRecent(item)) };
}

export function WrapUpScreen(props: { shell: Shell }) {
  const { shell } = props;
  const now = useNow();
  const validations = useValidations(shell.state);
  const left = useValidationCount(shell.state);
  const { work, workError, pullRequests, merged, busy, errors } = useUnpublished();
  const openWorkspace = (id: number) => shell.navigate({ page: "workspace", id });
  const items = pullRequests?.items ?? [];

  return (
    <>
      <PageBar title={t("Suivi")}>
        <NewTaskButton
          shortcut={shortcutText(shell.state.platform, "K")}
          open={false}
          onClick={() => shell.startTask({ workspaceId: null })}
        />
      </PageBar>
      <div className="mi-content">
        <div className="mi-tower">
          <ControlSection id="a-valider" title={t("À valider")} count={left > 0 ? left : null}>
            {validations.length === 0 ? (
              <EmptyPanel
                title={t("Rien à valider")}
                detail={t("Mirador réunit ici la section « À valider » du STATUS.md de chaque projet.")}
              />
            ) : (
              <div className="mi-stack">
                {validations.map((group) => (
                  <ValidationPanel
                    key={group.folder}
                    shell={shell}
                    group={group}
                    now={now}
                    onOpen={() => openWorkspace(group.workspaceId)}
                  />
                ))}
              </div>
            )}
          </ControlSection>

          {items.length > 0 || merged.length > 0 ? (
            <ControlSection
              id="pull-requests"
              title={t("Pull requests")}
              count={items.length > 0 ? items.length : null}
            >
              <PullRequestPanel shell={shell} items={items} merged={merged} busy={busy} errors={errors} now={now} />
            </ControlSection>
          ) : null}

          <ControlSection id="non-publie" title={t("Non publié")} count={work && work.length > 0 ? work.length : null}>
            {work && work.length > 0 ? (
              <WorkPanel work={work} now={now} onOpenWorkspace={openWorkspace} />
            ) : (
              <EmptyPanel
                title={workError ?? (work === null ? t("Lecture des dépôts git…") : t("Tout est publié"))}
                detail={t("Fichiers non commités et branches à pousser de tes projets.")}
              />
            )}
          </ControlSection>

          {pullRequests?.isAvailable === false ? (
            <Help>
              {t(
                "Pour voir ici tes pull requests, installe l’outil gh de GitHub et connecte-le avec « gh auth login ».",
              )}
            </Help>
          ) : null}
        </div>
      </div>
    </>
  );
}

// MARK: - À valider

/** One project's « À valider »: the items to tick, then those already validated, folded. */
function ValidationPanel(props: { shell: Shell; group: ValidationGroupView; now: number; onOpen: () => void }) {
  const { shell, group, now } = props;
  const writesIssues = useWritesIssues(shell.state);
  const left = group.items.filter((item) => !item.isValidated);
  const validated = group.items.filter((item) => item.isValidated);

  const tick = (item: ValidationItemView, isValidated: boolean) =>
    void setValidated(group, item.text, isValidated).catch(shell.fail);
  /** A draft that quotes the item, in the conversation last active there when it takes one, else in a new one. */
  const reply = (item: ValidationItemView) =>
    void wrapUpApi
      .replyDraft(item.text)
      .then((draft) => {
        const sessionId = group.replySessionId;
        if (sessionId !== null && shell.canReceiveMessage(sessionId)) shell.writeIn(sessionId, draft);
        else shell.startTask({ workspaceId: group.workspaceId, draft });
      })
      .catch(shell.fail);
  const writeIssue = (item: ValidationItemView) =>
    void wrapUpApi
      .draftFromValidation(item.text, group.title)
      .then((draft) => shell.newIssue({ ...draft, workspaceId: group.workspaceId }))
      .catch(shell.fail);

  return (
    <Panel className="mi-wrapup-list">
      <ProjectLine
        title={group.title}
        folder={group.folderLabel}
        note={group.updatedAt === null ? null : t("modifié {0}", timeAgo(now, group.updatedAt))}
        onOpen={props.onOpen}
      />
      {left.map((item) => (
        <ValidationRow
          key={item.text}
          item={item}
          onToggle={() => tick(item, true)}
          onReply={() => reply(item)}
          onWriteIssue={writesIssues ? () => writeIssue(item) : undefined}
        />
      ))}
      {validated.length > 0 ? (
        <Fold title={tn(validated.length, "{0} point validé", "{0} points validés")}>
          {validated.map((item) => (
            <ValidationRow key={item.text} item={item} onToggle={() => tick(item, false)} />
          ))}
        </Fold>
      ) : null}
    </Panel>
  );
}

/** An item and its box. A long one is cut to three lines; a click on its words shows it whole. */
function ValidationRow(props: {
  item: ValidationItemView;
  onToggle: () => void;
  /** Missing: already validated. */
  onReply?: () => void;
  /** Missing: already validated, or no Linear key. */
  onWriteIssue?: () => void;
}) {
  const { item } = props;
  const [unfolded, setUnfolded] = useState(false);
  return (
    <div className={cx("mi-wrapup-item", item.isValidated && "is-validated")}>
      <button
        type="button"
        role="checkbox"
        className="mi-wrapup-box"
        aria-checked={item.isValidated}
        aria-label={item.text}
        title={item.isValidated ? t("Remettre à valider") : t("Marquer comme validé")}
        onClick={props.onToggle}
      >
        <span className="mi-wrapup-ring">{item.isValidated ? <Icon name="check" size={9} w={2.6} /> : null}</span>
      </button>
      <span className={cx("mi-wrapup-text", unfolded && "is-whole")} onClick={() => setUnfolded(!unfolded)}>
        {item.text}
      </span>
      {props.onReply ? (
        <span className="mi-wrapup-actions">
          {props.onWriteIssue ? (
            <button
              type="button"
              className="mi-chip is-icon"
              title={t("Créer une issue Linear avec ce point")}
              aria-label={t("Créer une issue Linear avec ce point")}
              onClick={props.onWriteIssue}
            >
              <LinearLogo size={12} />
            </button>
          ) : null}
          <button
            type="button"
            className="mi-chip"
            title={t("Écrire à Claude à propos de ce point")}
            onClick={props.onReply}
          >
            {t("Répondre")}
          </button>
        </span>
      ) : null}
    </div>
  );
}

// MARK: - Pull requests

function PullRequestPanel(props: {
  shell: Shell;
  items: PullRequestView[];
  merged: MergedPullRequest[];
  busy: string[];
  errors: Record<string, string>;
  now: number;
}) {
  const { shell, now } = props;
  const { recent, older } = byAge(props.items, now);
  const askMerge = (item: PullRequestView) => {
    const { merge } = item;
    if (!merge) return;
    shell.confirm({
      title: merge.question,
      message: merge.detail,
      action: t("Fusionner"),
      destructive: false,
      run: () => void mergePullRequest(item, merge),
    });
  };
  const row = (item: PullRequestView, merged?: MergedPullRequest) => (
    <PullRequestRow
      key={item.url}
      item={item}
      merged={merged}
      busy={props.busy.includes(item.url)}
      error={props.errors[item.url]}
      now={now}
      onOpen={() => void api.openLink(item.url).catch(shell.fail)}
      onMerge={() => askMerge(item)}
    />
  );
  return (
    <Panel className="mi-wrapup-list">
      {props.merged.map((done) => row(done.item, done))}
      {recent.map((item) => row(item))}
      {older.length > 0 ? (
        <Fold
          title={tn(
            older.length,
            "{0} pull request sans activité depuis plus de 2 semaines",
            "{0} pull requests sans activité depuis plus de 2 semaines",
          )}
        >
          {older.map((item) => row(item))}
        </Fold>
      ) : null}
    </Panel>
  );
}

/**
 * A pull request: a click opens its page on GitHub; « Fusionner » when nothing holds it back, then
 * the copy it came from, to delete.
 */
function PullRequestRow(props: {
  item: PullRequestView;
  /** Merged from here. */
  merged?: MergedPullRequest;
  busy: boolean;
  error?: string;
  now: number;
  onOpen: () => void;
  onMerge: () => void;
}) {
  const { item, merged } = props;
  const words = props.error ?? merged?.removed;
  return (
    <div className="mi-wrapup-pull">
      <div className="mi-wrapup-pull-line">
        <button type="button" className="mi-wrapup-pull-page" title={t("Ouvrir sur GitHub")} onClick={props.onOpen}>
          <span className="mi-wrapup-mark">
            <Icon name="pull" size={13} w={1.5} />
          </span>
          <span className="mi-wrapup-pull-title">{item.title}</span>
          <span className="mi-wrapup-pull-project">{item.project}</span>
          <span className="mi-wrapup-pull-number">#{item.number}</span>
          <span className={cx("mi-wrapup-pull-state", merged ? "is-merged" : item.isBlocked && "is-blocked")}>
            {merged ? t("Fusionnée") : item.stateLabel}
          </span>
          {!merged && item.at !== null ? <span className="mi-wrapup-when">{timeAgo(props.now, item.at)}</span> : null}
        </button>
        {props.busy ? (
          <span className="mi-wrapup-pull-busy">
            <Busy />
          </span>
        ) : merged ? (
          item.copyFolder !== null && merged.removed === null ? (
            <Button
              size="sm"
              title={t("Le dossier de la copie et sa branche ici : tout est déjà fusionné sur GitHub.")}
              onClick={() => void removeCopy(merged)}
            >
              {t("Supprimer la copie")}
            </Button>
          ) : null
        ) : item.merge ? (
          <Button size="sm" onClick={props.onMerge}>
            {t("Fusionner")}
          </Button>
        ) : null}
      </div>
      {words ? <div className={cx("mi-wrapup-pull-words", props.error && "is-error")}>{words}</div> : null}
    </div>
  );
}

// MARK: - Non publié

function WorkPanel(props: { work: WorkLeftView[]; now: number; onOpenWorkspace: (id: number) => void }) {
  const { now } = props;
  const { recent, older } = byAge(props.work, now);
  const block = (repository: WorkLeftView) => (
    <div key={repository.folderLabel} className="mi-wrapup-work">
      <ProjectLine
        title={repository.title}
        folder={repository.folderLabel}
        onOpen={() => props.onOpenWorkspace(repository.workspaceId)}
      />
      {repository.lines.map((line, index) => (
        <WorkLine key={index} line={line} now={now} />
      ))}
    </div>
  );
  return (
    <Panel className="mi-wrapup-list">
      {recent.map(block)}
      {older.length > 0 ? (
        <Fold
          title={tn(
            older.length,
            "{0} dépôt sans activité depuis plus de 2 semaines",
            "{0} dépôts sans activité depuis plus de 2 semaines",
          )}
        >
          {older.map(block)}
        </Fold>
      ) : null}
    </Panel>
  );
}

function WorkLine(props: { line: WorkLineView; now: number }) {
  const { line } = props;
  return (
    <div
      className="mi-wrapup-work-line"
      title={line.worktreeLabel === null ? undefined : t("Copie de travail : {0}", line.worktreeLabel)}
    >
      <span className="mi-wrapup-mark">
        <Icon name={line.worktreeLabel === null ? "branch" : "copies"} size={13} w={1.5} />
      </span>
      <span className="mi-wrapup-branch">{line.branch}</span>
      <span className="mi-wrapup-detail">{line.detail}</span>
      {line.at !== null ? <span className="mi-wrapup-when">{timeAgo(props.now, line.at)}</span> : null}
    </div>
  );
}
