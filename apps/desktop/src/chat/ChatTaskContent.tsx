// One of « Agents et tâches », in the side panel: an agent's conversation, in the chat's own thread;
// for the others the command and the end of what it printed. Read only: no composer, no button that
// sends or stops. Read again every 3 s while it is at work (tasks.ts).
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api } from "../api";
import { cx } from "../components/cx";
import { Icon } from "../components/Icon";
import { Busy } from "../components/Layout";
import { TaskStateGlyph } from "../components/StatusBadge";
import { t } from "../i18n";
import type { SessionTaskView, TaskContentView } from "../types";
import { ChatCopyButton, ChatIconButton, CloseIcon } from "./ChatFind";
import { ChatThread } from "./ChatThread";
import { MESSAGE_PAGE } from "./model";
import { useReading } from "./tasks";

export function ChatTaskContent(props: {
  sessionId: string;
  taskId: string;
  /** As the list had it, until its content is read. */
  listed: SessionTaskView | null;
  open: boolean;
  atWorkLabel: string;
  focusView: boolean;
  onBack: () => void;
  onClose: () => void;
}) {
  const { sessionId, taskId } = props;
  const [limit, setLimit] = useState(MESSAGE_PAGE);
  const { value, error } = useReading<{ content: TaskContentView; limit: number }>({
    key: `${sessionId}|${taskId}`,
    active: props.open,
    nudge: `${limit}|${props.atWorkLabel}`,
    read: async () => ({ content: await api.taskContent(sessionId, taskId, limit), limit }),
    goesOn: ({ content }) => content.task.state === "atWork",
  });
  const content = value?.content ?? null;
  const task = content?.task ?? props.listed;

  // The row clicked is gone: the keyboard goes on from « Retour à la liste ».
  const head = useRef<HTMLDivElement>(null);
  useEffect(() => head.current?.querySelector("button")?.focus({ preventScroll: true }), []);

  const isAgent = task?.kind === "agent";
  const about = task === null ? [] : [isAgent ? task.detail : null, task.parentLabel].filter(Boolean);
  return (
    <aside className="mi-chat-links" aria-label={task?.title ?? t("Agents et tâches")}>
      <div className="mi-chat-links-head mi-chat-task-head" ref={head}>
        <div className="mi-chat-links-title">
          <ChatIconButton label={t("Retour à la liste")} onClick={props.onBack}>
            <Icon name="back" size={13} w={1.5} />
          </ChatIconButton>
          <h2 title={task?.title}>{task?.title}</h2>
          <ChatIconButton label={t("Replier le panneau")} onClick={props.onClose}>
            <CloseIcon />
          </ChatIconButton>
        </div>
        {task ? (
          <div className="mi-chat-task-about">
            <p>
              <TaskStateGlyph state={task.state} />
              <span>{[task.timeLabel, task.tokensLabel].filter(Boolean).join(" · ")}</span>
            </p>
            {about.length > 0 ? <p className="is-quiet">{about.join(" · ")}</p> : null}
          </div>
        ) : null}
      </div>
      {content === null ? (
        error === null ? (
          <div className="mi-chat-links-note mi-chat-tasks-reading">
            <Busy />
            {t("Lecture…")}
          </div>
        ) : (
          <p className="mi-chat-links-note" role="alert">
            {error}
          </p>
        )
      ) : content.task.kind !== "agent" ? (
        <TaskOutput content={content} />
      ) : content.messages.length === 0 ? (
        <p className="mi-chat-links-note">{t("Aucun message pour l’instant")}</p>
      ) : (
        <div className="mi-chat-task-thread">
          <ChatThread
            sessionId={`${sessionId}|${taskId}`}
            messages={content.messages}
            // As many as asked: older ones may be left.
            canLoadOlder={value !== null && content.messages.length >= value.limit}
            onLoadOlder={() => {
              if (value !== null && limit <= value.limit) setLimit(limit + MESSAGE_PAGE);
            }}
            runningLine={content.task.state === "atWork" ? t("Claude travaille…") : null}
            focusView={props.focusView}
          />
        </div>
      )}
    </aside>
  );
}

/** « Commande », then « Sortie »: the end of it, or the words in its place. */
function TaskOutput(props: { content: TaskContentView }) {
  const { task, command, output, outputNote } = props.content;
  return (
    <div className="mi-chat-task-body">
      {command !== null ? <CommandBlock command={command} /> : null}
      <section className="mi-chat-task-output" aria-label={t("Sortie")}>
        <div className="mi-chat-task-label">
          <h3>{t("Sortie")}</h3>
          {task.state === "failed" ? <span className="mi-chat-exit is-error">{task.stateLabel}</span> : null}
          {output !== "" ? <ChatCopyButton label={t("Copier la sortie")} text={output} /> : null}
        </div>
        {outputNote !== null ? <p className="mi-chat-task-note">{outputNote}</p> : null}
        {output !== "" ? <OutputBlock text={output} /> : null}
      </section>
    </div>
  );
}

/** The whole command, its first lines when it is long. */
function CommandBlock(props: { command: string }) {
  const [isLong, setIsLong] = useState(false);
  const [unfolded, setUnfolded] = useState(false);
  const box = useRef<HTMLPreElement>(null);
  // Long as it wraps: measured, and again when the panel's width changes.
  useLayoutEffect(() => {
    const element = box.current;
    if (!element || unfolded) return undefined;
    const measure = () => setIsLong(element.scrollHeight > element.clientHeight + 1);
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [props.command, unfolded]);
  return (
    <section className="mi-chat-task-command" aria-label={t("Commande")}>
      <div className="mi-chat-task-label">
        <h3>{t("Commande")}</h3>
        <ChatCopyButton label={t("Copier la commande")} text={props.command} />
      </div>
      <div className="mi-chat-task-block">
        <pre ref={box} className={cx(!unfolded && "is-folded")}>
          {props.command}
        </pre>
        {isLong ? (
          <button
            type="button"
            className="mi-chat-card-foot"
            aria-expanded={unfolded}
            onClick={() => setUnfolded(!unfolded)}
          >
            {unfolded ? t("Réduire") : t("Voir plus")}
          </button>
        ) : null}
      </div>
    </section>
  );
}

/** Stays at the end as lines come, unless the user scrolled up to read. */
function OutputBlock(props: { text: string }) {
  const box = useRef<HTMLPreElement>(null);
  const atEnd = useRef(true);
  useLayoutEffect(() => {
    const element = box.current;
    if (!element) return undefined;
    const follow = () => {
      if (atEnd.current) element.scrollTop = element.scrollHeight;
    };
    follow();
    const observer = new ResizeObserver(follow);
    observer.observe(element);
    return () => observer.disconnect();
  }, [props.text]);
  return (
    <div className="mi-chat-task-block">
      <pre
        ref={box}
        // The keyboard scrolls it too.
        tabIndex={0}
        aria-label={t("Sortie")}
        onScroll={(event) => {
          const { scrollTop, clientHeight, scrollHeight } = event.currentTarget;
          atEnd.current = scrollTop + clientHeight >= scrollHeight - 24;
        }}
      >
        {props.text}
      </pre>
    </div>
  );
}
