// « En cours » of a project's STATUS.md (the Mac's `TaskProgress.swift`): the task Claude works
// on, a thin gauge in `run` (the accent: what runs; never orange), « 3/7 », and its checklist.
// Static: the gauge moves when Claude ticks a box (the core watches the file of a workspace at
// work), nothing loops.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { api } from "../api";
import { Inline } from "../chat/markdown";
import { currentLanguage, t, tn } from "../i18n";
import type { TaskProgressView, TaskStepView, WorkspaceView } from "../types";
import { cx } from "./cx";
import "../styles/task-progress.css";

/** The task under way most recently written to, when it has steps to count: the compact gauge. */
export function compactTask(workspace: WorkspaceView): TaskProgressView | null {
  const task = workspace.taskProgress ?? workspace.projectStatus?.tasks[0] ?? null;
  return task && task.totalCount > 0 ? task : null;
}

function percent(task: TaskProgressView): number {
  if (task.totalCount === 0) return 0;
  return Math.min(Math.max((task.doneCount / task.totalCount) * 100, 0), 100);
}

/** A 4 px track and its share in `run`. */
export function TaskProgressBar(props: { task: TaskProgressView; className?: string }) {
  return (
    <span className={cx("mi-task-bar", props.className)} aria-hidden="true">
      <span className="mi-task-bar-fill" style={{ width: `${percent(props.task)}%` }} />
    </span>
  );
}

/** The compact gauge and « 3/7 », the task on hover: a workspace's row, a folded folder. */
export function TaskProgressBadge(props: { task: TaskProgressView; note?: string | null; others?: number }) {
  const words = [props.task.summaryLabel, props.note].filter(Boolean).join("\n");
  const others = props.others ?? 0;
  return (
    <span className="mi-task-badge" title={words} role="img" aria-label={t("Tâche en cours : {0}", words)}>
      <TaskProgressBar task={props.task} />
      <span className="mi-task-count">{props.task.progressLabel}</span>
      {others > 0 ? <span className="mi-task-others">+{others}</span> : null}
    </span>
  );
}

/**
 * « En cours » at the head of « État du projet », on a workspace's page: one per task, with the
 * name of the session that writes it, a click on which opens its conversation.
 */
export function TaskProgressBlock(props: { task: TaskProgressView; onOpenSession?: (sessionId: string) => void }) {
  return (
    <div className="mi-task-block" role="group" aria-label={t("Tâche en cours")}>
      <TaskProgressContent task={props.task} onOpenSession={props.onOpenSession} />
    </div>
  );
}

/** « En cours » (and the session that writes the task), the task and « 3/7 », the gauge, then each step. */
function TaskProgressContent(props: { task: TaskProgressView; onOpenSession?: (sessionId: string) => void }) {
  const { task, onOpenSession } = props;
  const sessionId = task.sessionId;
  return (
    <>
      <div className="mi-task-head">
        <span className="mi-task-overline-row">
          <span className="mi-task-overline">{t("En cours")}</span>
          {sessionId && task.sessionName ? (
            <>
              <span className="mi-task-dot" aria-hidden="true">
                ·
              </span>
              {onOpenSession ? (
                <button
                  type="button"
                  className="mi-task-session"
                  title={t("Ouvrir la conversation dans le chat")}
                  aria-label={t("Session {0} : ouvrir la conversation dans le chat", task.sessionName)}
                  onClick={() => onOpenSession(sessionId)}
                >
                  <SessionGlyph />
                  <span className="mi-task-session-name">{task.sessionName}</span>
                </button>
              ) : (
                <span className="mi-task-session is-static">
                  <SessionGlyph />
                  <span className="mi-task-session-name">{task.sessionName}</span>
                </span>
              )}
            </>
          ) : null}
        </span>
        <div className="mi-task-title-row">
          {task.title ? (
            <span className="mi-task-title">
              <Inline source={task.title} />
            </span>
          ) : null}
          {task.totalCount > 0 ? (
            <span className="mi-task-count" aria-label={task.summaryLabel}>
              {task.progressLabel}
            </span>
          ) : null}
        </div>
      </div>
      {task.totalCount > 0 ? (
        <>
          <TaskProgressBar task={task} className="is-wide" />
          <ul className="mi-task-steps">
            {task.steps.map((step, index) => (
              <TaskStep key={index} step={step} />
            ))}
          </ul>
        </>
      ) : (
        <p className="mi-task-empty">{t("Aucune étape listée.")}</p>
      )}
    </>
  );
}

/** A speech bubble, the session's conversation (SF Symbols' `bubble.left`). */
function SessionGlyph() {
  return (
    <svg className="mi-task-session-glyph" width="11" height="11" viewBox="0 0 12 12" fill="none" aria-hidden="true">
      <path
        d="M2.5 2h7A1.5 1.5 0 0 1 11 3.5v4A1.5 1.5 0 0 1 9.5 9H5.2L3 10.8V9h-.5A1.5 1.5 0 0 1 1 7.5v-4A1.5 1.5 0 0 1 2.5 2z"
        stroke="currentColor"
        strokeWidth="1.1"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** A step: a ring, the dotted ring of « En cours » for the one under way, a tick once done. */
function TaskStep(props: { step: TaskStepView }) {
  const { step } = props;
  return (
    <li className={cx("mi-task-step", step.done && "is-done", step.current && "is-current")}>
      <svg className="mi-task-step-mark" width="13" height="13" viewBox="0 0 14 14" fill="none" aria-hidden="true">
        {step.done ? (
          <>
            <circle cx="7" cy="7" r="6" fill="currentColor" />
            <path
              d="M4.3 7.2l1.8 1.8 3.6-4"
              stroke="var(--card)"
              strokeWidth="1.6"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </>
        ) : step.current ? (
          <circle cx="7" cy="7" r="5.5" stroke="currentColor" strokeWidth="1.5" strokeDasharray="1.6 2.2" />
        ) : (
          <circle cx="7" cy="7" r="5.5" stroke="currentColor" strokeWidth="1.2" />
        )}
      </svg>
      <span className="mi-task-step-text">
        <Inline source={step.text} />
      </span>
      <span className="mi-task-step-state">
        {step.done ? t(", fait") : step.current ? t(", en cours") : t(", à faire")}
      </span>
    </li>
  );
}

const POPOVER_WIDTH = 340;
const MARGIN = 8;

/**
 * The compact gauge in a conversation's header and a workspace's row: a click shows the checklist
 * in a bubble. Several sections show the first one's gauge and « +1 »; the bubble lists them all.
 * In a row (`inRow`), the click stays on the gauge: the row behind it does not open.
 */
export function TaskProgressButton(props: { tasks: TaskProgressView[]; inRow?: boolean }) {
  const { tasks, inRow } = props;
  const task = tasks[0];
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const popover = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);

  // Under the gauge, its left edge on the gauge's, kept inside the window.
  useLayoutEffect(() => {
    if (!open || !button.current) {
      setPosition(null);
      return;
    }
    const anchor = button.current.getBoundingClientRect();
    const height = popover.current?.offsetHeight ?? 0;
    const left = Math.min(Math.max(MARGIN, anchor.left), window.innerWidth - POPOVER_WIDTH - MARGIN);
    const below = anchor.bottom + 6;
    const top = below + height > window.innerHeight - MARGIN ? Math.max(MARGIN, anchor.top - 6 - height) : below;
    setPosition({ top, left });
  }, [open, tasks]);

  // A click elsewhere, Escape, a scroll or a resize closes it.
  useEffect(() => {
    if (!open) return undefined;
    const outside = (event: MouseEvent) => {
      const target = event.target as Node;
      if (!button.current?.contains(target) && !popover.current?.contains(target)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    const close = (event: Event) => {
      if (!popover.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", outside);
    window.addEventListener("keydown", escape);
    window.addEventListener("scroll", close, true);
    window.addEventListener("resize", close);
    return () => {
      window.removeEventListener("mousedown", outside);
      window.removeEventListener("keydown", escape);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close);
    };
  }, [open]);

  if (!task) return null;
  const words = tasks.map((t) => t.summaryLabel).join("\n");
  return (
    <>
      <button
        ref={button}
        type="button"
        className={cx("mi-task-button", inRow && "is-in-row", open && "is-open")}
        title={words}
        aria-label={tn(
          tasks.length,
          "Tâche en cours : {1}. Affiche les étapes",
          "Tâches en cours : {1}. Affiche les étapes",
          words,
        )}
        aria-expanded={open}
        onClick={(event) => {
          event.stopPropagation();
          setOpen(!open);
        }}
        onKeyDown={(event) => event.stopPropagation()}
      >
        <TaskProgressBar task={task} />
        <span className="mi-task-count">{task.progressLabel}</span>
        {tasks.length > 1 ? <span className="mi-task-others">+{tasks.length - 1}</span> : null}
      </button>
      {open
        ? createPortal(
            <div
              ref={popover}
              className="mi-root mi-popover mi-task-pop"
              role="dialog"
              aria-label={t("Tâche en cours")}
              // React carries a portal's events to the row behind the gauge: they stop here.
              onClick={(event) => event.stopPropagation()}
              onKeyDown={(event) => event.stopPropagation()}
              style={{
                width: POPOVER_WIDTH,
                top: position?.top ?? 0,
                left: position?.left ?? 0,
                visibility: position ? "visible" : "hidden",
              }}
            >
              {tasks.map((t, index) => (
                <div key={index} className="mi-task-pop-item">
                  <TaskProgressContent task={t} />
                </div>
              ))}
            </div>,
            document.body,
          )
        : null}
    </>
  );
}

/**
 * The STATUS.md sections a session writes (else the only one nobody is known to write), asked of
 * the core again when the workspace's files or their sessions change.
 */
export function useSessionTasks(
  workspace: WorkspaceView | null,
  sessionId: string | null,
  folder: string | null,
): TaskProgressView[] {
  const [tasks, setTasks] = useState<TaskProgressView[]>([]);
  // What the core read of the workspace's STATUS.md, and who writes each section: a new value asks again.
  const key = workspace
    ? JSON.stringify([
        workspace.id,
        sessionId,
        folder,
        // Its labels are the core's words: asked again in a new language.
        currentLanguage(),
        workspace.taskProgress,
        workspace.folderStatuses.map((f) => [
          f.folder,
          f.status.updatedAt,
          f.status.tasks.map((t) => [t.title, t.sessionId, t.doneCount]),
        ]),
      ])
    : null;
  useEffect(() => {
    if (!workspace || sessionId === null || folder === null || !compactTask(workspace)) {
      setTasks([]);
      return undefined;
    }
    let current = true;
    api
      .sessionTasks(workspace.id, sessionId, folder)
      .then((next) => {
        if (current) setTasks(next);
      })
      .catch(() => {
        if (current) setTasks([]);
      });
    return () => {
      current = false;
    };
    // The key holds the workspace's tasks, their sessions and its files.
  }, [key]);
  return tasks;
}
