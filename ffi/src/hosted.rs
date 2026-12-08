//! « Sessions sans éditeur (essai) », as Swift sees them (the Windows and Linux app gets the
//! same calls). The work is in `mirador_core::hosted` and the server; this file only crosses
//! the bridge. Every call below follows the user's click or ↩: nothing is written into a
//! session on its own.

use super::chat_tools::{ChatTarget, sends_command};
use super::{CoreError, MiradorCore, failed, open_then_link};
use mirador_core::hosted::{self, DialogKind};
use mirador_core::model::Workspace;
use mirador_core::{editors, follow_up, launcher};

/// Where a hosted session runs, as the lists name it.
pub const HOST_NAME: &str = "Mirador";
/// Why an editor's path (open, paste) is refused for a session Mirador runs.
pub const RUNS_IN_MIRADOR: &str = "Cette session tourne dans Mirador : elle se suit dans le chat, et « Reprendre dans Cursor » l’arrête avant de la rouvrir dans l’éditeur.";

/// A blocking screen of Claude Code (`mirador_core::hosted::DialogKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum TerminalDialogKind {
    FolderTrust,
    Theme,
    Login,
    ApiKey,
    BypassPermissions,
    McpServers,
    McpServer,
    Permission,
    Continue,
}

/// What Claude Code waits for in its terminal, and the buttons that answer it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct TerminalDialogView {
    pub kind: TerminalDialogKind,
    pub title: String,
    pub detail: String,
    /// The buttons' words, the main one first (`answer_hosted_dialog` takes the index). Empty
    /// when it is answered elsewhere: « Arrêter » is then the only way out.
    pub actions: Vec<String>,
}

/// A session Mirador started in this run.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct HostedSessionView {
    pub session_id: String,
    pub running: bool,
    /// « Lancée dans Mirador, arrêtée quand Mirador quitte », or how it ended.
    pub status_label: String,
    /// What Claude Code waits for in its terminal; `None` most of the time.
    pub dialog: Option<TerminalDialogView>,
    /// The terminal's last lines, when the session ended on its own (they tell why); empty
    /// otherwise.
    pub screen_tail: Vec<String>,
    /// The editor « Reprendre dans … » opens (« Cursor »).
    pub editor_name: String,
    /// Milliseconds.
    pub started_at: i64,
}

#[uniffi::export]
impl MiradorCore {
    /// « Lancer dans Mirador » : Claude Code in the workspace's first folder (or the scratch
    /// folder of « Sans workspace », made if needed), in a terminal Mirador owns, with the
    /// user's request as its first message. Returns the session id: the chat shows it at once.
    /// Off the main thread (the login environment is read the first time, up to a few seconds).
    pub fn launch_hosted(
        &self,
        target: ChatTarget,
        text: String,
        suggested_id: Option<i64>,
    ) -> Result<String, CoreError> {
        let folder = match &target {
            ChatTarget::Scratch => self.handle.ready_scratch_folder().map_err(failed)?,
            ChatTarget::Workspace { .. } => self
                .chat_folder(&target)
                .ok_or_else(|| failed("Dossier du workspace introuvable."))?,
            ChatTarget::Session { .. } => {
                return Err(failed(
                    "Une nouvelle session part d’un projet, pas d’une conversation.",
                ));
            }
        };
        let session_id = self
            .handle
            .start_hosted_session(&folder, &text)
            .map_err(failed)?;
        if let ChatTarget::Workspace { workspace_id } = target {
            if suggested_id != Some(workspace_id) {
                // As with « Lancer » : the user's pick teaches the project picker.
                let _ = self.remember_example(&text, workspace_id);
            }
        }
        Ok(session_id)
    }

    /// Where a session Mirador started stands; `None` for the others (and for those of a
    /// previous run). Quick: fine on the main thread.
    pub fn hosted_session(&self, session_id: String) -> Option<HostedSessionView> {
        let status = self.handle.hosted().status(&session_id)?;
        // A permission the hooks brought is answered on its card in the chat: the same prompt
        // in the terminal is not shown twice.
        let hook_asks = self
            .handle
            .snapshot()
            .is_ok_and(|s| s.pending.iter().any(|r| r.session_id == session_id));
        let dialog = status
            .dialog
            .filter(|kind| !(hook_asks && *kind == DialogKind::Permission))
            .map(dialog_view);
        let ended_alone = status.exit.as_ref().is_some_and(|exit| !exit.by_mirador);
        Some(HostedSessionView {
            running: status.is_running(),
            status_label: match &status.exit {
                None => "Lancée dans Mirador, arrêtée quand Mirador quitte".to_string(),
                Some(exit) => exit.label(),
            },
            dialog,
            screen_tail: if ended_alone { status.tail } else { Vec::new() },
            editor_name: self.resume_editor(&session_id).name,
            started_at: status.started_at,
            session_id,
        })
    }

    /// The user's message (after ↩), into the session's terminal: pasted, then Enter. Checked
    /// as a follow-up is (a `/` command only when it works as a message). Waits a tenth of a
    /// second between the paste and Enter: off the main thread.
    pub fn send_to_hosted(&self, session_id: String, text: String) -> Result<(), CoreError> {
        let cwd = self.handle.hosted().status(&session_id).map(|s| s.cwd);
        let text = follow_up::validate_with(&text, |text| sends_command(text, cwd.as_deref()))
            .map_err(|e| failed(e.to_string()))?;
        self.handle
            .hosted()
            .send(&session_id, &text)
            .map_err(|e| failed(e.to_string()))?;
        // The chat shows « En cours » at once; the hooks and the transcript follow.
        self.handle.scan_transcripts();
        Ok(())
    }

    /// « Interrompre » : Échap in the session's terminal (Claude stops its turn).
    pub fn interrupt_hosted(&self, session_id: String) -> Result<(), CoreError> {
        self.handle
            .hosted()
            .interrupt(&session_id)
            .map_err(|e| failed(e.to_string()))
    }

    /// A dialog's button (`action`: its index in `TerminalDialogView.actions`): its key, sent
    /// only if Claude Code still shows that dialog.
    pub fn answer_hosted_dialog(
        &self,
        session_id: String,
        kind: TerminalDialogKind,
        action: u32,
    ) -> Result<(), CoreError> {
        self.handle
            .hosted()
            .answer_dialog(&session_id, dialog_kind(kind), action as usize)
            .map_err(|e| failed(e.to_string()))
    }

    /// « Arrêter » : the session ends as when its terminal is closed (a few seconds at most).
    /// Off the main thread.
    pub fn stop_hosted(&self, session_id: String) -> Result<(), CoreError> {
        self.handle
            .hosted()
            .stop(&session_id, hosted::STOP_GRACE)
            .map_err(|e| failed(e.to_string()))
    }

    /// « Reprendre dans Cursor » : the hosted process stops first, then the editor opens the
    /// session's folder (its workspace) and the extension's link `session=<id>` brings the same
    /// conversation back. Also for a session Mirador ran before (already stopped). Off the
    /// main thread (waits for the process, then the editor).
    ///
    /// What this relies on, to check by hand in the trial:
    /// - Two Claude Code processes never write the same session: the hosted one is gone before
    ///   the editor is asked (the call fails otherwise). It got the hang-up and had a few
    ///   seconds to save its transcript.
    /// - The extension opens a conversation by id from the transcripts of the window's folder
    ///   (`~/.claude/projects/<folder>/<id>.jsonl`), the very file the hosted `claude` wrote:
    ///   the history is the same and continues there. A window opened on another folder would
    ///   not find it, hence the session's own folder (or its workspace) first.
    /// - A conversation started by the CLI (`entrypoint` « cli ») is listed and resumed by the
    ///   extension as its own ones are.
    pub fn resume_hosted_in_editor(&self, session_id: String) -> Result<(), CoreError> {
        let hosted = self.handle.hosted();
        if hosted.is_running(&session_id) {
            hosted
                .stop(&session_id, hosted::STOP_GRACE)
                .map_err(|e| failed(e.to_string()))?;
        }
        if hosted.is_running(&session_id) {
            return Err(failed(
                "La session tourne encore : rien n’est ouvert dans l’éditeur.",
            ));
        }
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let session = snapshot
            .session(&session_id)
            .ok_or_else(|| failed("Session introuvable."))?;
        let target = snapshot
            .workspace(session.workspace_id)
            .map(Workspace::open_target)
            .unwrap_or_else(|| session.cwd.clone());
        let editor = self.resume_editor(&session_id);
        let link = launcher::extension_link(&editor, None, Some(&session_id))
            .map_err(|e| failed(e.to_string()))?;
        open_then_link(&editor, &target, &link)?;
        hosted.forget(&session_id);
        Ok(())
    }

    /// Mirador quits: every hosted session ends (the hang-up, then the hard way after a few
    /// seconds). Blocks until they are gone.
    pub fn stop_all_hosted(&self) {
        self.handle.hosted().stop_all(hosted::STOP_GRACE);
    }
}

impl MiradorCore {
    /// The editor that continues a hosted session: its workspace's when the Claude Code
    /// extension can open a conversation there, else the one chosen in Réglages.
    fn resume_editor(&self, session_id: &str) -> editors::Editor {
        let editor = self.handle.editor_for_session(session_id);
        if editor.can_launch() {
            editor
        } else {
            self.editor()
        }
    }
}

fn dialog_view(kind: DialogKind) -> TerminalDialogView {
    TerminalDialogView {
        kind: match kind {
            DialogKind::FolderTrust => TerminalDialogKind::FolderTrust,
            DialogKind::Theme => TerminalDialogKind::Theme,
            DialogKind::Login => TerminalDialogKind::Login,
            DialogKind::ApiKey => TerminalDialogKind::ApiKey,
            DialogKind::BypassPermissions => TerminalDialogKind::BypassPermissions,
            DialogKind::McpServers => TerminalDialogKind::McpServers,
            DialogKind::McpServer => TerminalDialogKind::McpServer,
            DialogKind::Permission => TerminalDialogKind::Permission,
            DialogKind::Continue => TerminalDialogKind::Continue,
        },
        title: kind.title().to_string(),
        detail: kind.detail().to_string(),
        actions: kind.actions().iter().map(|a| a.label.to_string()).collect(),
    }
}

fn dialog_kind(kind: TerminalDialogKind) -> DialogKind {
    match kind {
        TerminalDialogKind::FolderTrust => DialogKind::FolderTrust,
        TerminalDialogKind::Theme => DialogKind::Theme,
        TerminalDialogKind::Login => DialogKind::Login,
        TerminalDialogKind::ApiKey => DialogKind::ApiKey,
        TerminalDialogKind::BypassPermissions => DialogKind::BypassPermissions,
        TerminalDialogKind::McpServers => DialogKind::McpServers,
        TerminalDialogKind::McpServer => DialogKind::McpServer,
        TerminalDialogKind::Permission => DialogKind::Permission,
        TerminalDialogKind::Continue => DialogKind::Continue,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_kinds_cross_the_bridge_both_ways() {
        for kind in [
            DialogKind::FolderTrust,
            DialogKind::Theme,
            DialogKind::Login,
            DialogKind::ApiKey,
            DialogKind::BypassPermissions,
            DialogKind::McpServers,
            DialogKind::McpServer,
            DialogKind::Permission,
            DialogKind::Continue,
        ] {
            let view = dialog_view(kind);
            assert_eq!(dialog_kind(view.kind), kind);
            assert_eq!(view.actions.len(), kind.actions().len());
        }
        assert_eq!(
            dialog_view(DialogKind::FolderTrust).actions,
            ["Faire confiance au dossier"]
        );
    }
}
