// « File de tâches » on a workspace's page (the Mac's TaskQueue): the tasks written ahead for it, in
// order, each with its launch, then a field to add one. Nothing starts without « Lancer ».
import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Button } from "../components/Button";
import { Icon, type IconName } from "../components/Icon";
import { usePointerMenu } from "../components/PointerMenu";
import { ControlSection, Panel } from "../components/Tower";
import { t } from "../i18n";
import type { Shell } from "../shell";
import type { WorkspaceView } from "../types";
import { queueTask, wrapUpApi } from "./api";
import { launchTask, reloadQueue, useLaunchingTasks, useQueuedTasks } from "./hooks";
import type { QueuedTaskView } from "./types";
import "../styles/wrapup.css";

/** A task quoted in the question that removes it: past this, its start says which one it is. */
const QUOTED = 300;

export function TaskQueueSection(props: {
  shell: Shell;
  workspace: WorkspaceView;
  /** What goes under the field, in the same panel (the Linear issues to launch). */
  children?: ReactNode;
}) {
  const { shell, workspace } = props;
  const tasks = useQueuedTasks(shell.state).filter((task) => task.workspaceId === workspace.id);
  const launching = useLaunchingTasks();
  const [editing, setEditing] = useState<number | null>(null);

  /** True once done; else the core's sentence shows, and what was typed stays. */
  const change = async (call: Promise<void>): Promise<boolean> => {
    try {
      await call;
      await reloadQueue();
      return true;
    } catch (error) {
      shell.fail(error);
      return false;
    }
  };
  const askRemove = (task: QueuedTaskView) =>
    shell.confirm({
      title: t("Retirer cette tâche de la file ?"),
      message: task.text.length > QUOTED ? `${task.text.slice(0, QUOTED).trimEnd()}…` : task.text,
      action: t("Retirer"),
      destructive: true,
      run: () => void change(wrapUpApi.removeQueuedTask(task.id)),
    });
  const launchHelp = shell.state.settings?.hostedSessions
    ? t("Une session démarre dans Mirador, la tâche pour premier message")
    : t("{0} s’ouvre avec la tâche pré-remplie", workspace.launchEditorName);

  return (
    <ControlSection
      id="file"
      title={t("File de tâches")}
      count={tasks.length > 0 ? tasks.length : null}
      trailing={tasks.length > 0 ? t("Chaque tâche se lance d’un clic") : null}
    >
      <Panel className="mi-tasks">
        {tasks.map((task, index) =>
          editing === task.id ? (
            <QueueField
              key={task.id}
              initial={task.text}
              placeholder={t("Tâche")}
              action={t("Enregistrer")}
              onCommit={async (text) => {
                const kept = await change(wrapUpApi.editQueuedTask(task.id, text));
                if (kept) setEditing(null);
                return kept;
              }}
              onCancel={() => setEditing(null)}
            />
          ) : (
            <QueuedTaskRow
              key={task.id}
              task={task}
              index={index}
              count={tasks.length}
              launching={launching.includes(task.id)}
              launchHelp={launchHelp}
              onLaunch={() => void launchTask(shell, task)}
              onMove={(to) => change(wrapUpApi.moveQueuedTask(task.id, to))}
              onEdit={() => setEditing(task.id)}
              onRemove={() => askRemove(task)}
            />
          ),
        )}
        <QueueField
          placeholder={
            tasks.length === 0 ? t("Ajouter une tâche à faire ensuite dans ce projet") : t("Ajouter une tâche")
          }
          action={t("Ajouter")}
          onCommit={(text) => change(queueTask(workspace.id, text))}
        />
        {props.children}
      </Panel>
    </ControlSection>
  );
}

/** A queued task: its place, its text, « Lancer » and what orders or changes it. */
function QueuedTaskRow(props: {
  task: QueuedTaskView;
  index: number;
  count: number;
  launching: boolean;
  launchHelp: string;
  onLaunch: () => void;
  onMove: (index: number) => Promise<unknown>;
  onEdit: () => void;
  onRemove: () => void;
}) {
  const { task, index, count, launching } = props;
  const pointerMenu = usePointerMenu();
  const isFirst = index === 0;
  const isLast = index + 1 === count;
  /** The keyboard stays on the arrow: the browser loses it when the row is put elsewhere. */
  const move = async (to: number, arrow?: HTMLButtonElement) => {
    await props.onMove(to);
    requestAnimationFrame(() => arrow?.focus());
  };
  const tools: Array<{ icon: IconName; label: string; disabled?: boolean; run: (button?: HTMLButtonElement) => void }> =
    [
      { icon: "up", label: t("Monter"), disabled: isFirst, run: (button) => void move(index - 1, button) },
      { icon: "down", label: t("Descendre"), disabled: isLast, run: (button) => void move(index + 1, button) },
      { icon: "pencil", label: t("Modifier"), run: props.onEdit },
      { icon: "trash", label: t("Retirer de la file"), run: props.onRemove },
    ];
  const items = tools.map(({ label, disabled, run }) => ({ label, disabled, onSelect: () => run() }));
  return (
    <div
      className="mi-tasks-row"
      onContextMenu={(event) =>
        pointerMenu.open(event, [
          { label: t("Lancer"), disabled: launching, onSelect: props.onLaunch },
          "rule",
          { label: t("Placer en premier"), disabled: isFirst, onSelect: () => void move(0) },
          ...items.slice(0, 2),
          "rule",
          ...items.slice(2),
        ])
      }
    >
      <span className="mi-tasks-place" role="img" aria-label={t("Tâche {0} sur {1}", index + 1, count)}>
        {index + 1}
      </span>
      <span className="mi-tasks-text" title={task.text}>
        {task.text}
      </span>
      {/* Always there for the keyboard, drawn under the pointer. */}
      <span className="mi-tasks-tools">
        {tools.map((tool) => (
          <button
            key={tool.icon}
            type="button"
            className="mi-icon-btn"
            title={tool.label}
            aria-label={tool.label}
            disabled={tool.disabled}
            onClick={(event) => tool.run(event.currentTarget)}
          >
            <Icon name={tool.icon} size={13} />
          </button>
        ))}
      </span>
      <Button size="sm" disabled={launching} title={props.launchHelp} onClick={props.onLaunch}>
        {launching ? t("Ouverture…") : t("Lancer")}
      </Button>
      {pointerMenu.menu}
    </div>
  );
}

/**
 * A task being written, new or edited: ↩ keeps it, ⇧↩ (or Alt ↩) goes to the next line, Échap leaves
 * an edit.
 */
function QueueField(props: {
  initial?: string;
  placeholder: string;
  action: string;
  /** True once the task is kept. */
  onCommit: (text: string) => Promise<boolean>;
  /** Missing: the field stays, empty again once the task is kept (a new task). */
  onCancel?: () => void;
}) {
  const { onCancel } = props;
  const [text, setText] = useState(props.initial ?? "");
  const field = useRef<HTMLTextAreaElement>(null);
  const saving = useRef(false);
  const trimmed = text.trim();
  const isEdit = onCancel !== undefined;

  useEffect(() => {
    if (!isEdit) return;
    const { current } = field;
    current?.focus();
    current?.setSelectionRange(current.value.length, current.value.length);
  }, [isEdit]);
  // As tall as its lines, up to six (the stylesheet).
  useLayoutEffect(() => {
    const { current } = field;
    if (!current) return;
    current.style.height = "0";
    current.style.height = `${current.scrollHeight}px`;
  }, [text]);

  const commit = async () => {
    if (trimmed === "" || saving.current) return;
    saving.current = true;
    const kept = await props.onCommit(trimmed);
    saving.current = false;
    if (kept && !isEdit) setText("");
    field.current?.focus();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return;
    if (event.key === "Escape" && onCancel) {
      event.stopPropagation();
      onCancel();
    } else if (event.key === "Enter" && event.altKey) {
      event.preventDefault();
      const { selectionStart, selectionEnd } = event.currentTarget;
      event.currentTarget.setRangeText("\n", selectionStart, selectionEnd, "end");
      setText(event.currentTarget.value);
    } else if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      void commit();
    }
  };

  return (
    <div className="mi-tasks-row is-field">
      <span className="mi-tasks-place">
        <Icon name={isEdit ? "pencil" : "plus"} size={13} />
      </span>
      <textarea
        ref={field}
        className="mi-tasks-input"
        rows={1}
        value={text}
        placeholder={props.placeholder}
        aria-label={props.placeholder}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={onKeyDown}
      />
      {onCancel ? (
        <Button size="sm" variant="quiet" onClick={onCancel}>
          {t("Annuler")}
        </Button>
      ) : null}
      {isEdit || trimmed !== "" ? (
        <Button size="sm" disabled={trimmed === ""} onClick={() => void commit()}>
          {props.action}
        </Button>
      ) : null}
    </div>
  );
}
