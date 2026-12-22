//! « Copies isolées » as the apps see them: a task launched in a copy of its project, once the
//! copy is prepared, and the copies a workspace's page lists, opens, integrates and removes.
//! The work is in `mirador_core::isolation`; this file words it. Every write follows the user's
//! click, and every call here runs git, waits for a preparation or for the editor: off the main
//! thread.

use super::chat_tools::{ChatSessionChoice, ChatTarget, PermissionModeKind};
use super::editor_windows::EditorWindowInfo;
use super::{CoreError, MiradorCore, SessionState, failed, session_names, state};
use mirador_core::chat_tools::compose;
use mirador_core::editor_windows::{WindowTarget, macos_bundle_id};
use mirador_core::isolation::config::{CopySettings, PROJECT_FILE, ProjectCommands};
use mirador_core::isolation::prepare::{self, Status};
use mirador_core::isolation::{
    self, CopyReason, CopyState, IsolatedCopy, ListedCopy, Loss, Removed, Source, uncommitted_files,
};
use mirador_core::model::{Session, Snapshot, Workspace};
use mirador_core::{extension_windows, launcher, present, tr, trn};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The ids of the copies' windows, below [`mirador_core::editor_windows::FOLDER_TARGET_ID`]:
/// never a workspace's.
const FIRST_COPY_TARGET_ID: i64 = -2;

/// How long an editor may take to open a copy's window, as the Mac waits for it.
const COPY_WINDOW_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// A repository of the project, where a copy can be made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopySourceView {
    /// As [`CopyChoice`] takes it.
    pub repository: String,
    /// Its folder's name.
    pub name: String,
    /// The branch checked out, where a copy starts by default; `None` when there is none.
    pub branch: Option<String>,
    /// The branches to start from: the one checked out, then the last committed.
    pub branches: Vec<String>,
    /// « 3 fichiers non commités du projet ne seront pas dans la copie. »
    pub left_behind: Option<String>,
}

/// Where the user wants the copy from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyChoice {
    pub repository: String,
    /// `None`: the branch checked out.
    pub base: Option<String>,
}

/// The request as written, with what goes with it: put together once the copy is there, so
/// that each file is the copy's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyTask {
    pub text: String,
    /// Relative to the workspace's first folder, as the composer picks them.
    pub mentions: Vec<String>,
    /// Absolute paths.
    pub attachments: Vec<String>,
    /// The Linear issue the task is about: the copy is named after it, on the branch Linear
    /// suggests.
    #[uniffi(default = None)]
    pub issue_id: Option<String>,
}

/// The copy is open in the editor: [`MiradorCore::fill_copy_request`] takes `request` there
/// once its window has come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyLaunch {
    /// The folder the editor opened.
    pub folder: String,
    /// `~/…`, as the conversations name theirs.
    pub folder_label: String,
    pub request: String,
    /// The editor that opened it.
    pub editor_name: String,
    /// Empty when unknown, or on another system than macOS.
    pub editor_bundle_identifier: String,
}

/// Where a task launched in a copy goes: a session of Mirador's, or the editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CopyPlace {
    Mirador,
    /// `None`: the workspace's editor.
    Editor {
        editor_id: Option<String>,
    },
}

/// A copy made for a task, being prepared: [`MiradorCore::launch_hosted_in_copy`] or
/// [`MiradorCore::launch_in_copy`] then takes `request` there once it is ready.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyForTask {
    /// What the calls below take.
    pub folder: String,
    /// `~/…`, as the conversations name theirs.
    pub folder_label: String,
    /// The request, its files named as the copy has them.
    pub request: String,
    /// The project's commands run before the request goes: worth showing while they do.
    pub runs_commands: bool,
}

/// Where a copy's preparation stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum CopyPreparationState {
    Ready,
    Running,
    /// The other Mirador (the released one, the development one) prepares it.
    RunningElsewhere,
    Failed,
    Stopped,
}

/// A copy's preparation, as the chat and the workspace's page show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyPreparationView {
    pub state: CopyPreparationState,
    /// « Préparation : pnpm install », « La préparation a échoué : … »; empty when ready.
    pub sentence: String,
    /// What the command running said last.
    pub last_line: String,
    /// Its log, when there is one: what the commands said.
    pub log: Option<String>,
}

/// What the project's settings ask of its copies, as the copy's line under the field says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopySettingsView {
    /// « Préparée par pnpm install », « Sans commande de préparation ».
    pub summary: String,
    /// Everything, one item a line: the files, the commands, the ports, the files read.
    pub detail: String,
    /// The settings cannot be read: why.
    pub error: Option<String>,
    pub has_project_file: bool,
    pub has_personal_file: bool,
}

/// The commands a file of the repository asks its copies to run, asked about before the first
/// copy runs them, and again once they change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyCommandsView {
    pub repository: String,
    /// What runs, where it comes from, and when Mirador asks again: one item a line.
    pub sentence: String,
    /// Handed back as they are to [`MiradorCore::confirm_copy_commands`].
    pub setup: Vec<String>,
    pub teardown: Vec<String>,
}

/// What removing a copy would destroy. Handed back as it is to confirm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyLossView {
    pub files: u32,
    pub commits: u32,
    /// « 3 fichiers non commités et 2 commits absents de main seront perdus. »
    pub sentence: String,
}

/// The session last active in a copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopySessionView {
    pub session_id: String,
    pub title: String,
    pub state: SessionState,
    pub state_label: String,
}

/// A copy, as its workspace's page lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct CopyView {
    /// What the calls below take.
    pub folder: String,
    /// `~/.mirador/copies/atelier/export-pdf`.
    pub folder_label: String,
    /// The request it was made for.
    pub title: String,
    /// The branch checked out in it.
    pub branch: String,
    /// The branch it goes back to.
    pub base: String,
    /// « 3 fichiers non commités · 2 commits à intégrer ».
    pub state_label: String,
    /// Why « Intégrer » cannot be used now; `None` when it can.
    pub cannot_integrate: Option<String>,
    /// `None` when nothing would be lost.
    pub loss: Option<CopyLossView>,
    pub session: Option<CopySessionView>,
    /// Milliseconds.
    pub created_at: i64,
    /// « Ports 41020 à 41029 »; `None` when it has none.
    pub ports_label: Option<String>,
    pub preparation: CopyPreparationView,
    /// Why its cleanup failed the last time « Supprimer » was clicked: « Supprimer sans le
    /// script de fin » is then offered.
    pub teardown_failed: Option<String>,
    /// « pnpm dev s’arrêtera avec son terminal. » : what runs in its terminals; `None` when
    /// nothing does. Asked before « Supprimer », as a loss is.
    #[uniffi(default = None)]
    pub running_sentence: Option<String>,
}

#[uniffi::export]
impl MiradorCore {
    /// The repositories of a workspace where a copy can be made; none without git.
    pub fn copy_sources(&self, workspace_id: i64) -> Result<Vec<CopySourceView>, CoreError> {
        let sources = self.handle.copy_sources(workspace_id).map_err(failed)?;
        Ok(sources.iter().map(source_view).collect())
    }

    /// « Lancer » in a copy, first half: makes the copy and starts its preparation (the files
    /// it takes from the project, then the project's commands); the request is put together
    /// with the copy's files. What `place` would refuse is refused before anything is made. A
    /// copy whose request cannot be put together is taken back.
    pub fn make_copy_for_task(
        &self,
        workspace_id: i64,
        copy: CopyChoice,
        task: CopyTask,
        suggested_id: Option<i64>,
        place: CopyPlace,
    ) -> Result<CopyForTask, CoreError> {
        if let CopyPlace::Editor { editor_id } = &place {
            let editor = self.chosen_launch_editor(Some(workspace_id), editor_id.as_deref())?;
            if !task.text.trim().is_empty() {
                launcher::extension_link(&editor, Some(&task.text), None)
                    .map_err(|e| failed(e.to_string()))?;
            }
        }
        let settings = self
            .handle
            .copy_settings(Path::new(&copy.repository))
            .map_err(|e| failed(e.to_string()))?;
        let made = self.make_copy(workspace_id, &copy, &task)?;
        let start = match place {
            CopyPlace::Mirador => made.working_folder(),
            CopyPlace::Editor { .. } => made.folder.clone(),
        };
        let request = self.request_in_copy(workspace_id, &made, &start, &task);
        let request = self.or_take_back(&made, request)?;
        self.learn(&task, workspace_id, suggested_id);
        let folder = made.folder.to_string_lossy().into_owned();
        Ok(CopyForTask {
            folder_label: present::tilde(&folder),
            folder,
            request,
            runs_commands: !settings.setup.is_empty(),
        })
    }

    /// « Lancer » in a copy, second half, in the editor: once the copy is ready (unless
    /// `wait` is false: « Lancer quand même » after its preparation failed), opens it in the
    /// workspace's editor (or `editor_id`). The request is filled in by
    /// [`Self::fill_copy_request`], once the copy's window is in front (the extension's link
    /// goes to the window in front, whichever it is). The copy stays when this fails.
    pub fn launch_in_copy(
        &self,
        workspace_id: i64,
        folder: String,
        request: String,
        editor_id: Option<String>,
        wait: bool,
    ) -> Result<CopyLaunch, CoreError> {
        let editor = self.chosen_launch_editor(Some(workspace_id), editor_id.as_deref())?;
        let copy = self.ready_copy(&folder, wait)?;
        launcher::extension_link(&editor, Some(&request), None)
            .map_err(|e| failed(e.to_string()))?;
        launcher::open_workspace(&editor, &copy.folder).map_err(|e| failed(e.to_string()))?;
        Ok(CopyLaunch {
            folder_label: present::tilde(&folder),
            folder,
            request,
            editor_bundle_identifier: macos_bundle_id(&editor),
            editor_name: editor.name,
        })
    }

    /// Fills the request in the editor's window in front (the one [`Self::launch_in_copy`]
    /// opened: same `editor_id`), not sent: the user sends it there.
    pub fn fill_copy_request(
        &self,
        workspace_id: i64,
        request: String,
        editor_id: Option<String>,
    ) -> Result<(), CoreError> {
        let editor = self.chosen_launch_editor(Some(workspace_id), editor_id.as_deref())?;
        let link = launcher::extension_link(&editor, Some(&request), None)
            .map_err(|e| failed(e.to_string()))?;
        launcher::open_link(&link).map_err(|e| failed(e.to_string()))
    }

    /// « Lancer dans Mirador » in a copy, second half: once the copy is ready (unless `wait`
    /// is false: « Lancer quand même »), starts the session there with the request; it gets
    /// the copy's ports. Returns the session's id. The copy stays when this fails.
    pub fn launch_hosted_in_copy(
        &self,
        folder: String,
        request: String,
        choice: ChatSessionChoice,
        wait: bool,
    ) -> Result<String, CoreError> {
        let copy = self.ready_copy(&folder, wait)?;
        let choice = choice.into();
        self.ready_keys(self.handle.needs_key(&choice));
        self.handle
            .start_hosted_session(&copy.working_folder(), &request, &choice)
            .map_err(failed)
    }

    /// Where the copy's preparation stands.
    pub fn copy_preparation(&self, folder: String) -> CopyPreparationView {
        match self.handle.copy_preparation(Path::new(&folder)) {
            Ok(status) => {
                let log = self
                    .handle
                    .copy_holding(Path::new(&folder))
                    .map(|copy| prepare::log_path(&copy))
                    .filter(|log| log.is_file());
                preparation_view(status, log)
            }
            Err(sentence) => CopyPreparationView {
                state: CopyPreparationState::Failed,
                sentence,
                last_line: String::new(),
                log: None,
            },
        }
    }

    /// « Annuler » while the copy is prepared: the command under way stops; the launch waiting
    /// for it says so.
    pub fn cancel_copy_preparation(&self, folder: String) {
        self.handle.cancel_copy_preparation(Path::new(&folder));
    }

    /// « Préparer à nouveau » : the files, then the project's commands, as they are now.
    pub fn prepare_copy_again(&self, folder: String) -> Result<(), CoreError> {
        self.handle
            .prepare_copy_again(Path::new(&folder))
            .map_err(failed)
    }

    /// The commands `repository`'s files ask its copies to run, while the user has not confirmed
    /// them as they are; `None`: nothing to ask (no command, the user's own, or confirmed).
    pub fn copy_commands_to_confirm(&self, repository: String) -> Option<CopyCommandsView> {
        let path = Path::new(&repository);
        let (commands, file) = self.handle.copy_commands_to_confirm(path).ok()??;
        Some(commands_view(&repository, path, &commands, &file))
    }

    /// The same, for « Préparer à nouveau » on the copy in `folder`: its repository's.
    pub fn copy_commands_to_confirm_for_copy(&self, folder: String) -> Option<CopyCommandsView> {
        let copy = self.handle.copy_holding(Path::new(&folder))?;
        self.copy_commands_to_confirm(copy.repository.to_string_lossy().into_owned())
    }

    /// « Lancer les commandes » : the commands the user read, remembered for the repository.
    pub fn confirm_copy_commands(
        &self,
        repository: String,
        setup: Vec<String>,
        teardown: Vec<String>,
    ) -> Result<(), CoreError> {
        self.handle
            .confirm_copy_commands(Path::new(&repository), &ProjectCommands { setup, teardown })
            .map_err(failed)
    }

    /// A copy made for a task that did not go: taken back with its preparation, unless work
    /// would be lost (it then stays on the workspace's page).
    pub fn discard_copy(&self, folder: String) {
        let _ = self.handle.remove_copy(Path::new(&folder), None, false);
    }

    /// What the settings of `repository` (one of [`Self::copy_sources`]) ask of its copies.
    pub fn copy_settings(&self, repository: String) -> CopySettingsView {
        let repository = Path::new(&repository);
        match self.handle.copy_settings(repository) {
            Ok(settings) => CopySettingsView {
                summary: settings_summary(&settings),
                detail: settings_detail(&settings),
                error: None,
                has_project_file: settings
                    .read_from
                    .iter()
                    .any(|file| file.ends_with(PROJECT_FILE)),
                has_personal_file: settings
                    .read_from
                    .iter()
                    .any(|file| !file.starts_with(repository)),
            },
            Err(error) => CopySettingsView {
                summary: tr!("Réglage des copies illisible").to_string(),
                detail: String::new(),
                error: Some(error.to_string()),
                has_project_file: repository.join(PROJECT_FILE).is_file(),
                has_personal_file: false,
            },
        }
    }

    /// « Réglage du projet » or « Réglage personnel » : the file, made from the template when it
    /// is not there yet, opens in the workspace's editor.
    pub fn open_copy_settings(
        &self,
        workspace_id: i64,
        repository: String,
        personal: bool,
    ) -> Result<(), CoreError> {
        let file = self
            .handle
            .copy_settings_file(Path::new(&repository), personal)
            .map_err(failed)?;
        let editor = self.handle.editor_for_workspace(workspace_id);
        launcher::open_workspace(&editor, &file).map_err(|e| failed(e.to_string()))
    }

    /// « Journal » : what the copy's commands said, in the workspace's editor.
    pub fn open_copy_log(&self, workspace_id: i64, folder: String) -> Result<(), CoreError> {
        let copy = self
            .handle
            .copy_holding(Path::new(&folder))
            .ok_or_else(|| failed(tr!("Le dossier de la copie est introuvable.")))?;
        let log = prepare::log_path(&copy);
        if !log.is_file() {
            return Err(failed(tr!("Cette copie n'a pas encore de journal.")));
        }
        let editor = self.handle.editor_for_workspace(workspace_id);
        launcher::open_workspace(&editor, &log).map_err(|e| failed(e.to_string()))
    }

    /// Why a new task in this workspace starts in a copy unless the user says otherwise (another
    /// session works or waits in the project, the task goes with « Accès complet », or the
    /// project's settings ask it always), in a sentence; `None`: it starts in the project.
    /// `mode`: the permission mode picked for the task.
    pub fn copy_by_default(
        &self,
        workspace_id: i64,
        mode: Option<PermissionModeKind>,
    ) -> Option<String> {
        self.handle
            .copy_by_default(workspace_id, mode.map(Into::into))
            .map(|reason| {
                match reason {
                    CopyReason::Project => {
                        tr!("Le réglage du projet lance chaque tâche dans une copie.")
                    }
                    CopyReason::Busy => tr!(
                        "Une autre session travaille dans ce projet : la tâche part dans une copie."
                    ),
                    CopyReason::FullAccess => {
                        tr!("Avec l’accès complet, la tâche part dans une copie.")
                    }
                }
                .to_string()
            })
    }

    /// Mirador quits: the copies' preparations under way stop (their copies say so).
    pub fn stop_copy_preparations(&self) {
        self.handle.stop_copy_preparations();
    }

    /// The copies of a workspace's repositories, the newest first.
    pub fn workspace_copies(&self, workspace_id: i64) -> Result<Vec<CopyView>, CoreError> {
        let copies = self.handle.workspace_copies(workspace_id).map_err(failed)?;
        Ok(copies.into_iter().map(copy_view).collect())
    }

    /// « Ouvrir » on a copy: its folder, in the workspace's editor (its window comes back when
    /// it is open).
    pub fn open_copy(&self, workspace_id: i64, folder: String) -> Result<(), CoreError> {
        let copy = self
            .handle
            .copy_holding(Path::new(&folder))
            .ok_or_else(|| failed(tr!("Le dossier de la copie est introuvable.")))?;
        let editor = self.handle.editor_for_workspace(workspace_id);
        launcher::open_workspace(&editor, &copy.folder).map_err(|e| failed(e.to_string()))
    }

    /// « Intégrer » on a copy: its commits go into its base branch, in the project. Returns
    /// what was done, in a sentence. Nothing changes when it fails.
    pub fn integrate_copy(&self, folder: String) -> Result<String, CoreError> {
        let done = self
            .handle
            .integrate_copy(Path::new(&folder))
            .map_err(failed)?;
        Ok(trn!(
            done.commits,
            "{0} commit intégré dans {1}.",
            "{0} commits intégrés dans {1}.",
            done.base
        ))
    }

    /// « Supprimer » on a copy: its cleanup (the project's `teardown`, unless `skip_teardown`:
    /// « Supprimer sans le script de fin »), then its folder and its branch. Refused, with what
    /// would be lost, unless `accepted` is the loss the user read and confirmed
    /// ([`CopyView::loss`]). Returns what was done, in a sentence.
    pub fn remove_copy(
        &self,
        folder: String,
        accepted: Option<CopyLossView>,
        skip_teardown: bool,
    ) -> Result<String, CoreError> {
        let accepted = accepted.map(|loss| Loss {
            uncommitted: loss.files as usize,
            unmerged: loss.commits as usize,
        });
        let removed = self
            .handle
            .remove_copy(Path::new(&folder), accepted, skip_teardown)
            .map_err(failed)?;
        Ok(removed_sentence(&removed))
    }

    /// The window showing a copy: its position in `windows`; `None` when there is none yet.
    pub fn editor_window_for_copy(
        &self,
        folder: String,
        windows: Vec<EditorWindowInfo>,
    ) -> Option<u32> {
        self.window_of_copy(Path::new(&folder), windows)
    }
}

impl MiradorCore {
    /// [`Self::launch_in_copy`] then [`Self::fill_copy_request`], where the interface cannot see
    /// the editor's windows (Windows, Linux): the copy's is waited for by what its extension
    /// writes. Waits for the editor: call it off the main thread.
    pub fn launch_in_copy_and_fill(
        &self,
        workspace_id: i64,
        folder: String,
        request: String,
        editor_id: Option<String>,
        wait: bool,
    ) -> Result<CopyLaunch, CoreError> {
        let launch = self.launch_in_copy(workspace_id, folder, request, editor_id.clone(), wait)?;
        let claude = mirador_core::paths::claude_home();
        if !extension_windows::wait_for(&claude, Path::new(&launch.folder), COPY_WINDOW_WAIT) {
            return Err(failed(tr!(
                "La copie est prête, sur la page du workspace, mais sa fenêtre {0} ne s’est pas ouverte : la demande n’y est pas remplie.",
                launch.editor_name
            )));
        }
        // The extension has started; the window takes the front.
        std::thread::sleep(std::time::Duration::from_millis(900));
        self.fill_copy_request(workspace_id, launch.request.clone(), editor_id)?;
        Ok(launch)
    }

    fn make_copy(
        &self,
        workspace_id: i64,
        choice: &CopyChoice,
        task: &CopyTask,
    ) -> Result<IsolatedCopy, CoreError> {
        // An issue Linear no longer shows is a task as any other.
        let issue = task
            .issue_id
            .as_ref()
            .and_then(|id| self.linear().issue_task(id).ok());
        let label = issue.as_ref().map(|issue| issue.label());
        let name = isolation::CopyName {
            task: label.as_deref().unwrap_or(&task.text),
            branch: issue.as_ref().and_then(|issue| issue.branch.as_deref()),
        };
        self.handle
            .create_copy(
                workspace_id,
                Path::new(&choice.repository),
                choice.base.as_deref(),
                name,
            )
            .map_err(failed)
    }

    /// The copy in `folder`, once ready: its preparation waited for when `wait`.
    fn ready_copy(&self, folder: &str, wait: bool) -> Result<IsolatedCopy, CoreError> {
        let folder = Path::new(folder);
        if wait {
            return self.handle.wait_for_copy(folder).map_err(failed);
        }
        self.handle
            .copy_holding(folder)
            .ok_or_else(|| failed(tr!("Le dossier de la copie est introuvable.")))
    }

    /// The request for the session that starts in `start`: the files it names are the copy's.
    fn request_in_copy(
        &self,
        workspace_id: i64,
        copy: &IsolatedCopy,
        start: &Path,
        task: &CopyTask,
    ) -> Result<String, CoreError> {
        let project = self
            .chat_folder(&ChatTarget::Workspace { workspace_id })
            .ok_or_else(|| failed(tr!("Dossier du projet introuvable.")))?;
        let attachments: Vec<PathBuf> = task.attachments.iter().map(PathBuf::from).collect();
        let (mentions, files) =
            isolation::files_in_copy(copy, start, &project, &task.mentions, &attachments);
        compose::compose(
            start,
            &task.text,
            &mentions,
            &files,
            compose::Cited::FromFolder,
        )
        .map_err(|e| failed(e.to_string()))
    }

    /// A copy nothing was launched in goes away with the error: no work is in it yet.
    fn or_take_back<T>(
        &self,
        copy: &IsolatedCopy,
        launched: Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        launched.inspect_err(|_| {
            let _ = self.handle.remove_copy(&copy.folder, None, false);
        })
    }

    /// As with « Lancer » : the user's pick teaches the project picker.
    fn learn(&self, task: &CopyTask, workspace_id: i64, suggested_id: Option<i64>) {
        if suggested_id != Some(workspace_id) {
            let _ = self.remember_example(&task.text, workspace_id);
        }
    }

    /// What the editor opens for a session: its own copy when it works in one (the very folder
    /// it started in: the extension finds a conversation by its window's), else its workspace,
    /// else its folder.
    pub(crate) fn session_target(&self, snapshot: &Snapshot, session: &Session) -> PathBuf {
        if let Some(copy) = self.handle.copy_holding(&session.cwd) {
            let start = copy.working_folder();
            return if session.cwd.starts_with(&start) {
                start
            } else {
                copy.folder
            };
        }
        snapshot
            .workspace(session.workspace_id)
            .map(Workspace::open_target)
            .unwrap_or_else(|| session.cwd.clone())
    }

    /// The copies as windows are matched: each has a window of its own, never taken for its
    /// project's.
    pub(crate) fn copy_targets(&self) -> Vec<WindowTarget> {
        copy_targets(&self.handle.isolated_copies())
    }
}

/// Whether an id of [`WindowTarget`] is a copy's.
pub(crate) fn is_copy_target(id: i64) -> bool {
    id <= FIRST_COPY_TARGET_ID
}

fn copy_targets(copies: &[IsolatedCopy]) -> Vec<WindowTarget> {
    (0..)
        .zip(copies)
        .map(|(index, copy)| WindowTarget {
            id: FIRST_COPY_TARGET_ID - index,
            ..WindowTarget::folder(&copy.folder)
        })
        .collect()
}

fn source_view(source: &Source) -> CopySourceView {
    CopySourceView {
        repository: source.repository.to_string_lossy().into_owned(),
        name: isolation::folder_name(&source.repository),
        branch: source.branch.clone(),
        branches: source.branches.clone(),
        left_behind: (source.uncommitted > 0).then(|| {
            trn!(
                source.uncommitted,
                "{0} fichier non commité du projet ne sera pas dans la copie.",
                "{0} fichiers non commités du projet ne seront pas dans la copie."
            )
        }),
    }
}

fn copy_view(listed: ListedCopy) -> CopyView {
    let ListedCopy {
        copy,
        state: read,
        session,
        cannot_integrate,
        running,
    } = listed;
    let (state_label, loss, branch) = match read {
        Ok((now, loss)) => (
            copy_state_label(&now, &copy.base),
            (!loss.is_empty()).then(|| loss_view(loss, &copy.base)),
            now.branch,
        ),
        Err(sentence) => (sentence, None, None),
    };
    let folder = copy.folder.to_string_lossy().into_owned();
    let log = Some(prepare::log_path(&copy)).filter(|log| log.is_file());
    CopyView {
        ports_label: copy
            .ports
            .map(|ports| tr!("Ports {0}", ports.label()).to_string()),
        preparation: preparation_view(prepare::status(&copy), log),
        teardown_failed: copy.teardown_failed.clone(),
        folder_label: present::tilde(&folder),
        folder,
        title: copy.title,
        branch: branch.unwrap_or(copy.branch),
        base: copy.base,
        state_label,
        cannot_integrate,
        loss,
        session: session.map(|session| CopySessionView {
            title: session_names::shown_title(&session),
            state: state(session.state),
            state_label: session.state.label().to_string(),
            session_id: session.session_id,
        }),
        created_at: copy.created_at,
        running_sentence: match running.as_slice() {
            [] => None,
            [command] => Some(tr!("{0} s’arrêtera avec son terminal.", command)),
            commands => Some(tr!(
                "{0} s’arrêteront avec leurs terminaux.",
                commands.join(", ")
            )),
        },
    }
}

fn preparation_view(status: Status, log: Option<PathBuf>) -> CopyPreparationView {
    let (state, sentence, last_line) = match status {
        Status::Ready => (CopyPreparationState::Ready, String::new(), String::new()),
        Status::Running { step, last_line } => (
            CopyPreparationState::Running,
            tr!("Préparation : {0}", step).to_string(),
            last_line,
        ),
        Status::RunningElsewhere => (
            CopyPreparationState::RunningElsewhere,
            tr!("Préparation en cours dans l'autre Mirador").to_string(),
            String::new(),
        ),
        Status::Failed(reason) => (
            CopyPreparationState::Failed,
            tr!("La préparation a échoué : {0}", reason).to_string(),
            String::new(),
        ),
        Status::Stopped => (
            CopyPreparationState::Stopped,
            tr!("Préparation arrêtée avant la fin").to_string(),
            String::new(),
        ),
    };
    CopyPreparationView {
        state,
        sentence,
        last_line,
        log: log.map(|log| log.to_string_lossy().into_owned()),
    }
}

/// « Préparée par pnpm install puis pnpm db:migrate », « Sans commande de préparation ».
fn settings_summary(settings: &CopySettings) -> String {
    if settings.setup.is_empty() {
        tr!("Sans commande de préparation").to_string()
    } else {
        tr!("Préparée par {0}", settings.setup.join(" · "))
    }
}

/// What the question before a project's commands says, one item a line.
fn commands_view(
    repository: &str,
    path: &Path,
    commands: &ProjectCommands,
    file: &Path,
) -> CopyCommandsView {
    let file = file
        .strip_prefix(path)
        .map(|relative| relative.to_string_lossy().into_owned())
        .unwrap_or_else(|_| present::tilde(&file.to_string_lossy()));
    let mut lines = vec![tr!(
        "{0}, dans {1}, demande de lancer ces commandes dans chaque copie, avec vos droits :",
        file,
        folder_label(path)
    )];
    if !commands.setup.is_empty() {
        lines.push(tr!("À la création : {0}", commands.setup.join(" · ")));
    }
    if !commands.teardown.is_empty() {
        lines.push(tr!("À la suppression : {0}", commands.teardown.join(" · ")));
    }
    lines.push(
        tr!("Mirador les lance seulement avec votre accord, demandé de nouveau si elles changent.")
            .to_string(),
    );
    CopyCommandsView {
        repository: repository.to_string(),
        sentence: lines.join("\n"),
        setup: commands.setup.clone(),
        teardown: commands.teardown.clone(),
    }
}

/// The folder's own name, as the project's lines say it.
fn folder_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| present::tilde(&path.to_string_lossy()))
}

/// One item a line, for the help of the copy's line.
fn settings_detail(settings: &CopySettings) -> String {
    let mut lines = vec![tr!(
        "Fichiers ignorés recopiés : {0}",
        settings.files.join(", ")
    )];
    if !settings.setup.is_empty() {
        lines.push(tr!("Préparation : {0}", settings.setup.join(" · ")));
    }
    if !settings.teardown.is_empty() {
        lines.push(tr!("Nettoyage : {0}", settings.teardown.join(" · ")));
    }
    lines.push(if settings.ports == 0 {
        tr!("Aucun port réservé").to_string()
    } else {
        trn!(
            settings.ports,
            "{0} port réservé, dans PORT",
            "{0} ports réservés, le premier dans PORT"
        )
    });
    lines.push(if settings.read_from.is_empty() {
        tr!("Réglage : celui de Mirador, aucun fichier du projet").to_string()
    } else {
        tr!(
            "Réglage lu dans : {0}",
            settings
                .read_from
                .iter()
                .map(|file| present::tilde(&file.to_string_lossy()))
                .collect::<Vec<_>>()
                .join(", ")
        )
    });
    lines.join("\n")
}

fn loss_view(loss: Loss, base: &str) -> CopyLossView {
    CopyLossView {
        files: loss.uncommitted.try_into().unwrap_or(u32::MAX),
        commits: loss.unmerged.try_into().unwrap_or(u32::MAX),
        sentence: loss.sentence(base),
    }
}

/// « 3 fichiers non commités · 2 commits à intégrer · en retard de 4 commits sur main ».
fn copy_state_label(state: &CopyState, base: &str) -> String {
    let mut parts = Vec::new();
    if !state.folder_exists {
        parts.push(tr!("Dossier supprimé hors de Mirador").to_string());
    }
    if state.uncommitted > 0 {
        parts.push(uncommitted_files(state.uncommitted));
    }
    if state.ahead > 0 {
        parts.push(trn!(
            state.ahead,
            "{0} commit à intégrer",
            "{0} commits à intégrer"
        ));
    }
    if parts.is_empty() {
        parts.push(tr!("Rien à intégrer").to_string());
    }
    if state.behind > 0 {
        parts.push(trn!(
            state.behind,
            "en retard de {0} commit sur {1}",
            "en retard de {0} commits sur {1}",
            base
        ));
    }
    parts.join(" · ")
}

pub(crate) fn removed_sentence(removed: &Removed) -> String {
    let sentence = match (&removed.branch_kept, &removed.last_commit) {
        (Some(branch), _) => tr!(
            "Copie supprimée. Sa branche {0}, ouverte ailleurs, est conservée.",
            branch
        ),
        (None, Some(commit)) => tr!(
            "Copie supprimée. Dernier commit de sa branche : {0}.",
            commit
        ),
        (None, None) => tr!("Copie supprimée.").to_string(),
    };
    if removed.stopped.is_empty() {
        return sentence;
    }
    let stopped = tr!(
        "Arrêté dans ses terminaux : {0}.",
        removed.stopped.join(", ")
    );
    format!("{sentence} {stopped}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirador_core::editor_windows::{EditorWindow, assign};

    fn copy(name: &str) -> IsolatedCopy {
        IsolatedCopy {
            folder: PathBuf::from(format!("/home/.mirador/copies/atelier/{name}")),
            repository: "/code/atelier".into(),
            branch: format!("mirador/{name}"),
            base: "main".into(),
            start_in: PathBuf::new(),
            title: "Export PDF".into(),
            created_at: 1,
            ports: None,
            preparation: None,
            torn_down: false,
            teardown_failed: None,
            teardown: Vec::new(),
        }
    }

    #[test]
    fn a_copy_tells_where_it_stands() {
        let now = |uncommitted, ahead, behind| {
            copy_state_label(
                &CopyState {
                    folder_exists: true,
                    branch: Some("mirador/x".into()),
                    uncommitted,
                    ahead,
                    behind,
                    base_exists: true,
                },
                "main",
            )
        };
        assert_eq!(now(0, 0, 0), "Rien à intégrer");
        assert_eq!(
            now(3, 2, 4),
            "3 fichiers non commités · 2 commits à intégrer · en retard de 4 commits sur main"
        );
        assert_eq!(
            now(0, 0, 1),
            "Rien à intégrer · en retard de 1 commit sur main"
        );
        assert_eq!(
            copy_state_label(&CopyState::default(), "main"),
            "Dossier supprimé hors de Mirador"
        );
    }

    #[test]
    fn a_copy_whose_state_is_unknown_is_still_listed() {
        let view = copy_view(ListedCopy {
            copy: copy("export-pdf"),
            state: Err("Git a refusé : x".into()),
            session: None,
            cannot_integrate: Some("Git a refusé : x".into()),
            running: vec!["pnpm dev".into()],
        });
        assert_eq!(view.state_label, "Git a refusé : x");
        assert_eq!(view.branch, "mirador/export-pdf");
        assert_eq!(view.loss, None);
        assert_eq!(
            view.running_sentence.as_deref(),
            Some("pnpm dev s’arrêtera avec son terminal.")
        );
    }

    /// The window of a copy named like a workspace is not taken for that workspace's.
    #[test]
    fn a_copys_window_is_its_own() {
        let mut targets = vec![WindowTarget {
            id: 7,
            name: "Atelier".into(),
            ..WindowTarget::folder(Path::new("/code/atelier"))
        }];
        targets.extend(copy_targets(&[copy("export-pdf"), copy("corrige-atelier")]));
        let windows = [
            EditorWindow::titled("app.rs — corrige-atelier"),
            EditorWindow::titled("Corrige l’export atelier — export-pdf"),
            EditorWindow::titled("app.rs — atelier"),
        ];
        let found = assign(&windows, &targets);
        assert_eq!(found[2], Some(7));
        assert!(found[..2].iter().all(|id| id.is_some_and(is_copy_target)));
        assert_ne!(found[0], found[1]);
    }
}
