//! « Copies isolées » as the apps see them: a task launched in a copy of its project, and the
//! copies a workspace's page lists, opens, integrates and removes. The work is in
//! `mirador_core::isolation`; this file words it. Every write follows the user's click, and
//! every call here runs git or waits for the editor: off the main thread.

use super::chat_tools::{ChatSessionChoice, ChatTarget};
use super::editor_windows::EditorWindowInfo;
use super::{CoreError, MiradorCore, SessionState, failed, session_names, state};
use mirador_core::chat_tools::compose;
use mirador_core::editor_windows::{WindowTarget, macos_bundle_id};
use mirador_core::isolation::{
    self, CopyState, IsolatedCopy, ListedCopy, Loss, Removed, Source, uncommitted_files,
};
use mirador_core::model::{Session, Snapshot, Workspace};
use mirador_core::{launcher, present, tr, trn};
use std::path::{Path, PathBuf};

/// The ids of the copies' windows, below [`mirador_core::editor_windows::FOLDER_TARGET_ID`]:
/// never a workspace's.
const FIRST_COPY_TARGET_ID: i64 = -2;

/// A repository of the project, where a copy can be made.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CopyChoice {
    pub repository: String,
    /// `None`: the branch checked out.
    pub base: Option<String>,
}

/// The request as written, with what goes with it: put together once the copy is there, so
/// that each file is the copy's own.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CopyTask {
    pub text: String,
    /// Relative to the workspace's first folder, as the composer picks them.
    pub mentions: Vec<String>,
    /// Absolute paths.
    pub attachments: Vec<String>,
}

/// The copy is open in the editor: [`MiradorCore::fill_copy_request`] takes `request` there
/// once its window has come.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

/// What removing a copy would destroy. Handed back as it is to confirm.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CopyLossView {
    pub files: u32,
    pub commits: u32,
    /// « 3 fichiers non commités et 2 commits absents de main seront perdus. »
    pub sentence: String,
}

/// The session last active in a copy.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CopySessionView {
    pub session_id: String,
    pub title: String,
    pub state: SessionState,
    pub state_label: String,
}

/// A copy, as its workspace's page lists it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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
}

#[uniffi::export]
impl MiradorCore {
    /// The repositories of a workspace where a copy can be made; none without git.
    pub fn copy_sources(&self, workspace_id: i64) -> Result<Vec<CopySourceView>, CoreError> {
        let sources = self.handle.copy_sources(workspace_id).map_err(failed)?;
        Ok(sources.iter().map(source_view).collect())
    }

    /// « Lancer », in a copy: makes it, then opens it in the workspace's editor (or `editor_id`,
    /// picked in « Lancer »'s menu). The request is filled in by [`Self::fill_copy_request`],
    /// once the copy's window is in front (the extension's link goes to the window in front,
    /// whichever it is). A copy that could not be opened is taken back.
    pub fn launch_in_copy(
        &self,
        workspace_id: i64,
        copy: CopyChoice,
        task: CopyTask,
        suggested_id: Option<i64>,
        editor_id: Option<String>,
    ) -> Result<CopyLaunch, CoreError> {
        let editor = self.chosen_launch_editor(Some(workspace_id), editor_id.as_deref())?;
        if !task.text.trim().is_empty() {
            // What the editor would refuse is refused before anything is made.
            launcher::extension_link(&editor, Some(&task.text), None)
                .map_err(|e| failed(e.to_string()))?;
        }
        let copy = self.make_copy(workspace_id, &copy, &task)?;
        let opened = self
            .request_in_copy(workspace_id, &copy, &copy.folder, &task)
            .and_then(|request| {
                launcher::extension_link(&editor, Some(&request), None)
                    .map_err(|e| failed(e.to_string()))?;
                launcher::open_workspace(&editor, &copy.folder)
                    .map_err(|e| failed(e.to_string()))?;
                Ok(request)
            });
        let request = self.or_take_back(&copy, opened)?;
        self.learn(&task, workspace_id, suggested_id);
        let folder = copy.folder.to_string_lossy().into_owned();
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

    /// « Lancer dans Mirador », in a copy: makes it, then starts the session there. Returns the
    /// session's id. A copy whose session did not start is taken back.
    pub fn launch_hosted_in_copy(
        &self,
        workspace_id: i64,
        copy: CopyChoice,
        task: CopyTask,
        suggested_id: Option<i64>,
        choice: ChatSessionChoice,
    ) -> Result<String, CoreError> {
        let copy = self.make_copy(workspace_id, &copy, &task)?;
        let start = copy.working_folder();
        let started = self
            .request_in_copy(workspace_id, &copy, &start, &task)
            .and_then(|request| {
                self.handle
                    .start_hosted_session(&start, &request, &choice.into())
                    .map_err(failed)
            });
        let session_id = self.or_take_back(&copy, started)?;
        self.learn(&task, workspace_id, suggested_id);
        Ok(session_id)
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

    /// « Supprimer » on a copy: its folder and its branch. Refused, with what would be lost,
    /// unless `accepted` is the loss the user read and confirmed ([`CopyView::loss`]). Returns
    /// what was done, in a sentence.
    pub fn remove_copy(
        &self,
        folder: String,
        accepted: Option<CopyLossView>,
    ) -> Result<String, CoreError> {
        let accepted = accepted.map(|loss| Loss {
            uncommitted: loss.files as usize,
            unmerged: loss.commits as usize,
        });
        let removed = self
            .handle
            .remove_copy(Path::new(&folder), accepted)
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
    fn make_copy(
        &self,
        workspace_id: i64,
        choice: &CopyChoice,
        task: &CopyTask,
    ) -> Result<IsolatedCopy, CoreError> {
        self.handle
            .create_copy(
                workspace_id,
                Path::new(&choice.repository),
                choice.base.as_deref(),
                &task.text,
            )
            .map_err(failed)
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
        compose::compose(start, &task.text, &mentions, &files).map_err(|e| failed(e.to_string()))
    }

    /// A copy nothing was launched in goes away with the error: no work is in it yet.
    fn or_take_back<T>(
        &self,
        copy: &IsolatedCopy,
        launched: Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        launched.inspect_err(|_| {
            let _ = self.handle.remove_copy(&copy.folder, None);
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
    CopyView {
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
    }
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

fn removed_sentence(removed: &Removed) -> String {
    if let Some(branch) = &removed.branch_kept {
        return tr!(
            "Copie supprimée. Sa branche {0}, ouverte ailleurs, est conservée.",
            branch
        );
    }
    match &removed.last_commit {
        Some(commit) => tr!(
            "Copie supprimée. Dernier commit de sa branche : {0}.",
            commit
        ),
        None => tr!("Copie supprimée.").to_string(),
    }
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
        });
        assert_eq!(view.state_label, "Git a refusé : x");
        assert_eq!(view.branch, "mirador/export-pdf");
        assert_eq!(view.loss, None);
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
