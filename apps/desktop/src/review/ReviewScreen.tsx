// « À relire »: the finished tasks on the left; the chosen one on the right, with what was asked, what
// the agent says it did, the checks with their real result, each file's changes, then « Publier »
// when it was done in a copy (the Mac's `ReviewScreen`). A comment on a line becomes a message the
// user reads again and sends: nothing goes from here on its own.
import { useEffect, useRef, useState } from "react";
import { api, errorText } from "../api";
import { Button } from "../components/Button";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { MenuButton } from "../components/Menu";
import { PageBar } from "../components/PageBar";
import { Panel } from "../components/Tower";
import { t, tn } from "../i18n";
import type { Shell } from "../shell";
import type { SessionView } from "../types";
import { reviewApi } from "./api";
import { CheckGlyph, DiffCounts } from "./parts";
import {
  cancelPublish,
  mergePullRequest,
  publish,
  readPublication,
  readPullRequest,
  receiveText,
  removeMergedCopy,
} from "./publish";
import { holdsTask } from "./publishing";
import { PublishSection, type PublishActions } from "./PublishSection";
import type { FileOpener } from "./ReviewFiles";
import { ReviewSheet } from "./ReviewSheet";
import {
  changePublishing,
  comment,
  readSheet,
  readSummaries,
  scopeOf,
  setNotes,
  updateReview,
  useReviewState,
  type ReviewNote,
} from "./state";
import type { ReviewSummaryView } from "./types";
import "../styles/review.css";

/** Between two readings of the copy, then of its pull request (every fourth). */
const READ_INTERVAL = 15_000;
const PUBLISH_ID = "publier";

export function ReviewScreen(props: { shell: Shell }) {
  const { shell } = props;
  const review = useReviewState();
  const writesIssues = useWritesIssues();

  // What is to review, and what the user started there: a comment never disappears with its task,
  // nor a publication under way.
  const sessions = shell.state.snapshot.sessions.filter(
    (s) => s.state === "review" || review.notes[s.sessionId] !== undefined || holdsTask(review.publishing[s.sessionId]),
  );
  const session = sessions.find((s) => s.sessionId === review.selected) ?? sessions.at(0) ?? null;
  const sessionId = session?.sessionId ?? null;
  const scope = session ? scopeOf(session, review.scope) : "lastRequest";
  const latest = useRef(session);
  latest.current = session;

  // The task being read stays, whatever arrives above it in the list.
  useEffect(() => updateReview({ selected: sessionId }), [sessionId]);

  const activity = session?.lastActivityAt ?? 0;
  useEffect(() => {
    if (sessionId === null) return;
    void readSheet({ sessionId, scope, lastActivityAt: activity }).then(() => {
      if (latest.current?.sessionId === sessionId) receiveText(latest.current);
    });
  }, [sessionId, scope, activity]);

  const inCopy = session?.inCopy ?? false;
  useEffect(() => {
    if (sessionId === null || !inCopy) return undefined;
    let isOver = false;
    let next: number | undefined;
    const read = async (round: number) => {
      await readPublication(sessionId);
      if (isOver) return;
      if (latest.current?.sessionId === sessionId) receiveText(latest.current);
      if (round % 4 === 0) await readPullRequest(sessionId);
      if (!isOver) next = window.setTimeout(() => void read(round + 1), READ_INTERVAL);
    };
    void read(0);
    return () => {
      isOver = true;
      window.clearTimeout(next);
    };
  }, [sessionId, activity, inCopy]);

  const listed = sessions.map((s) => `${s.sessionId} ${s.lastActivityAt}`).join("\n");
  const listedNow = useRef(sessions);
  listedNow.current = sessions;
  useEffect(() => {
    let isOver = false;
    void readSummaries(listedNow.current, () => isOver);
    return () => {
      isOver = true;
    };
  }, [listed]);

  // Another task is read from its start.
  const top = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // Braces: a browser may answer a promise here, that React would take for the clean-up.
    top.current?.scrollIntoView({ block: "start" });
  }, [sessionId]);

  if (!session) {
    return (
      <>
        <PageBar title={t("À relire")} />
        <div className="mi-content">
          <Panel className="mi-panel-row">
            <div className="mi-panel-text">
              <div className="mi-panel-title">{t("Rien à relire")}</div>
              <div className="mi-panel-sub">
                {t(
                  "Les tâches terminées arrivent ici : la demande, le compte rendu, les vérifications et les fichiers modifiés.",
                )}
              </div>
            </div>
          </Panel>
        </div>
      </>
    );
  }

  const isShown = review.shown?.sessionId === session.sessionId && review.shown.scope === scope;
  const sheet = isShown ? review.sheet : null;
  const notes = review.notes[session.sessionId] ?? [];
  const publishing = review.publishing[session.sessionId];
  const isAsking = publishing?.askedAt != null && session.state === "running";
  const select = (id: string) => updateReview({ selected: id });

  const opener: FileOpener | null = sheet?.editor
    ? {
        editor: sheet.editor,
        open: (file, line) => {
          // A removed line is no longer in the file: only its place is.
          const text = line && line.kind !== "removed" ? line.text : null;
          reviewApi.openFile(session.sessionId, file.path, line?.position ?? null, text).catch(shell.fail);
        },
      }
    : null;

  const markRead = () => {
    const index = sessions.indexOf(session);
    updateReview({ selected: sessions.at(index + 1)?.sessionId ?? null });
    if (publishing) changePublishing(session.sessionId, () => ({ askedAt: null }));
    api.markSessionRead(session.sessionId).catch(shell.fail);
  };

  /** The comments as a draft in the conversation when it takes messages, else in a new one in its
   * workspace, with what the work was about. */
  const writeMessage = () => {
    const isHere = shell.canReceiveMessage(session.sessionId);
    const request = isHere ? null : (sheet?.firstRequest ?? sheet?.request ?? null);
    reviewApi
      .commentsMessage(notes.map(comment), request)
      .then((draft) => {
        // They are in the composer now.
        setNotes(session.sessionId, []);
        if (isHere) shell.writeIn(session.sessionId, draft);
        else shell.startTask({ workspaceId: session.workspaceId, draft });
      })
      .catch(shell.fail);
  };

  const writeIssue = () => {
    reviewApi
      .issueDraft(notes.map(comment), session.label, sheet?.firstRequest ?? sheet?.request ?? null)
      .then((draft) => shell.newIssue({ ...draft, workspaceId: session.workspaceId }))
      .catch(shell.fail);
  };

  const askText = () => {
    const base = publishing?.copy?.base;
    if (base === undefined) return;
    reviewApi
      .textRequest(base)
      .then((message) => {
        changePublishing(session.sessionId, () => ({ askedAt: session.lastActivityAt, hasNoText: false, error: null }));
        shell.writeIn(session.sessionId, message);
      })
      .catch((error: unknown) => changePublishing(session.sessionId, () => ({ error: errorText(error) })));
  };

  const publishActions: PublishActions = {
    edit: (draft) => changePublishing(session.sessionId, () => ({ draft })),
    publish: (choice) => void publish(choice, session.sessionId),
    cancel: () => cancelPublish(session.sessionId),
    askText: shell.canReceiveMessage(session.sessionId) ? askText : null,
    openConversation: () => shell.openConversation(session.sessionId),
    // Asked each time: it cannot be undone from Mirador.
    merge: (merge) =>
      shell.confirm({
        title: merge.question,
        message: merge.detail,
        action: t("Fusionner"),
        destructive: false,
        run: () => void mergePullRequest(merge, session.sessionId),
      }),
    removeCopy: () => void removeMergedCopy(session),
  };

  return (
    <>
      <PageBar title={t("À relire")} />
      <div className="mi-review" ref={top}>
        <div className="mi-review-list">
          {sessions.map((s) => (
            <TaskRow
              key={s.sessionId}
              session={s}
              summary={review.summaries[s.sessionId]}
              selected={s === session}
              onSelect={() => select(s.sessionId)}
            />
          ))}
        </div>
        <div className="mi-review-page">
          <TaskMenu sessions={sessions} session={session} summaries={review.summaries} onSelect={select} />
          <div className="mi-review-detail" key={session.sessionId}>
            <TaskHeader
              session={session}
              // Known at once for a copy: a button that comes late may wrap the title, and move all
              // that is under it.
              canPublish={publishing ? publishing.copy != null : session.inCopy}
              canMarkRead={session.state === "review" || publishing?.askedAt != null}
              onOpenConversation={publishActions.openConversation}
              onMarkRead={markRead}
            />
            {sheet ? (
              <ReviewSheet
                sheet={sheet}
                scope={scope}
                inCopy={session.inCopy}
                notes={notes}
                opener={opener}
                onScope={(picked) => updateReview({ scope: picked })}
                onNotes={(next) => setNotes(session.sessionId, next)}
              />
            ) : (
              <div className="mi-muted">{(isShown ? review.error : null) ?? t("Lecture de la conversation…")}</div>
            )}
            {publishing ? (
              <PublishSection
                id={PUBLISH_ID}
                state={publishing}
                isHosted={session.hosted}
                isAsking={isAsking}
                actions={publishActions}
              />
            ) : null}
          </div>
          {notes.length > 0 ? (
            <NotesBar
              notes={notes}
              takesMessages={shell.canReceiveMessage(session.sessionId)}
              onWriteIssue={writesIssues ? writeIssue : null}
              onWriteMessage={writeMessage}
            />
          ) : null}
        </div>
      </div>
    </>
  );
}

/** « Créer une issue » : only with a Linear key. */
function useWritesIssues(): boolean {
  const [writes, setWrites] = useState(false);
  useEffect(() => {
    reviewApi
      .writesIssues()
      .then(setWrites)
      .catch(() => undefined);
  }, []);
  return writes;
}

function TaskRow(props: {
  session: SessionView;
  /** Undefined until it is read. */
  summary: ReviewSummaryView | undefined;
  selected: boolean;
  onSelect: () => void;
}) {
  const { session, summary } = props;
  return (
    <button
      type="button"
      className={cx("mi-review-task", props.selected && "is-selected")}
      aria-current={props.selected || undefined}
      onClick={props.onSelect}
    >
      <span className="mi-review-task-title">{session.label}</span>
      <span className="mi-review-task-time">{session.lastActivityLabel}</span>
      {summary ? (
        <span className="mi-review-task-work">
          <span className="mi-ellipsis">{summary.filesLabel}</span>
          <DiffCounts added={summary.added} removed={summary.removed} />
          <span className="mi-spacer" />
          {summary.checks && summary.checksLabel ? (
            <CheckGlyph result={summary.checks} label={t("Vérifications : {0}", summary.checksLabel)} />
          ) : null}
        </span>
      ) : null}
    </button>
  );
}

/** The list as a menu, in a narrow window. One task needs none. */
function TaskMenu(props: {
  sessions: SessionView[];
  session: SessionView;
  summaries: Readonly<Record<string, ReviewSummaryView>>;
  onSelect: (sessionId: string) => void;
}) {
  const { sessions, session } = props;
  if (sessions.length < 2) return null;
  return (
    <div className="mi-review-menu">
      <MenuButton
        items={sessions.map((s) => ({
          label: s.label,
          detail: [s.lastActivityLabel, props.summaries[s.sessionId]?.filesLabel].filter(Boolean).join(" · "),
          checked: s === session,
          onSelect: () => props.onSelect(s.sessionId),
        }))}
        trigger={(_open, toggle) => (
          <Button size="sm" onClick={toggle}>
            {t("Tâche {0} sur {1}", sessions.indexOf(session) + 1, sessions.length)}
            <span className="mi-review-chevron is-open">
              <Icon name="chevron" size={11} w={1.9} />
            </span>
          </Button>
        )}
      />
    </div>
  );
}

function TaskHeader(props: {
  session: SessionView;
  /** The task was done in a copy. */
  canPublish: boolean;
  canMarkRead: boolean;
  onOpenConversation: () => void;
  onMarkRead: () => void;
}) {
  const { session } = props;
  const goToPublish = () => {
    const isStill = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    document.getElementById(PUBLISH_ID)?.scrollIntoView({ block: "start", behavior: isStill ? "auto" : "smooth" });
  };
  return (
    <div className="mi-review-head">
      <div className="mi-review-head-words">
        <h2 className="mi-review-title">{session.label}</h2>
        <div className="mi-review-where">
          <span className="mi-ellipsis" title={session.folder}>
            {session.folder}
          </span>
          <span>· {session.lastActivityLabel}</span>
        </div>
      </div>
      <div className="mi-review-head-buttons">
        <Button size="sm" onClick={props.onOpenConversation}>
          {t("Ouvrir la conversation")}
        </Button>
        {props.canPublish ? (
          <Button size="sm" title={t("Aller au commit et à la pull request, sous les fichiers")} onClick={goToPublish}>
            {t("Publier")}
          </Button>
        ) : null}
        {props.canMarkRead ? (
          <Button size="sm" variant="accent" onClick={props.onMarkRead}>
            {t("Marquer comme relu")}
          </Button>
        ) : null}
      </div>
    </div>
  );
}

/** The comments waiting, and the message they make: the chat opens with it, nothing is sent. */
function NotesBar(props: {
  notes: ReviewNote[];
  takesMessages: boolean;
  /** Null without a Linear key. */
  onWriteIssue: (() => void) | null;
  onWriteMessage: () => void;
}) {
  const { notes } = props;
  return (
    <div className="mi-review-bar">
      <div className="mi-panel-text">
        <div>{tn(notes.length, "{0} commentaire", "{0} commentaires")}</div>
        <div className="mi-panel-sub">
          {props.takesMessages
            ? t("Réunis en un message dans la conversation, que tu relis et envoies.")
            : t("Cette conversation ne reçoit pas de message : il s’ouvrira dans une nouvelle, sans être envoyé.")}
        </div>
      </div>
      <div className="mi-review-head-buttons">
        {props.onWriteIssue ? (
          <Button
            size="sm"
            title={t("Réunir les commentaires dans une issue Linear, à relire avant de la créer. Ils restent ici.")}
            onClick={props.onWriteIssue}
          >
            {t("Créer une issue")}
          </Button>
        ) : null}
        <Button size="sm" variant="accent" onClick={props.onWriteMessage}>
          {t("Préparer le message")}
        </Button>
      </div>
    </div>
  );
}
