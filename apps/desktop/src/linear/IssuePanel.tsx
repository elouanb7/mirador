// An issue in full, at the right of the page: its state, its priority and who has it (each a menu
// that changes it in Linear), its other properties, « Lancer avec Claude », its description, its
// sub-issues, its links and its comments. What the page knows of it shows at once, the rest once
// Linear has answered.
import { useEffect, useRef, type ReactNode } from "react";
import { ChatCopyButton } from "../chat/ChatFind";
import { Markdown } from "../chat/markdown";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Busy } from "../components/Layout";
import { StateGlyph } from "../components/StatusBadge";
import { t } from "../i18n";
import type { WorkspaceView } from "../types";
import type { IssueActions } from "./actions";
import { ChoicesButton, type Choice } from "../components/Choices";
import { isCovered, OptionMark } from "./FilterBar";
import { launchHelp } from "./IssueCard";
import { AssigneeMark, DueMark, Initials, LabelChip, PriorityMark, StateMark, tint } from "./marks";
import { Notice } from "./Notice";
import { closeIssue, issueOf, movesOf, openPreviousIssue, useLinear } from "./store";
import type {
  LinearAttachment,
  LinearColumnOption,
  LinearComment,
  LinearFacetOption,
  LinearIssueDetail,
  LinearIssueView,
  LinearPriority,
  LinearRelatedIssue,
} from "./types";
import { WorkspaceChip } from "./WorkspaceChip";

export function IssuePanel(props: { id: string; workspaces: WorkspaceView[]; actions: IssueActions }) {
  const { id, actions } = props;
  const known = useLinear((linear) => issueOf(linear.page, id));
  const detail = useLinear((linear) => linear.details[id]) as LinearIssueDetail | undefined;
  const error = useLinear((linear) => linear.detailErrors[id]) as string | undefined;
  const options = useLinear((linear) => linear.page?.board.columnOptions);
  const canGoBack = useLinear((linear) => linear.opened.length > 1);
  // The board has it as it is now: a change shows there first.
  const issue = known ?? detail?.issue;

  const panel = useRef<HTMLElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  useEffect(() => {
    scroller.current?.scrollTo({ top: 0 });
    panel.current?.focus({ preventScroll: true });
    // Closed, or on another one: the keyboard goes back to the issue's card.
    return () =>
      document.querySelector<HTMLElement>(`[data-issue="${CSS.escape(id)}"]`)?.focus({ preventScroll: true });
  }, [id]);
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || isCovered()) return;
      event.preventDefault();
      closeIssue();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <aside
      ref={panel}
      className="mi-linear-panel"
      tabIndex={-1}
      aria-label={issue ? t("Détail de {0}", issue.identifier) : t("Détail de l’issue")}
    >
      <div className="mi-linear-panel-bar">
        {canGoBack ? <IconButton label={t("Issue précédente")} icon="back" onClick={openPreviousIssue} /> : null}
        {issue ? (
          <>
            <span className="mi-linear-id is-large">{issue.identifier}</span>
            <ChatCopyButton key={issue.id} label={t("Copier le lien")} text={issue.url} />
          </>
        ) : null}
        <span className="mi-linear-space" />
        {issue ? (
          <Button size="sm" title={issue.url} onClick={() => actions.openLink(issue.url)}>
            {t("Ouvrir dans Linear")}
            <Icon name="out" size={10} w={1.8} />
          </Button>
        ) : null}
        <IconButton label={t("Fermer (Échap)")} icon="close" onClick={closeIssue} />
      </div>
      <div ref={scroller} className="mi-linear-panel-page">
        {issue ? (
          <>
            <div className="mi-linear-panel-head">
              {detail?.parent ? <Related issue={detail.parent} prefix={t("Sous-issue de")} actions={actions} /> : null}
              <h2 className="mi-linear-panel-title">{issue.title}</h2>
            </div>
            <Properties issue={issue} moves={movesOf(options ?? [], issue)} actions={actions} />
            <Launch issue={issue} workspaces={props.workspaces} actions={actions} />
          </>
        ) : null}
        {detail ? (
          <Rest detail={detail} actions={actions} />
        ) : error !== undefined ? (
          <Notice text={error} />
        ) : (
          <div className="mi-linear-reading">
            <Busy />
            {t("Lecture…")}
          </div>
        )}
      </div>
    </aside>
  );
}

function IconButton(props: { label: string; icon: string; onClick: () => void }) {
  return (
    <button
      type="button"
      className="mi-linear-icon-button"
      aria-label={props.label}
      title={props.label}
      onClick={props.onClick}
    >
      <Icon name={props.icon} size={14} w={1.6} />
    </button>
  );
}

// MARK: - Properties

/** Linear's scale, whose figures are the options' ids. */
const PRIORITIES: LinearPriority[] = ["none", "urgent", "high", "medium", "low"];

export function priorityChoices(options: LinearFacetOption[]): Choice[] {
  return options.map((option) => ({
    id: option.id,
    title: option.title,
    selected: option.selected,
    mark: <PriorityMark priority={PRIORITIES[Number(option.id)] ?? "none"} label={null} quiet />,
  }));
}

export function assigneeChoices(options: LinearFacetOption[]): Choice[] {
  return options.map((option) => ({
    id: option.id,
    title: option.title,
    selected: option.selected,
    mark: <OptionMark option={option} kind="assignee" />,
  }));
}

function Properties(props: { issue: LinearIssueView; moves: LinearColumnOption[]; actions: IssueActions }) {
  const { issue, moves, actions } = props;
  const choices = useLinear((linear) => linear.choices[issue.id]);
  const state = (
    <>
      <StateMark kind={issue.stateKind} color={issue.stateColor} />
      <span className="mi-linear-cut">{issue.stateLabel}</span>
    </>
  );
  return (
    <dl className="mi-linear-properties">
      <Property name={t("État")}>
        {moves.length > 0 ? (
          <ChoicesButton
            title={t("Passer en")}
            width={240}
            sections={[
              {
                choices: moves.map((move) => ({
                  id: move.key,
                  title: move.title,
                  mark: <StateMark kind={move.kind} color={move.color} />,
                })),
              },
            ]}
            onChoose={(column) => void actions.move(issue, column)}
            trigger={(open, toggle) => (
              <button
                type="button"
                className={cx("mi-linear-state-chip", open && "is-open")}
                style={tint(issue.stateColor)}
                aria-haspopup="dialog"
                aria-expanded={open}
                title={t("Changer l’état dans Linear")}
                onClick={toggle}
              >
                {state}
                <Icon name="chevron" size={9} w={2} className="mi-linear-down" />
              </button>
            )}
          />
        ) : (
          <span className="mi-linear-state-chip" style={tint(issue.stateColor)}>
            {state}
          </span>
        )}
      </Property>
      <Property name={t("Priorité")}>
        <Changing
          title={t("Priorité")}
          help={t("Changer la priorité dans Linear")}
          choices={priorityChoices(choices?.priorities ?? [])}
          onChoose={(id) => actions.setPriority(issue, id)}
        >
          <PriorityMark priority={issue.priority} label={issue.priorityLabel} quiet />
          <span className={cx("mi-linear-cut", issue.priorityLabel === null && "is-missing")}>
            {issue.priorityLabel ?? t("Sans priorité")}
          </span>
        </Changing>
      </Property>
      <Property name={t("Assignation")}>
        <Changing
          title={t("Assignation")}
          help={t("Assigner l’issue à quelqu’un d’autre dans Linear")}
          choices={assigneeChoices(choices?.assignees ?? [])}
          onChoose={(id) => actions.assign(issue, id)}
        >
          <AssigneeMark person={issue.assignee} size={18} quiet />
          <span className={cx("mi-linear-cut", issue.assignee === null && "is-missing")}>
            {issue.assignee?.name ?? t("Sans assignation")}
          </span>
        </Changing>
      </Property>
      {issue.labels.length > 0 ? (
        <Property name={t("Labels")}>
          <span className="mi-linear-label-lines">
            {issue.labels.map((label) => (
              <LabelChip key={label.name} label={label} large />
            ))}
          </span>
        </Property>
      ) : null}
      {issue.projectName !== null ? (
        <Property name={t("Projet")}>
          <Named name={issue.projectName} color={issue.projectColor} />
        </Property>
      ) : null}
      <Property name={t("Équipe")}>
        <Named name={issue.teamName} color={issue.teamColor} />
      </Property>
      {issue.dueLabel !== null ? (
        <Property name={t("Échéance")}>
          <DueMark label={issue.dueLabel} overdue={issue.overdue} />
        </Property>
      ) : null}
    </dl>
  );
}

function Property(props: { name: string; children: ReactNode }) {
  return (
    <div className="mi-linear-property">
      <dt>{props.name}</dt>
      <dd>{props.children}</dd>
    </div>
  );
}

function Named(props: { name: string; color: string | null }) {
  return (
    <span className="mi-linear-value">
      <span className="mi-linear-dot is-large" style={tint(props.color)} />
      <span className="mi-linear-cut">{props.name}</span>
    </span>
  );
}

/** A property to change; its value alone until its choices are read. */
function Changing(props: {
  title: string;
  help: string;
  choices: Choice[];
  onChoose: (id: string) => void;
  children: ReactNode;
}) {
  if (props.choices.length === 0) return <span className="mi-linear-value">{props.children}</span>;
  return (
    <ChoicesButton
      title={props.title}
      sections={[{ choices: props.choices }]}
      width={260}
      onChoose={(id) => {
        if (!props.choices.find((choice) => choice.id === id)?.selected) props.onChoose(id);
      }}
      trigger={(open, toggle) => (
        <button
          type="button"
          className={cx("mi-linear-value is-menu", open && "is-open")}
          aria-haspopup="dialog"
          aria-expanded={open}
          title={props.help}
          onClick={toggle}
        >
          {props.children}
          <Icon name="chevron" size={9} w={2} className="mi-linear-down" />
        </button>
      )}
    />
  );
}

// MARK: - Launch

/** Where it stands, its workspace, then « Lancer avec Claude » or the way to what Claude did. */
function Launch(props: { issue: LinearIssueView; workspaces: WorkspaceView[]; actions: IssueActions }) {
  const { issue, actions } = props;
  const { sessionId, pullRequestUrl } = issue;
  if (!issue.canLaunch && sessionId === null && pullRequestUrl === null) return null;
  return (
    <div className="mi-linear-launch">
      {issue.statusLabel !== null ? (
        <span className="mi-linear-status">
          <StateGlyph state={issue.sessionState ?? (pullRequestUrl !== null ? "review" : "idle")} />
          <span className="mi-linear-cut">{issue.statusLabel}</span>
        </span>
      ) : null}
      {issue.canLaunch ? (
        <>
          <WorkspaceChip issue={issue} workspaces={props.workspaces} large />
          <Button size="sm" variant="ink" title={launchHelp()} onClick={() => actions.launch(issue)}>
            {t("Lancer avec Claude")}
          </Button>
        </>
      ) : null}
      {sessionId !== null ? (
        <Button size="sm" onClick={() => actions.openSession(sessionId)}>
          {t("Ouvrir la session")}
        </Button>
      ) : null}
      {pullRequestUrl !== null ? (
        <Button size="sm" onClick={() => actions.openLink(pullRequestUrl)}>
          {t("Voir la PR")}
        </Button>
      ) : null}
    </div>
  );
}

// MARK: - What Linear had to be asked for

function Rest(props: { detail: LinearIssueDetail; actions: IssueActions }) {
  const { detail, actions } = props;
  const done = detail.children.filter((child) => child.stateKind === "completed").length;
  return (
    <>
      <PanelSection title={t("Description")}>
        {detail.description === "" ? (
          <span className="mi-linear-quiet">{t("Aucune description.")}</span>
        ) : (
          <LinearText source={detail.description} actions={actions} />
        )}
      </PanelSection>
      {detail.children.length > 0 ? (
        <PanelSection title={`${t("Sous-issues")} · ${done}/${detail.children.length}`}>
          <div className="mi-linear-lines">
            {detail.children.map((child) => (
              <Related key={child.id} issue={child} actions={actions} />
            ))}
          </div>
        </PanelSection>
      ) : null}
      {detail.attachments.length > 0 ? (
        <PanelSection title={t("Liens")}>
          <div className="mi-linear-lines">
            {detail.attachments.map((attachment, index) => (
              <Attachment key={index} attachment={attachment} actions={actions} />
            ))}
          </div>
        </PanelSection>
      ) : null}
      {detail.comments.length > 0 ? (
        <PanelSection title={`${t("Commentaires")} · ${detail.comments.length}${detail.moreComments ? "+" : ""}`}>
          {detail.moreComments ? (
            <span className="mi-linear-quiet is-small">{t("Les plus anciens se lisent dans Linear.")}</span>
          ) : null}
          <div className="mi-linear-comments">
            {detail.comments.map((comment) => (
              <Comment key={comment.id} comment={comment} actions={actions} />
            ))}
          </div>
        </PanelSection>
      ) : null}
      <div className="mi-linear-dates">{`${detail.createdLabel} · ${detail.updatedLabel}`}</div>
    </>
  );
}

function PanelSection(props: { title: string; children: ReactNode }) {
  return (
    <section className="mi-linear-section">
      <h3 className="mi-linear-section-title">{props.title}</h3>
      {props.children}
    </section>
  );
}

/** Another issue, in a line: a click opens it in its turn. */
function Related(props: { issue: LinearRelatedIssue; prefix?: string; actions: IssueActions }) {
  const { issue } = props;
  return (
    <button
      type="button"
      className="mi-linear-line"
      title={`${issue.title}\n${issue.stateLabel}`}
      onClick={() => props.actions.open(issue.id)}
    >
      {props.prefix ? <span className="mi-linear-line-prefix">{props.prefix}</span> : null}
      <StateMark kind={issue.stateKind} color={issue.stateColor} size={13} />
      <span className="mi-linear-id">{issue.identifier}</span>
      <span className="mi-linear-cut">{issue.title}</span>
    </button>
  );
}

/** A pull request, a design, a link: in the browser. */
function Attachment(props: { attachment: LinearAttachment; actions: IssueActions }) {
  const { attachment } = props;
  return (
    <button
      type="button"
      className="mi-linear-line"
      title={attachment.url}
      onClick={() => props.actions.openLink(attachment.url)}
    >
      <Icon name="link" size={13} w={1.5} className="mi-linear-accent" />
      <span className="mi-linear-cut">{attachment.title}</span>
      {attachment.subtitle ? <span className="mi-linear-line-note mi-linear-cut">{attachment.subtitle}</span> : null}
    </button>
  );
}

function Comment(props: { comment: LinearComment; actions: IssueActions }) {
  const { comment } = props;
  return (
    <article className="mi-linear-comment">
      <Initials initials={comment.author.initials} size={24} />
      <div className="mi-linear-comment-main">
        <header>
          <span className="mi-linear-comment-author mi-linear-cut">{comment.author.name}</span>
          <span className="mi-linear-comment-at">{comment.atLabel}</span>
        </header>
        <LinearText source={comment.body} actions={props.actions} />
      </div>
    </article>
  );
}

const IMAGE = /!\[[^\]]*\]\((https:\/\/[^\s)]+)[^)]*\)/g;

/**
 * Markdown from Linear, drawn as Claude's messages. Its images are Linear's, that the window does
 * not load (its content policy keeps it to its own files): each has its button to the browser.
 */
function LinearText(props: { source: string; actions: IssueActions }) {
  const parts: ReactNode[] = [];
  let at = 0;
  const words = (text: string) => {
    if (text.trim() !== "") parts.push(<Markdown key={parts.length} text={text.trim()} />);
  };
  for (const match of props.source.matchAll(IMAGE)) {
    words(props.source.slice(at, match.index));
    const url = match[1];
    parts.push(
      <Button key={parts.length} size="sm" title={url} onClick={() => props.actions.openLink(url)}>
        <Icon name="photo" size={13} w={1.4} />
        {t("Ouvrir l’image dans le navigateur")}
      </Button>,
    );
    at = match.index + match[0].length;
  }
  words(props.source.slice(at));
  return <div className="mi-linear-text">{parts}</div>;
}
