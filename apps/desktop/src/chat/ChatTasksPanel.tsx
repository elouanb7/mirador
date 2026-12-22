// « Agents et tâches », at the right of the thread in the place of « Images et liens » (the Mac's
// `ChatTasksPanel`): the agents the session started and what it left running in the background,
// those at work first, as Claude Code lists them in its terminal. A click opens one in the same
// panel (ChatTaskContent). Read only: nothing here stops, sends or answers anything. What it reads
// is its own state (tasks.ts): the thread beside it is not drawn again.
import { memo, useCallback, useLayoutEffect, useRef } from "react";
import { api } from "../api";
import { cx } from "../components/cx";
import { Icon, type IconName } from "../components/Icon";
import { Busy } from "../components/Layout";
import { StateGlyph, TaskStateGlyph } from "../components/StatusBadge";
import { t, tk } from "../i18n";
import type { SessionTaskKind, SessionTasksView, SessionTaskView, TasksAtWorkView } from "../types";
import { ChatIconButton, CloseIcon } from "./ChatFind";
import { PanelToggle } from "./ChatPanelToggle";
import { ChatTaskContent } from "./ChatTaskContent";
import { useReading } from "./tasks";

const KINDS: Record<SessionTaskKind, { icon: IconName; label: string }> = {
  agent: { icon: "agent", label: tk("Agent") },
  command: { icon: "terminal", label: tk("Commande") },
  monitor: { icon: "eye", label: tk("Surveillance") },
  other: { icon: "more", label: tk("Tâche") },
};

/** The header's button: how many are at work, with the ring and the accent of « En cours ». */
export function TasksToggle(props: { atWork: TasksAtWorkView | null; on: boolean; onClick: () => void }) {
  const name = t("Agents et tâches");
  const { atWork } = props;
  const working = atWork !== null && atWork.total > 0;
  return (
    <PanelToggle
      name={name}
      icon={<Icon name="agent" size={13} w={1.4} />}
      on={props.on}
      label={working ? `${name}, ${atWork.label}` : name}
      title={working ? `${name}\n${atWork.label}` : name}
      onClick={props.onClick}
    >
      {working ? (
        <span className="mi-chat-tasks-at-work">
          <StateGlyph state="running" />
          {atWork.total}
        </span>
      ) : null}
    </PanelToggle>
  );
}

export function ChatTasksPanel(props: {
  sessionId: string;
  /** On screen: nothing is read otherwise. */
  open: boolean;
  /** The one shown; null for the list. */
  taskId: string | null;
  /** « 3 agents, 1 commande »: another one reads again at once. */
  atWorkLabel: string;
  focusView: boolean;
  onOpenTask: (taskId: string | null) => void;
  onClose: () => void;
}) {
  const { sessionId, open, taskId, atWorkLabel, onOpenTask } = props;
  const { value: tasks, error } = useReading<SessionTasksView>({
    key: sessionId,
    active: open && taskId === null,
    nudge: atWorkLabel,
    read: () => api.tasks(sessionId),
    goesOn: () => true,
  });
  /** Where the list was when one was opened, for « Retour à la liste ». */
  const left = useRef<{ taskId: string; scrollTop: number } | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const openTask = useCallback(
    (id: string) => {
      left.current = { taskId: id, scrollTop: list.current?.scrollTop ?? 0 };
      onOpenTask(id);
    },
    [onOpenTask],
  );
  useLayoutEffect(() => {
    if (taskId !== null || !left.current || !list.current) return;
    list.current.scrollTop = left.current.scrollTop;
    const row = list.current.querySelector<HTMLElement>(`[data-task="${CSS.escape(left.current.taskId)}"]`);
    row?.focus({ preventScroll: true });
    left.current = null;
  }, [taskId]);

  if (taskId !== null) {
    return (
      <ChatTaskContent
        key={`${sessionId}|${taskId}`}
        sessionId={sessionId}
        taskId={taskId}
        listed={tasks?.items.find((task) => task.id === taskId) ?? null}
        open={open}
        atWorkLabel={atWorkLabel}
        focusView={props.focusView}
        onBack={() => onOpenTask(null)}
        onClose={props.onClose}
      />
    );
  }

  const groups = [
    { name: t("En cours"), items: tasks?.items.filter((task) => task.state === "atWork") ?? [] },
    { name: t("Terminés"), items: tasks?.items.filter((task) => task.state !== "atWork") ?? [] },
  ].filter((group) => group.items.length > 0);
  return (
    <aside className="mi-chat-links" aria-label={t("Agents et tâches")}>
      <div className="mi-chat-links-head">
        <div className="mi-chat-links-title">
          <h2>{t("Agents et tâches")}</h2>
          <span />
          <ChatIconButton label={t("Replier le panneau")} onClick={props.onClose}>
            <CloseIcon />
          </ChatIconButton>
        </div>
      </div>
      {tasks === null ? (
        error === null ? (
          <div className="mi-chat-links-note mi-chat-tasks-reading">
            <Busy />
            {t("Lecture de la conversation…")}
          </div>
        ) : (
          <p className="mi-chat-links-note" role="alert">
            {error}
          </p>
        )
      ) : groups.length === 0 ? (
        <p className="mi-chat-links-note">{t("Aucun agent ni tâche dans cette conversation.")}</p>
      ) : (
        <div className="mi-chat-links-list" ref={list}>
          {groups.map((group) => (
            <section key={group.name} className="mi-chat-tasks-group" aria-label={group.name}>
              <h3 className="mi-chat-section">{group.name}</h3>
              {group.items.map((task) => (
                <TaskRow key={task.id} task={task} onOpen={openTask} />
              ))}
            </section>
          ))}
          {tasks.olderLabel !== null ? <p className="mi-chat-tasks-older">{tasks.olderLabel}</p> : null}
        </div>
      )}
    </aside>
  );
}

/**
 * Its kind, what it is for and how long it took; under it what it does now, or its type or command,
 * and how it ended when it did not end well.
 */
const TaskRow = memo(function TaskRow(props: { task: SessionTaskView; onOpen: (taskId: string) => void }) {
  const { task } = props;
  const kind = KINDS[task.kind];
  const atWork = task.state === "atWork";
  // A command nobody described is its own title.
  const isOwnTitle = task.detail === task.title;
  const detail = isOwnTitle ? null : task.detail;
  const now = atWork && task.activity !== null ? task.activity : null;
  const under = now ?? detail;
  return (
    <button
      type="button"
      className="mi-chat-link"
      data-task={task.id}
      title={[task.title, detail, now, task.parentLabel, task.timeLabel].filter(Boolean).join("\n")}
      aria-label={[t(kind.label), task.title, task.stateLabel, under, task.durationLabel, task.parentLabel]
        .filter(Boolean)
        .join(", ")}
      onClick={() => props.onOpen(task.id)}
    >
      <span className="mi-chat-link-icon" aria-hidden="true">
        <Icon name={kind.icon} size={14} w={1.4} />
      </span>
      <span className="mi-chat-link-text">
        <span className="mi-chat-task-line">
          <span className={cx("mi-chat-task-title", isOwnTitle && "is-mono")}>{task.title}</span>
          {task.durationLabel !== null ? <span className="mi-chat-task-time">{task.durationLabel}</span> : null}
        </span>
        {under !== null || !atWork ? (
          <span className="mi-chat-task-line">
            <span className={cx("mi-chat-task-under", now === null && task.kind !== "agent" && "is-mono")}>
              {under}
            </span>
            {atWork ? null : (
              <span className={cx("mi-chat-task-state", `is-${task.state}`)}>
                <TaskStateGlyph state={task.state} />
                {task.state === "done" ? null : task.stateLabel}
              </span>
            )}
          </span>
        ) : null}
        {task.parentLabel !== null ? <span className="mi-chat-task-under">{task.parentLabel}</span> : null}
      </span>
    </button>
  );
});
