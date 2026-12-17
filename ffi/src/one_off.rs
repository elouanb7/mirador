//! « Ponctuelle » and « Sans workspace », as Swift sees them. The work is in
//! `mirador_core::one_off`; this file only crosses the bridge.

use super::{CoreError, MiradorCore, failed, open_then_link};
use mirador_core::{launcher, present};
use std::path::{Path, PathBuf};

/// A folder of « Dossiers ponctuels ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OneOffFolderView {
    /// The full path, to hand back to `remove_one_off_folder`.
    pub path: String,
    /// `~/…` under the home folder.
    pub label: String,
}

/// Réglages › Workspaces › « Dossiers ponctuels ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OneOffSettingsView {
    /// In the order they were added.
    pub folders: Vec<OneOffFolderView>,
    /// Where « Sans workspace » starts a conversation, `~/…` under the home folder.
    pub scratch_folder: String,
    /// The default one (`default_scratch_folder`) is in use.
    pub scratch_is_default: bool,
    /// « ~/Mirador »: what « Par défaut » goes back to.
    pub default_scratch_folder: String,
    /// The editor « Sans workspace » opens (the one chosen in Réglages).
    pub editor_name: String,
}

#[uniffi::export]
impl MiradorCore {
    /// « Marquer ponctuelle » (`true`) or « Remettre dans Non classé » (`false`) on a session
    /// no workspace covers. Its requests still reach the notch. The listener is told.
    pub fn set_session_one_off(&self, session_id: String, one_off: bool) -> Result<(), CoreError> {
        self.handle
            .set_session_one_off(&session_id, one_off)
            .map_err(failed)
    }

    /// « Toujours ponctuel dans ce dossier » on a session: its folder (that one, not its
    /// subfolders) joins « Dossiers ponctuels »; every session started there is one-off unless
    /// a workspace covers it. Returns the folder, `~/…`. The listener is told.
    pub fn keep_folder_one_off(&self, session_id: String) -> Result<String, CoreError> {
        self.handle
            .keep_folder_one_off(&session_id)
            .map(|folder| present::tilde(&folder.to_string_lossy()))
            .map_err(failed)
    }

    /// « Retirer » in « Dossiers ponctuels » (`OneOffFolderView.path`): its sessions go back
    /// to « Non classé ». The listener is told.
    pub fn remove_one_off_folder(&self, path: String) -> Result<(), CoreError> {
        self.handle
            .remove_one_off_folder(Path::new(&path))
            .map_err(failed)
    }

    /// « Dossiers ponctuels » and the folder of « Sans workspace ».
    pub fn one_off_settings(&self) -> Result<OneOffSettingsView, CoreError> {
        let settings = self.handle.one_off_settings().map_err(failed)?;
        let label = |path: &PathBuf| present::tilde(&path.to_string_lossy());
        Ok(OneOffSettingsView {
            folders: settings
                .folders
                .iter()
                .map(|folder| OneOffFolderView {
                    path: folder.to_string_lossy().into_owned(),
                    label: label(folder),
                })
                .collect(),
            scratch_folder: label(&settings.scratch),
            scratch_is_default: settings.scratch_is_default,
            default_scratch_folder: label(&settings.default_scratch),
            editor_name: self.editor().name,
        })
    }

    /// The folder of « Sans workspace »: an absolute path or `~/…`; `None` or empty goes back
    /// to the default (`~/Mirador`). Errors are sentences. The listener is told.
    pub fn set_scratch_folder(&self, path: Option<String>) -> Result<(), CoreError> {
        self.handle
            .set_scratch_folder(path.as_deref())
            .map(|_| ())
            .map_err(failed)
    }

    /// « Sans workspace » : a new conversation in the scratch folder (created if needed), in
    /// the editor chosen in Réglages (or `editor_id`, picked in « Lancer »'s menu), with the
    /// request filled in (not sent: the user sends it). Its session is one-off. Waits for the
    /// editor: call it off the main thread.
    pub fn launch_without_workspace(
        &self,
        text: String,
        editor_id: Option<String>,
    ) -> Result<(), CoreError> {
        let editor = self.chosen_launch_editor(None, editor_id.as_deref())?;
        let folder = self.handle.ready_scratch_folder().map_err(failed)?;
        self.open_prefilled(&editor, &folder, &text)
    }
}

impl MiradorCore {
    /// Opens `target` (a workspace's file or folder, the scratch folder) in `editor`, then the
    /// extension with `text` filled in.
    pub(crate) fn open_prefilled(
        &self,
        editor: &mirador_core::editors::Editor,
        target: &Path,
        text: &str,
    ) -> Result<(), CoreError> {
        let link = launcher::extension_link(editor, Some(text), None)
            .map_err(|e| failed(e.to_string()))?;
        open_then_link(editor, target, &link)
    }
}
