// « Publier », at the foot of a task done in a copy: from its branch to its merged pull request (the
// Mac's `PublishSection`). The branch and what is left to send, the text (the user's, or proposed by
// the session's agent), then one button for the whole way, less in its menu. What git and the
// project's hooks say shows as it comes. The core does and words everything (`isolation::publish`).
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api } from "../api";
import { Button } from "../components/Button";
import { Check } from "../components/Check";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Busy, Help } from "../components/Layout";
import { MenuButton } from "../components/Menu";
import { ControlSection, Panel } from "../components/Tower";
import { t } from "../i18n";
import { FieldLabel, GrowingField } from "./parts";
import { canPublish, differsFromProposal, takeProposal, type CopyPublishing, type PublishDraft } from "./publishing";
import type {
  CopyPublicationView,
  CopyPullRequestView,
  MergeView,
  PublishChoiceView,
  PublishProgressView,
  PublishStepState,
} from "./types";

export interface PublishActions {
  edit: (draft: PublishDraft) => void;
  publish: (choice: PublishChoiceView) => void;
  cancel: () => void;
  /** Null: this conversation takes no message from Mirador. */
  askText: (() => void) | null;
  openConversation: () => void;
  /** Asks first. */
  merge: (merge: MergeView) => void;
  removeCopy: () => void;
}

export function PublishSection(props: {
  id: string;
  state: CopyPublishing;
  /** Mirador runs the session: deleting the copy stops it first. */
  isHosted: boolean;
  /** The agent, asked for the text, is at it. */
  isAsking: boolean;
  actions: PublishActions;
}) {
  const { state, actions } = props;
  const { copy, pullRequest } = state;
  if (state.removed !== null || copy === null) {
    const words = state.removed ?? state.error;
    return words === null ? null : (
      <ControlSection id={props.id} title={t("Publier")}>
        <Help>{words}</Help>
      </ControlSection>
    );
  }
  return (
    <ControlSection id={props.id} title={t("Publier")}>
      <Panel className="mi-publish">
        <BranchLine copy={copy} />
        {pullRequest ? (
          <PullRequestRow
            pullRequest={pullRequest}
            isHosted={props.isHosted}
            isBusy={state.isBusy}
            onMerge={actions.merge}
            onRemoveCopy={actions.removeCopy}
          />
        ) : null}
        {state.choices.length > 0 || state.progress ? (
          <PublishForm state={state} copy={copy} isAsking={props.isAsking} actions={actions} />
        ) : null}
        {state.error !== null ? (
          <div className="mi-publish-error" role="alert">
            {state.error}
          </div>
        ) : null}
      </Panel>
      {state.gitHubError !== null ? <Help>{state.gitHubError}</Help> : null}
    </ControlSection>
  );
}

/** « mirador/export depuis main », and what is left to send. */
function BranchLine(props: { copy: CopyPublicationView }) {
  const { copy } = props;
  return (
    <div className="mi-publish-branch">
      <Icon name="branch" size={13} w={1.4} />
      <div className="mi-publish-branch-words">
        <span className="mi-publish-branch-where">
          <span className="mi-publish-branch-name" title={copy.branch || undefined}>
            {copy.branch || t("Sans branche")}
          </span>
          <span className="mi-publish-base">{t("depuis {0}", copy.base)}</span>
        </span>
        <span className="mi-publish-state">{copy.stateLabel}</span>
      </div>
    </div>
  );
}

/** The branch's pull request: its page, « Fusionner », then the copy to delete. */
function PullRequestRow(props: {
  pullRequest: CopyPullRequestView;
  isHosted: boolean;
  isBusy: boolean;
  onMerge: (merge: MergeView) => void;
  onRemoveCopy: () => void;
}) {
  const { pullRequest, isBusy } = props;
  const { merge, stage } = pullRequest;
  return (
    <div className="mi-publish-pr">
      <div className="mi-publish-pr-words">
        <div className="mi-publish-pr-title">{pullRequest.title}</div>
        <div className="mi-publish-pr-state">
          Pull request #{pullRequest.number} ·{" "}
          <span className={cx(pullRequest.isBlocked && "is-blocked", stage === "merged" && "is-merged")}>
            {pullRequest.stateLabel}
          </span>
        </div>
      </div>
      <div className="mi-publish-pr-buttons">
        {isBusy ? <Busy /> : null}
        <Button size="sm" disabled={isBusy} onClick={() => void api.openLink(pullRequest.url).catch(() => undefined)}>
          {t("Ouvrir sur GitHub")}
        </Button>
        {merge ? (
          <Button size="sm" variant="accent" disabled={isBusy} onClick={() => props.onMerge(merge)}>
            {t("Fusionner")}
          </Button>
        ) : null}
        {stage === "merged" ? (
          <Button
            size="sm"
            disabled={isBusy}
            title={t("Le dossier de la copie et sa branche ici : tout est déjà fusionné sur GitHub.")}
            onClick={props.onRemoveCopy}
          >
            {props.isHosted ? t("Arrêter la session et supprimer la copie") : t("Supprimer la copie")}
          </Button>
        ) : null}
      </div>
    </div>
  );
}

/** The text and the button that sends it, then how it goes. */
function PublishForm(props: {
  state: CopyPublishing;
  copy: CopyPublicationView;
  isAsking: boolean;
  actions: PublishActions;
}) {
  const { state, copy, isAsking, actions } = props;
  const { draft, choices } = state;
  const main = choices.at(0);
  const isPublishing = state.progress?.running === true;
  const { progressBox, followProgress } = useProgressInView(state.progress);
  const field = (name: "commit" | "title" | "body", label: string, lines: [number, number], placeholder?: string) => (
    <label className="mi-publish-field">
      <FieldLabel>{label}</FieldLabel>
      <GrowingField
        className="mi-publish-input"
        label={label}
        placeholder={placeholder}
        minLines={lines[0]}
        maxLines={lines[1]}
        value={draft[name]}
        disabled={isPublishing || state.isBusy}
        onChange={(text) => actions.edit({ ...draft, [name]: text })}
      />
    </label>
  );
  return (
    <div className="mi-publish-form">
      {main ? (
        <>
          {main.commits ? field("commit", t("Message du commit"), [2, 8]) : null}
          {main.opensPullRequest ? (
            <>
              {field("title", t("Titre de la pull request"), [1, 2])}
              {field("body", t("Description"), [3, 16], t("Facultative"))}
              <div className="mi-publish-draft">
                <Check
                  checked={draft.isDraft}
                  label={t("Ouvrir en brouillon")}
                  onChange={(isDraft) => actions.edit({ ...draft, isDraft })}
                />
                <span aria-hidden="true" onClick={() => actions.edit({ ...draft, isDraft: !draft.isDraft })}>
                  {t("Ouvrir en brouillon")}
                </span>
              </div>
            </>
          ) : null}
          {main.commits || main.opensPullRequest ? (
            <TextLine state={state} isAsking={isAsking} actions={actions} />
          ) : null}
          {copy.warnings.map((warning) => (
            <div key={warning} className="mi-publish-warning">
              <Icon name="triangle" size={13} w={1.4} />
              <span>{warning}</span>
            </div>
          ))}
          {copy.blocked !== null && !isAsking ? <div className="mi-publish-note">{copy.blocked}</div> : null}
          <SendButtons
            state={state}
            main={main}
            onPublish={(choice) => {
              followProgress();
              actions.publish(choice);
            }}
          />
        </>
      ) : null}
      {state.progress ? (
        <div ref={progressBox} className="mi-publish-progress">
          <ProgressBlock progress={state.progress} onCancel={actions.cancel} />
        </div>
      ) : null}
    </div>
  );
}

/** The steps come under the button, often below the window's edge: shown once they start after its
 * click, then when they fail, unless the user went elsewhere on the page. */
function useProgressInView(progress: PublishProgressView | null) {
  const progressBox = useRef<HTMLDivElement>(null);
  const follows = useRef(false);
  const isStarted = progress !== null;
  useEffect(() => {
    if (isStarted && follows.current) progressBox.current?.scrollIntoView({ block: "nearest" });
  }, [isStarted]);
  const hasFailed = progress != null && progress.failure !== null;
  useEffect(() => {
    const box = progressBox.current;
    if (!hasFailed || !follows.current || !box) return;
    const { top, bottom } = box.getBoundingClientRect();
    if (bottom > 0 && top < window.innerHeight) box.scrollIntoView({ block: "nearest" });
  }, [hasFailed]);
  return {
    progressBox,
    followProgress: () => {
      follows.current = true;
    },
  };
}

/** « Demander le texte à l’agent », what it is doing, or its text to take back. */
function TextLine(props: { state: CopyPublishing; isAsking: boolean; actions: PublishActions }) {
  const { state, actions } = props;
  const see = (
    <Button size="sm" variant="quiet" onClick={actions.openConversation}>
      {t("Voir")}
    </Button>
  );
  if (props.isAsking) {
    return (
      <div className="mi-publish-line mi-publish-note" role="status">
        <Busy />
        <span>{t("L’agent écrit le texte dans la conversation.")}</span>
        {see}
      </div>
    );
  }
  const differs = differsFromProposal(state.draft);
  return (
    <>
      {actions.askText || differs ? (
        <div className="mi-publish-line">
          {actions.askText ? (
            <Button
              size="sm"
              disabled={!canPublish(state)}
              title={t(
                "Le message s’ouvre dans la conversation, à relire et à envoyer : l’agent propose le message du commit, le titre et la description, sans rien modifier.",
              )}
              onClick={actions.askText}
            >
              {t("Demander le texte à l’agent")}
            </Button>
          ) : null}
          {differs ? (
            <Button size="sm" variant="quiet" onClick={() => actions.edit(takeProposal(state.draft))}>
              {t("Reprendre le texte de l’agent")}
            </Button>
          ) : null}
        </div>
      ) : null}
      {state.hasNoText ? (
        <div className="mi-publish-line mi-publish-note">
          <span>{t("L’agent a répondu sans proposer de texte.")}</span>
          {see}
        </div>
      ) : null}
    </>
  );
}

/** The whole way in one button, less in its menu. */
function SendButtons(props: {
  state: CopyPublishing;
  main: PublishChoiceView;
  onPublish: (choice: PublishChoiceView) => void;
}) {
  const { state, main, onPublish } = props;
  const { draft, choices } = state;
  const isReady = canPublish(state);
  /** The text it needs is there. */
  const canSend = (choice: PublishChoiceView) =>
    isReady &&
    (!choice.commits || draft.commit.trim() !== "") &&
    (!choice.opensPullRequest || draft.title.trim() !== "");
  return (
    <div className="mi-publish-send">
      <Button size="sm" variant="accent" disabled={!canSend(main)} onClick={() => onPublish(main)}>
        {main.label}
      </Button>
      {choices.length > 1 ? (
        <MenuButton
          above
          items={choices.slice(1).map((choice) => ({
            label: choice.label,
            disabled: !canSend(choice),
            onSelect: () => onPublish(choice),
          }))}
          trigger={(_open, toggle) => (
            <Button
              size="sm"
              variant="accent"
              className="mi-publish-less"
              title={t("S’arrêter avant")}
              ariaLabel={t("S’arrêter avant")}
              disabled={!isReady}
              onClick={toggle}
            >
              <Icon name="chevron" size={11} w={2.2} />
            </Button>
          )}
        />
      ) : null}
    </div>
  );
}

/** The steps, then what the commands say: the last line, all of it a click away. */
function ProgressBlock(props: { progress: PublishProgressView; onCancel: () => void }) {
  const { progress } = props;
  const [showsOutput, setShowsOutput] = useState<boolean | null>(null);
  // A failure is explained by what was said.
  const open = showsOutput ?? progress.failure !== null;
  const last = progress.output.filter((line) => line !== "").at(-1);
  return (
    <>
      <div className="mi-publish-steps">
        {progress.steps.map((step) => (
          <span
            key={step.label}
            className={cx("mi-publish-step", `is-${step.state}`)}
            title={stepWord(step.state)}
            aria-label={`${step.label}, ${stepWord(step.state)}`}
            role="img"
          >
            <StepGlyph state={step.state} />
            <span>{step.label}</span>
          </span>
        ))}
        {progress.running ? (
          <Button size="sm" variant="quiet" className="mi-publish-stop" onClick={props.onCancel}>
            {t("Arrêter")}
          </Button>
        ) : null}
      </div>
      {progress.failure !== null ? (
        <div className="mi-publish-failure" role="alert">
          {progress.failure}
        </div>
      ) : null}
      {progress.output.length > 0 ? (
        <>
          {open ? (
            <Output lines={progress.output} />
          ) : progress.running && last !== undefined ? (
            <div className="mi-publish-last">{last}</div>
          ) : null}
          <Button
            size="sm"
            variant="quiet"
            className="mi-publish-more"
            title={t("Ce que git, les hooks du projet et gh ont écrit")}
            onClick={() => setShowsOutput(!open)}
          >
            {open ? t("Masquer la sortie") : t("Voir la sortie")}
          </Button>
        </>
      ) : null}
    </>
  );
}

/** The last lines first: they say what went wrong. */
function Output(props: { lines: string[] }) {
  const box = useRef<HTMLPreElement>(null);
  const text = props.lines.join("\n");
  useLayoutEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [text]);
  return (
    <pre ref={box} className="mi-publish-output" tabIndex={0}>
      {text}
    </pre>
  );
}

function StepGlyph(props: { state: PublishStepState }) {
  switch (props.state) {
    case "waiting":
      return <Icon name="circle" size={13} w={1.2} />;
    case "running":
      return <Busy />;
    case "done":
      return <Icon name="check" size={13} w={1.9} />;
    case "failed":
      return <Icon name="close" size={13} w={1.9} />;
  }
}

function stepWord(state: PublishStepState): string {
  switch (state) {
    case "waiting":
      return t("En attente");
    case "running":
      return t("En cours");
    case "done":
      return t("Fait");
    case "failed":
      return t("Échec");
  }
}
