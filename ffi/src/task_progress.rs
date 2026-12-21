//! « En cours » and the `STATUS.md` of each folder of a workspace, as Swift and the Tauri shell
//! see them: the tasks under way, their steps, how far they are, and the session that writes
//! each one. The rules are in `mirador_core::project_status` (reading, which tasks a session
//! shows) and `mirador_core::task_owners` (which session writes which section).

use super::session_names::shown_title;
use super::{ProjectStatusView, WorkspaceView};
use mirador_core::model::Snapshot;
use mirador_core::present;
use mirador_core::project_status::{
    self, FolderStatus, ProjectStatus, STATUS_FILE, TaskPlace, TaskProgress,
};
use std::path::{Path, PathBuf};

/// « ## En cours : Renommer les sessions » and its checklist.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TaskProgressView {
    /// « Renommer les sessions »; empty when the heading names no task.
    pub title: String,
    /// In the file's order.
    pub steps: Vec<TaskStepView>,
    /// Steps ticked (`- [x]`).
    pub done_count: u32,
    pub total_count: u32,
    /// « 3/7 ».
    pub progress_label: String,
    /// « Renommer les sessions · 3 étapes faites sur 7 », the folder first when the workspace
    /// has several `STATUS.md` (« api · Renommer… »): help and VoiceOver.
    pub summary_label: String,
    /// The session known to write this section (its `Edit` or `Write` of the file); `None`
    /// when none is (written by hand, by `sed`, or before Mirador).
    #[uniffi(default = None)]
    pub session_id: Option<String>,
    /// That session's name, as Mirador shows it elsewhere; `None` without a session, or for one
    /// no longer listed.
    #[uniffi(default = None)]
    pub session_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TaskStepView {
    pub text: String,
    pub done: bool,
}

/// The `STATUS.md` of one folder of a workspace.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FolderStatusView {
    /// « portail » : the folder's name, the block's title.
    pub name: String,
    /// `~/Code/atelier/portail`.
    pub folder: String,
    pub status: ProjectStatusView,
    /// « 2 à valider · 1 bloquant » on the folded block; empty when nothing asks for the user.
    pub counts_label: String,
    /// « 2 tâches en cours » when the file has several « En cours » sections.
    #[uniffi(default = None)]
    pub tasks_label: Option<String>,
}

/// « récap de la semaine » → « Récap de la semaine » : a task's title as shown, whatever the
/// case its heading starts with. Display only: the section keeps its own words to find its
/// session (`task_owner`).
fn shown_task_title(title: &str) -> String {
    let mut chars = title.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A task as the core read it, without a session.
pub(crate) fn task_progress_view(
    mut task: TaskProgress,
    folder_name: Option<&str>,
) -> TaskProgressView {
    task.title = shown_task_title(&task.title);
    let summary_label = match folder_name {
        Some(name) => format!("{name} · {}", task.summary_label()),
        None => task.summary_label(),
    };
    TaskProgressView {
        done_count: task.done_count() as u32,
        total_count: task.total() as u32,
        progress_label: task.label(),
        summary_label,
        steps: task
            .steps
            .into_iter()
            .map(|step| TaskStepView {
                text: step.text,
                done: step.done,
            })
            .collect(),
        title: task.title,
        session_id: None,
        session_name: None,
    }
}

/// A task of `<folder>/STATUS.md`, with the session the snapshot knows writes it.
fn owned_task_view(
    snapshot: &Snapshot,
    folder: &Path,
    task: TaskProgress,
    folder_name: Option<&str>,
) -> TaskProgressView {
    let owner = snapshot.task_owner(&folder.join(STATUS_FILE), &task.title);
    let session_id = owner.map(|o| o.session_id.clone());
    let session_name = owner
        .and_then(|o| snapshot.session(&o.session_id))
        .map(shown_title);
    TaskProgressView {
        session_id,
        session_name,
        ..task_progress_view(task, folder_name)
    }
}

/// A `STATUS.md` section by section, each task with its session.
pub(crate) fn project_status_view(
    snapshot: &Snapshot,
    folder: &Path,
    status: ProjectStatus,
    folder_name: Option<&str>,
) -> ProjectStatusView {
    ProjectStatusView {
        tasks: status
            .tasks
            .into_iter()
            .map(|task| owned_task_view(snapshot, folder, task, folder_name))
            .collect(),
        done: status.done,
        to_validate: status.to_validate,
        next: status.next,
        blockers: status.blockers,
        updated_at: status.updated_at,
    }
}

/// What a workspace's card and page show of its folders' `STATUS.md`.
pub(crate) struct WorkspaceStatuses {
    /// The most recently written first.
    pub folders: Vec<FolderStatusView>,
    /// The task most recently written to: its session's last write, else its file's date.
    pub task: Option<TaskProgressView>,
    /// Every task under way, the most recently written to first (`task` heads it).
    pub tasks: Vec<TaskProgressView>,
    /// The other tasks under way, every file counted.
    pub other_count: u32,
    /// « + 1 autre tâche en cours ».
    pub others_label: Option<String>,
}

/// (when it was written, the file's rank, its place in the file) of a task: the newest is the
/// greatest.
type Recency = (i64, std::cmp::Reverse<usize>, usize);

/// Reads the `STATUS.md` of each folder (`read`, the core's cache in the app).
pub(crate) fn workspace_statuses(
    snapshot: &Snapshot,
    folders: &[PathBuf],
    read: impl Fn(&Path) -> Option<ProjectStatus>,
) -> WorkspaceStatuses {
    let statuses = project_status::folder_statuses(folders, read);
    // The folder's name in the task's words only when there is more than one file.
    let several = statuses.len() > 1;
    let mut ranked: Vec<(Recency, TaskProgressView)> = Vec::new();
    let views: Vec<FolderStatusView> = statuses
        .iter()
        .enumerate()
        .map(|(rank, folder)| {
            let view = folder_status_view(snapshot, folder, several);
            for (index, task) in view.status.tasks.iter().enumerate() {
                // The section's own words, not the capitalized title shown.
                let heading = folder
                    .status
                    .tasks
                    .get(index)
                    .map_or(task.title.as_str(), |raw| raw.title.as_str());
                let written = task
                    .session_id
                    .as_ref()
                    .and_then(|_| snapshot.task_owner(&folder.folder.join(STATUS_FILE), heading))
                    .map(|o| o.updated_at)
                    .or(folder.status.updated_at)
                    .unwrap_or(0);
                // A later section in a file was added after the ones above it.
                ranked.push(((written, std::cmp::Reverse(rank), index), task.clone()));
            }
            view
        })
        .collect();
    // The newest first; keys are unique (each task has its own place in its file).
    ranked.sort_by(|(a, _), (b, _)| b.cmp(a));
    let tasks: Vec<TaskProgressView> = ranked.into_iter().map(|(_, task)| task).collect();
    let other_count = tasks.len().saturating_sub(1);
    WorkspaceStatuses {
        others_label: project_status::other_tasks_label(other_count),
        other_count: other_count as u32,
        folders: views,
        task: tasks.first().cloned(),
        tasks,
    }
}

fn folder_status_view(
    snapshot: &Snapshot,
    folder: &FolderStatus,
    several: bool,
) -> FolderStatusView {
    let name = folder
        .folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.folder.to_string_lossy().into_owned());
    let status = project_status_view(
        snapshot,
        &folder.folder,
        folder.status.clone(),
        several.then_some(name.as_str()),
    );
    let tasks = folder.status.tasks.len();
    FolderStatusView {
        folder: present::tilde(&folder.folder.to_string_lossy()),
        counts_label: folder.status.counts_label(),
        tasks_label: (tasks > 1)
            .then(|| project_status::tasks_label(tasks))
            .flatten(),
        name,
        status,
    }
}

/// The tasks the chat's header shows for a session (`session_id`, working in `cwd`): the
/// sections it writes; without any, the only one nobody is known to write in its own folder,
/// else in the workspace (`project_status::tasks_for_session`). Only tasks with steps.
#[uniffi::export]
pub fn tasks_for_session(
    workspace: WorkspaceView,
    session_id: String,
    cwd: String,
) -> Vec<TaskProgressView> {
    // The view's folders are written `~/…`: the session's folder too, whichever way it came.
    let cwd = present::tilde(&cwd);
    let folders: Vec<&Path> = workspace.folders.iter().map(Path::new).collect();
    let mut places: Vec<TaskPlace> = Vec::new();
    let mut tasks: Vec<&TaskProgressView> = Vec::new();
    if workspace.folder_statuses.is_empty() {
        // Sample data: the first folder's file alone.
        if let (Some(status), Some(folder)) = (&workspace.project_status, folders.first()) {
            for task in &status.tasks {
                places.push(TaskPlace {
                    folder,
                    owner: task.session_id.as_deref(),
                });
                tasks.push(task);
            }
        }
    }
    for folder in &workspace.folder_statuses {
        for task in &folder.status.tasks {
            places.push(TaskPlace {
                folder: Path::new(folder.folder.as_str()),
                owner: task.session_id.as_deref(),
            });
            tasks.push(task);
        }
    }
    project_status::tasks_for_session(&folders, &places, &session_id, Path::new(&cwd))
        .into_iter()
        .map(|index| tasks[index].clone())
        .filter(|task| task.total_count > 0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirador_core::model::{Session, SessionState};
    use mirador_core::project_status::parse_project_status;
    use mirador_core::task_owners::TaskOwner;

    fn status(text: &str, updated_at: i64) -> ProjectStatus {
        ProjectStatus {
            updated_at: Some(updated_at),
            ..parse_project_status(text)
        }
    }

    fn session(id: &str, title: &str) -> Session {
        Session {
            session_id: id.into(),
            workspace_id: Some(1),
            title: Some(title.into()),
            state: SessionState::Running,
            cwd: PathBuf::from("/w/api"),
            transcript_path: None,
            entrypoint: None,
            started_at: 0,
            last_activity_at: 0,
            summary: None,
            ended_at: None,
            last_prompt_at: None,
            agent: Default::default(),
            mode: None,
        }
    }

    fn owner(file: &str, title: &str, session_id: &str, updated_at: i64) -> TaskOwner {
        TaskOwner {
            file: PathBuf::from(file),
            title: title.into(),
            session_id: session_id.into(),
            updated_at,
        }
    }

    #[test]
    fn words_the_task_in_progress() {
        let status = parse_project_status(
            "## En cours : Jauge d'avancement\n- [x] Cœur\n- [X] FFI\n- [ ] App Mac\n- App Tauri\n",
        );
        let view = task_progress_view(status.tasks[0].clone(), None);
        assert_eq!(view.title, "Jauge d'avancement");
        assert_eq!(view.done_count, 2);
        assert_eq!(view.total_count, 4);
        assert_eq!(view.progress_label, "2/4");
        assert_eq!(
            view.summary_label,
            "Jauge d'avancement · 2 étapes faites sur 4"
        );
        assert_eq!(view.session_id, None);
        let lower = parse_project_status("## En cours : récap de la semaine\n- [ ] Cœur\n");
        let view_lower = task_progress_view(lower.tasks[0].clone(), Some("api"));
        assert_eq!(view_lower.title, "Récap de la semaine");
        assert!(
            view_lower
                .summary_label
                .starts_with("api · Récap de la semaine")
        );
        assert_eq!(shown_task_title("été"), "Été");
        assert_eq!(shown_task_title(""), "");
        let texts: Vec<(&str, bool)> = view
            .steps
            .iter()
            .map(|s| (s.text.as_str(), s.done))
            .collect();
        assert_eq!(
            texts,
            [
                ("Cœur", true),
                ("FFI", true),
                ("App Mac", false),
                ("App Tauri", false)
            ]
        );
    }

    #[test]
    fn one_block_per_folder_the_newest_first() {
        let folders = [
            PathBuf::from("/w/boutique"),
            PathBuf::from("/w/api"),
            PathBuf::from("/w/docs"),
            PathBuf::from("/w/web"),
        ];
        let read = |folder: &Path| match folder.to_str()? {
            "/w/boutique" => Some(status(
                "## À valider\n- PR #3\n- PR #4\n## Bloquants\n- Accès\n",
                10,
            )),
            "/w/api" => Some(status("## En cours : Export\n- [x] CSV\n- [ ] PDF\n", 30)),
            "/w/web" => Some(status("## En cours : Panier\n- [ ] Total\n", 20)),
            _ => None,
        };
        let snapshot = Snapshot::default();
        let statuses = workspace_statuses(&snapshot, &folders, read);
        let names: Vec<&str> = statuses.folders.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["api", "web", "boutique"]);
        assert_eq!(statuses.folders[2].counts_label, "2 à valider · 1 bloquant");
        assert_eq!(statuses.folders[0].counts_label, "");
        assert_eq!(statuses.folders[0].folder, "/w/api");
        // The newest task, the folder in its words; the other one counted.
        let task = statuses.task.unwrap();
        assert_eq!(task.title, "Export");
        assert_eq!(task.summary_label, "api · Export · 1 étape faite sur 2");
        assert_eq!(statuses.other_count, 1);
        assert_eq!(
            statuses.others_label.as_deref(),
            Some("+ 1 autre tâche en cours")
        );

        // One STATUS.md only: no folder in the words, nothing else counted.
        let single = workspace_statuses(&snapshot, &folders[1..2], read);
        assert_eq!(single.folders.len(), 1);
        assert_eq!(
            single.task.unwrap().summary_label,
            "Export · 1 étape faite sur 2"
        );
        assert_eq!(single.others_label, None);
        assert!(
            workspace_statuses(&snapshot, &folders[2..3], read)
                .folders
                .is_empty()
        );
    }

    /// Two sessions in « api », each with its section; a third section written by hand.
    const SHARED: &str = "## En cours : Export\n- [x] CSV\n- [ ] PDF\n\
                          ## En cours : Scopes\n- [ ] OIDC\n- [ ] Tests\n\
                          ## En cours : Notes à la main\n- [ ] Relire\n";

    fn shared_snapshot() -> Snapshot {
        Snapshot {
            sessions: vec![
                session("a", "Export des factures"),
                session("b", "Scopes OIDC"),
            ],
            task_owners: vec![
                owner("/w/api/STATUS.md", "Export", "a", 50),
                owner("/w/api/STATUS.md", "Scopes", "b", 70),
                // A session no longer listed.
                owner("/w/web/STATUS.md", "Panier", "old", 90),
            ],
            ..Snapshot::default()
        }
    }

    #[test]
    fn each_task_with_the_session_that_writes_it() {
        let snapshot = shared_snapshot();
        let folders = [PathBuf::from("/w/api"), PathBuf::from("/w/web")];
        let read = |folder: &Path| match folder.to_str()? {
            "/w/api" => Some(status(SHARED, 40)),
            "/w/web" => Some(status("## En cours : Panier\n- [ ] Total\n", 60)),
            _ => None,
        };
        let statuses = workspace_statuses(&snapshot, &folders, read);
        let api = &statuses.folders[1];
        assert_eq!(api.name, "api");
        let tasks: Vec<(&str, Option<&str>, Option<&str>)> = api
            .status
            .tasks
            .iter()
            .map(|t| {
                (
                    t.title.as_str(),
                    t.session_id.as_deref(),
                    t.session_name.as_deref(),
                )
            })
            .collect();
        // In the file's order, each with its session's name; the one by hand without.
        assert_eq!(api.tasks_label.as_deref(), Some("3 tâches en cours"));
        assert_eq!(statuses.folders[0].tasks_label, None);
        assert_eq!(
            tasks,
            [
                ("Export", Some("a"), Some("Export des factures")),
                ("Scopes", Some("b"), Some("Scopes OIDC")),
                ("Notes à la main", None, None),
            ]
        );
        // A session out of the lists: known, without a name.
        let web = &statuses.folders[0].status.tasks[0];
        assert_eq!(web.session_id.as_deref(), Some("old"));
        assert_eq!(web.session_name, None);
        // The newest: the last written to (« Panier », 90), three others.
        assert_eq!(statuses.task.as_ref().unwrap().title, "Panier");
        assert_eq!(statuses.other_count, 3);
        assert_eq!(
            statuses.others_label.as_deref(),
            Some("+ 3 autres tâches en cours")
        );
    }

    #[test]
    fn the_newest_task_of_one_file() {
        let snapshot = shared_snapshot();
        let folders = [PathBuf::from("/w/api")];
        // « Scopes » written last by its session (70), after the file's date (40).
        let statuses = workspace_statuses(&snapshot, &folders, |_| Some(status(SHARED, 40)));
        assert_eq!(statuses.task.unwrap().title, "Scopes");
        // Without any session: the file's date for all, the lowest section is the newest.
        let statuses =
            workspace_statuses(&Snapshot::default(), &folders, |_| Some(status(SHARED, 40)));
        assert_eq!(statuses.task.unwrap().title, "Notes à la main");
    }

    #[test]
    fn every_task_newest_first_whatever_the_case_of_its_heading() {
        // « scopes » written in lowercase: shown « Scopes », still found by its session (70).
        let text = SHARED.replace("En cours : Scopes", "En cours : scopes");
        let mut snapshot = shared_snapshot();
        snapshot.task_owners[1] = owner("/w/api/STATUS.md", "scopes", "b", 70);
        let folders = [PathBuf::from("/w/api")];
        let statuses = workspace_statuses(&snapshot, &folders, |_| Some(status(&text, 40)));
        let titles: Vec<&str> = statuses.tasks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Scopes", "Export", "Notes à la main"]);
        assert_eq!(statuses.task.unwrap().title, "Scopes");
        assert_eq!(statuses.other_count, 2);
    }
}
