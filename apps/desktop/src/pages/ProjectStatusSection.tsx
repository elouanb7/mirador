// « État du projet » on a workspace's page (the Mac's `ProjectStatusSection.swift`), read from
// the STATUS.md of its folders (the core reads each one, the most recently written first). One
// file: « En cours » at its head, then its four lists two by two. Several (a `.code-workspace`
// with one repository per folder): a block per folder titled with its name, the newest open, the
// others folded to one line (its name, when it was written, « 2 à valider · 1 bloquant », the
// gauge of « En cours »).
import { useState } from "react";
import type { FolderStatusView, ProjectStatusView, WorkspaceView } from "../types";
import { t, tn } from "../i18n";
import { cx } from "../components/cx";
import { TaskProgressBadge, TaskProgressBlock } from "../components/TaskProgress";
import { ControlSection, Panel } from "../components/Tower";

export function ProjectStatusSection(props: {
  workspace: WorkspaceView;
  /** Opens a task's session in the chat (its name under the task's title). */
  onOpenSession?: (sessionId: string) => void;
}) {
  const folders = statusFolders(props.workspace);
  // Folders opened or folded by hand, by path; otherwise only the first one is open.
  const [unfolded, setUnfolded] = useState<Record<string, boolean>>({});
  const single = folders.length === 1 ? folders[0] : undefined;
  const trailing =
    folders.length > 1
      ? tn(folders.length, "{0} dossier", "{0} dossiers")
      : single?.status.updatedLabel
        ? t("Mis à jour {0}", single.status.updatedLabel)
        : null;
  return (
    <ControlSection id="etat" title={t("État du projet")} count={null} trailing={trailing}>
      {folders.length === 0 ? (
        <Panel className="mi-panel-row">
          <div className="mi-panel-text">
            <div className="mi-panel-title">{t("Pas de STATUS.md")}</div>
            <div className="mi-panel-sub">{t("Mirador le lit à la racine de chaque dossier du workspace.")}</div>
          </div>
        </Panel>
      ) : single ? (
        <Panel className="mi-status-file">
          <StatusFileContent status={single.status} onOpenSession={props.onOpenSession} />
        </Panel>
      ) : (
        <Panel className="mi-status-folders">
          {folders.map((folder, index) => {
            const open = unfolded[folder.folder] ?? index === 0;
            return (
              <div key={folder.folder} className={cx("mi-status-folder", open && "is-open")}>
                <button
                  type="button"
                  className="mi-status-folder-line"
                  aria-expanded={open}
                  title={open ? t("Replier {0}", folder.folder) : t("Déplier {0}", folder.folder)}
                  onClick={() => setUnfolded({ ...unfolded, [folder.folder]: !open })}
                >
                  <svg
                    className="mi-status-folder-chevron"
                    width="10"
                    height="10"
                    viewBox="0 0 10 10"
                    aria-hidden="true"
                  >
                    <path
                      d="M3.5 2l3 3-3 3"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth="1.5"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  </svg>
                  <span className="mi-status-folder-name">{folder.name}</span>
                  {folder.status.updatedLabel ? (
                    <span className="mi-status-folder-when">{t("modifié {0}", folder.status.updatedLabel)}</span>
                  ) : null}
                  {!open ? (
                    <span className="mi-status-folder-end">
                      {folder.countsLabel ? (
                        <span className="mi-status-folder-counts">{folder.countsLabel}</span>
                      ) : null}
                      <FoldedTasks folder={folder} />
                    </span>
                  ) : null}
                </button>
                {open ? <StatusFileContent status={folder.status} onOpenSession={props.onOpenSession} /> : null}
              </div>
            );
          })}
        </Panel>
      )}
    </ControlSection>
  );
}

/** A folded folder's line ends on its first task's gauge, « +N » for the others. */
function FoldedTasks(props: { folder: FolderStatusView }) {
  const tasks = props.folder.status.tasks;
  const first = tasks.find((task) => task.totalCount > 0);
  if (!first) return null;
  return <TaskProgressBadge task={first} note={props.folder.tasksLabel} others={tasks.length - 1} />;
}

/** One STATUS.md: each « En cours » first (with the session writing it), then its four lists two by two. */
function StatusFileContent(props: { status: ProjectStatusView; onOpenSession?: (sessionId: string) => void }) {
  const { status } = props;
  return (
    <>
      {status.tasks.map((task, index) => (
        <TaskProgressBlock key={`${index}-${task.title}`} task={task} onOpenSession={props.onOpenSession} />
      ))}
      <div className="mi-status-grid">
        <StatusList title={t("Fait récemment")} items={status.done} />
        <StatusList title={t("À valider")} items={status.toValidate} signal />
        <StatusList title={t("Prochaine étape")} items={status.next} />
        <StatusList title={t("Bloquants")} items={status.blockers} />
      </div>
    </>
  );
}

function StatusList(props: { title: string; items: string[]; signal?: boolean }) {
  return (
    <div className="mi-status-cell">
      <h3 className={cx("mi-status-title", props.signal && props.items.length > 0 && "is-signal")}>{props.title}</h3>
      {props.items.length === 0 ? (
        <p className="mi-muted">{t("Aucun élément.")}</p>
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

/** Its folders' STATUS.md, the newest first; the first folder's alone when the core gave none. */
function statusFolders(workspace: WorkspaceView): FolderStatusView[] {
  if (workspace.folderStatuses.length > 0) return workspace.folderStatuses;
  if (!workspace.projectStatus) return [];
  const folder = workspace.folders[0] ?? "";
  const parts = folder.split(/[\\/]/).filter(Boolean);
  return [
    {
      name: parts[parts.length - 1] ?? folder,
      folder,
      status: workspace.projectStatus,
      countsLabel: "",
      tasksLabel: null,
    },
  ];
}
