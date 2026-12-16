//! The editor's windows as Swift sees them: which window shows which workspace (thumbnails,
//! « Ouvrir dans Cursor »), and the checks before a follow-up message is typed into one. The
//! matching rules are in `mirador_core::editor_windows`, shared with Windows and Linux.

use super::isolation::is_copy_target;
use super::{CoreError, MiradorCore, failed};
use mirador_core::editor_windows::{self as rules, EditorWindow, WindowTarget};
use mirador_core::follow_up::{self, SendKey};
use mirador_core::{editors, tr};

/// One editor window, as the system describes it. Lists of them go front to back.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EditorWindowInfo {
    pub title: String,
    /// The file the window shows (`AXDocument` on macOS): a path or a `file://` URL; `None`
    /// when the system does not tell.
    pub document: Option<String>,
    /// The editor showing it (`EditorView.id`), when known: some put the folder first in
    /// their titles.
    #[uniffi(default = None)]
    pub editor_id: Option<String>,
}

/// What one editor window shows: its workspace, and the folder when it is one folder of a
/// `.code-workspace` opened alone.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EditorWindowMatch {
    pub workspace_id: Option<i64>,
    /// The folder's path (« …/nord-connect »): opening it brings this window back.
    pub folder_alone: Option<String>,
    /// Its name, as the window's title shows it.
    pub folder_alone_name: Option<String>,
}

/// What the app needs to type a follow-up message, once the core has checked it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FollowUpPlan {
    /// The message to paste: trimmed, checked.
    pub text: String,
    /// The editor to find, among the running apps (bundle identifier on macOS).
    pub editor_bundle_identifier: String,
    /// « Cursor », « Windsurf ».
    pub editor_name: String,
    /// The accessible name of the extension's message box.
    pub input_label: String,
    /// Send with Cmd+Enter instead of Enter (the extension's `useCtrlEnterToSend`).
    pub send_with_modifier: bool,
    /// The conversation's name, as its tab shows it (see [`window_shows_conversation`]).
    pub conversation_title: Option<String>,
}

/// The editor window titled `window_title` shows the conversation `conversation_title` in front
/// (`mirador_core::follow_up::window_shows_conversation`).
#[uniffi::export]
pub fn window_shows_conversation(window_title: String, conversation_title: String) -> bool {
    follow_up::window_shows_conversation(&window_title, &conversation_title)
}

#[uniffi::export]
impl MiradorCore {
    /// For each window (same order), the workspace it shows; `None` for the others. Each
    /// workspace gets one window at most.
    pub fn match_editor_windows(&self, windows: Vec<EditorWindowInfo>) -> Vec<Option<i64>> {
        let targets = self.window_targets();
        rules::assign(&self.editor_windows(windows), &targets)
            .into_iter()
            .map(|id| id.filter(|id| !is_copy_target(*id)))
            .collect()
    }

    /// As [`Self::match_editor_windows`], with the folder a window shows when it is one folder
    /// of a `.code-workspace` opened alone (shown on its picture; « Ouvrir » opens that folder).
    pub fn match_editor_windows_detailed(
        &self,
        windows: Vec<EditorWindowInfo>,
    ) -> Vec<EditorWindowMatch> {
        let targets = self.window_targets();
        let windows = self.editor_windows(windows);
        rules::assign(&windows, &targets)
            .into_iter()
            .zip(&windows)
            .map(|(id, window)| {
                let folder = id
                    .and_then(|id| targets.iter().find(|t| t.id == id))
                    .and_then(|target| rules::folder_opened_alone(window, target));
                EditorWindowMatch {
                    workspace_id: id.filter(|id| !is_copy_target(*id)),
                    folder_alone: folder.map(|f| f.to_string_lossy().into_owned()),
                    folder_alone_name: folder
                        .and_then(|f| f.file_name())
                        .map(|n| n.to_string_lossy().into_owned()),
                }
            })
            .collect()
    }

    /// Opens one folder of a workspace alone in its editor (the window already open on it comes
    /// back). Waits for the editor: call it off the main thread.
    pub fn open_workspace_folder(
        &self,
        workspace_id: i64,
        folder: String,
    ) -> Result<(), CoreError> {
        self.handle
            .open_workspace_folder(workspace_id, std::path::Path::new(&folder))
            .map_err(failed)
    }

    /// The window to bring to the front for a workspace: its position in `windows`; `None`
    /// when no window shows it (then the editor opens the folder instead).
    pub fn editor_window_for_workspace(
        &self,
        workspace_id: i64,
        windows: Vec<EditorWindowInfo>,
    ) -> Option<u32> {
        let targets = self.window_targets();
        rules::window_for(&self.editor_windows(windows), &targets, workspace_id).map(|i| i as u32)
    }

    /// The window of a session's conversation: its copy's when it works in one
    /// (`isolation`), its workspace's, else a window open on the session's folder.
    pub fn editor_window_for_session(
        &self,
        session_id: String,
        windows: Vec<EditorWindowInfo>,
    ) -> Option<u32> {
        let snapshot = self.handle.snapshot().ok()?;
        let session = snapshot.session(&session_id)?;
        if let Some(copy) = self.handle.copy_holding(&session.cwd) {
            return self.window_of_copy(&copy.folder, windows);
        }
        let mut targets = self.window_targets();
        let id = match session.workspace_id {
            Some(id) if targets.iter().any(|t| t.id == id) => id,
            _ => {
                targets.push(WindowTarget::folder(&session.cwd));
                rules::FOLDER_TARGET_ID
            }
        };
        rules::window_for(&self.editor_windows(windows), &targets, id).map(|i| i as u32)
    }

    /// The bundle identifier of the editor chosen in Réglages for new sessions.
    pub fn editor_bundle_identifier(&self) -> String {
        rules::macos_bundle_id(&self.editor())
    }

    /// The bundle identifier of the app a session runs in (else its workspace's editor).
    pub fn session_bundle_identifier(&self, session_id: String) -> String {
        rules::macos_bundle_id(&self.handle.editor_for_session(&session_id))
    }

    /// Checks a follow-up message before anything is typed: the setting is on, the session runs
    /// in the editor's extension, the message can be sent as it is.
    pub fn follow_up_plan(
        &self,
        session_id: String,
        text: String,
    ) -> Result<FollowUpPlan, CoreError> {
        if self.handle.hosted().is_running(&session_id) {
            // Its messages go into its own terminal (`send_to_hosted`), never pasted in an editor.
            return Err(failed(super::hosted::runs_in_mirador()));
        }
        let settings = self.handle.app_settings().map_err(failed)?;
        if !settings.follow_up_messages {
            return Err(failed(tr!(
                "Le message de suivi est désactivé dans Réglages › Fenêtres de Cursor."
            )));
        }
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let session = snapshot
            .session(&session_id)
            .ok_or_else(|| failed(tr!("Session introuvable.")))?;
        let editor = self.handle.editor_for_session(&session_id);
        if !follow_up::runs_in_editor(session.entrypoint.as_deref()) || !editor.can_launch() {
            return Err(failed(tr!(
                "Cette session ne tourne pas dans l'extension de {0} : le message ne peut pas y être tapé.",
                editor.name
            )));
        }
        // A `/` command goes only when it works as a message (not `/clear`, nor a dialog).
        let text = follow_up::validate_with(&text, |text| {
            super::chat_tools::sends_command(text, Some(&session.cwd))
        })
        .map_err(|e| failed(e.to_string()))?;
        Ok(FollowUpPlan {
            text,
            editor_bundle_identifier: rules::macos_bundle_id(&editor),
            editor_name: editor.name.clone(),
            input_label: follow_up::INPUT_LABEL.to_string(),
            send_with_modifier: follow_up::send_key(&editor) == SendKey::ModifiedEnter,
            conversation_title: session.title.clone(),
        })
    }
}

impl MiradorCore {
    /// Every workspace of the registry, the set-aside ones too, and the isolated copies: a
    /// window open on one of them must not be taken for another workspace's.
    fn window_targets(&self) -> Vec<WindowTarget> {
        self.handle
            .all_workspaces()
            .unwrap_or_default()
            .iter()
            .map(WindowTarget::from)
            .chain(self.copy_targets())
            .collect()
    }

    /// The position of the window open on a copy (`isolation`).
    pub(crate) fn window_of_copy(
        &self,
        folder: &std::path::Path,
        windows: Vec<EditorWindowInfo>,
    ) -> Option<u32> {
        let targets = self.window_targets();
        let id = targets
            .iter()
            .find(|t| is_copy_target(t.id) && t.root.starts_with(folder))?
            .id;
        rules::window_for(&self.editor_windows(windows), &targets, id).map(|i| i as u32)
    }

    /// The windows as the rules see them, with the title order of the editor showing each.
    fn editor_windows(&self, windows: Vec<EditorWindowInfo>) -> Vec<EditorWindow> {
        let all = self.handle.editors();
        windows
            .into_iter()
            .map(|w| {
                let folder_first = w
                    .editor_id
                    .as_deref()
                    .and_then(|id| all.iter().find(|e| e.id == id))
                    .is_some_and(|e| e.folder_first_titles);
                EditorWindow {
                    title: w.title,
                    document_path: w.document.as_deref().and_then(rules::document_path),
                    folder_first,
                }
            })
            .collect()
    }
}

/// The bundle identifier of an editor (`EditorView.id`), for the editor picked in a settings
/// view; empty when unknown.
#[uniffi::export]
pub fn bundle_identifier_of_editor(editor_id: String) -> String {
    editors::known(&editor_id)
        .or_else(|| editors::by_id(&mirador_core::paths::home(), &editor_id))
        .map(|e| rules::macos_bundle_id(&e))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_identifiers_follow_the_editor() {
        assert_eq!(
            bundle_identifier_of_editor("cursor".into()),
            "com.todesktop.230313mzl4w4u92"
        );
        assert_eq!(
            bundle_identifier_of_editor("vscode".into()),
            "com.microsoft.VSCode"
        );
    }
}
