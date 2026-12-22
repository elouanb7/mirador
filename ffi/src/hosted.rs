//! « Sessions sans éditeur (essai) », as Swift sees them (the Windows and Linux app gets the
//! same calls). The work is in `mirador_core::hosted` and the server; this file only crosses
//! the bridge. Every call below follows the user's click or ↩: nothing is written into a
//! session on its own.

use super::chat_tools::{ChatSessionChoice, ChatTarget, PermissionModeKind, sends_command};
use super::{CoreError, MiradorCore, RequestKind, RequestView, failed, open_then_link};
use mirador_core::hosted::{self, DialogKind, ShownDialog};
use mirador_core::model::{PermissionMode, Snapshot, TerminalDialog};
use mirador_core::terminals::CLOSE_GRACE;
use mirador_core::{editors, follow_up, launcher, present, tr};
use std::path::PathBuf;

/// Where a hosted session runs, as the lists name it.
pub const HOST_NAME: &str = "Mirador";
/// Why an editor's path (open, paste) is refused for a session Mirador runs.
pub fn runs_in_mirador() -> &'static str {
    tr!(
        "Cette session tourne dans Mirador : elle se suit dans le chat, et « Reprendre dans Cursor » l’arrête avant de la rouvrir dans l’éditeur."
    )
}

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
    /// This screen's number, what `answer_hosted_dialog` answers: a card left from an earlier
    /// screen never answers the next one.
    #[uniffi(default = 0)]
    pub id: u64,
    /// A permission prompt's own lines, as the terminal draws them (the tool, the command): to
    /// show as code. Empty for the other screens.
    #[uniffi(default = [])]
    pub prompt: Vec<String>,
}

/// A session Mirador started in this run.
#[derive(Debug, Clone, PartialEq, Eq, Hash, uniffi::Record)]
pub struct HostedSessionView {
    pub session_id: String,
    pub running: bool,
    /// « Lancée dans Mirador, continue quand Mirador quitte » (its keeper holds it; « arrêtée
    /// quand Mirador quitte » without one), or how it ended.
    pub status_label: String,
    /// What Claude Code waits for in its terminal; `None` most of the time.
    pub dialog: Option<TerminalDialogView>,
    /// The terminal's last lines, when the session ended on its own (they tell why); empty
    /// otherwise.
    pub screen_tail: Vec<String>,
    /// The editor « Reprendre dans … » opens (« Cursor »).
    pub editor_name: String,
    /// « API · DeepSeek » for a session paid with a key.
    #[uniffi(default = None)]
    pub account_label: Option<String>,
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
        choice: ChatSessionChoice,
    ) -> Result<String, CoreError> {
        let folder = match &target {
            ChatTarget::Scratch => self.handle.ready_scratch_folder().map_err(failed)?,
            ChatTarget::Workspace { .. } => self
                .chat_folder(&target)
                .ok_or_else(|| failed(tr!("Dossier du workspace introuvable.")))?,
            ChatTarget::Session { .. } => {
                return Err(failed(tr!(
                    "Une nouvelle session part d’un projet, pas d’une conversation."
                )));
            }
        };
        let choice = choice.into();
        self.ready_keys(self.handle.needs_key(&choice));
        let session_id = self
            .handle
            .start_hosted_session(&folder, &text, &choice)
            .map_err(failed)?;
        if let ChatTarget::Workspace { workspace_id } = target {
            if suggested_id != Some(workspace_id) {
                // As with « Lancer » : the user's pick teaches the project picker.
                let _ = self.remember_example(&text, workspace_id);
            }
        }
        Ok(session_id)
    }

    /// « API · DeepSeek » for a session of Mirador's paid with a key, running or not; `None`: the
    /// subscription.
    pub fn session_account_label(&self, session_id: String) -> Option<String> {
        Some(self.handle.session_account(&session_id)?.label())
    }

    /// Where a session Mirador started stands; `None` for the others (and for those of a
    /// previous run). Quick: fine on the main thread.
    pub fn hosted_session(&self, session_id: String) -> Option<HostedSessionView> {
        let status = self.handle.hosted().status(&session_id)?;
        // A permission the hooks brought is answered on its card in the chat: the same prompt
        // in the terminal is not shown twice (`hosted::waiting`).
        let dialog = status
            .dialog
            .filter(|shown| {
                !hosted::waiting::held_by_hook(shown, self.handle.hook_waits(&session_id))
            })
            .map(|shown| dialog_view(shown, status.prompt.clone()));
        let ended_alone = status.exit.as_ref().is_some_and(|exit| !exit.by_mirador);
        Some(HostedSessionView {
            running: status.is_running(),
            status_label: match &status.exit {
                None if self.handle.hosted().survives(&session_id) => {
                    tr!("Lancée dans Mirador, continue quand Mirador quitte").to_string()
                }
                None => tr!("Lancée dans Mirador, arrêtée quand Mirador quitte").to_string(),
                Some(exit) => exit.label(),
            },
            dialog,
            screen_tail: if ended_alone { status.tail } else { Vec::new() },
            editor_name: self.resume_editor(&session_id).name,
            account_label: self.session_account_label(session_id.clone()),
            started_at: status.started_at,
            session_id,
        })
    }

    /// The user's message (after ↩), into the session's terminal: typed, then Enter. Checked
    /// as a follow-up is (a `/` command only when it works as a message). `pasted`: what the user
    /// pasted in Mirador's field, as it was then: Claude is told a long one comes from elsewhere,
    /// as from a terminal. An error: the message did not go, Mirador's field keeps it. A tenth of a
    /// second, a few seconds at most: off the main thread.
    pub fn send_to_hosted(
        &self,
        session_id: String,
        text: String,
        pasted: Vec<String>,
    ) -> Result<(), CoreError> {
        let cwd = self.handle.hosted().status(&session_id).map(|s| s.cwd);
        let text = follow_up::validate_with(&text, |text| sends_command(text, cwd.as_deref()))
            .map_err(|e| failed(e.to_string()))?;
        self.handle
            .hosted()
            .send(&session_id, &text, &pasted)
            .map_err(|e| failed(e.to_string()))?;
        // The chat shows « En cours » at once; the hooks and the transcript follow.
        self.handle.scan_transcripts();
        Ok(())
    }

    /// Another permission mode for a session running in Mirador, picked by the user in the
    /// chat: in its terminal, even while Claude works; for « Accès complet », between two turns, its
    /// process stops then resumes the same conversation. Off the main thread (a few seconds at
    /// most).
    pub fn change_hosted_mode(
        &self,
        session_id: String,
        mode: PermissionModeKind,
    ) -> Result<(), CoreError> {
        self.ready_keys(self.handle.session_account(&session_id).is_some());
        self.handle
            .change_hosted_mode(&session_id, mode.into())
            .map_err(failed)
    }

    /// Another model, effort or Ultracode for a session running in Mirador, picked by the user in
    /// the chat, even while Claude works: for that session only. Off the main thread (about a
    /// second).
    pub fn change_hosted_choice(
        &self,
        session_id: String,
        choice: ChatSessionChoice,
    ) -> Result<(), CoreError> {
        self.handle
            .change_hosted_choice(&session_id, &choice.into())
            .map_err(failed)
    }

    /// What « Accès complet » would mean for this session, before it changes to it. Reads the
    /// copies' records: off the main thread.
    pub fn full_access_notice_for(&self, session_id: String) -> String {
        self.handle.full_access_notice(&session_id)
    }

    /// « Interrompre » : Échap in the session's terminal (Claude stops its turn).
    pub fn interrupt_hosted(&self, session_id: String) -> Result<(), CoreError> {
        self.handle
            .hosted()
            .interrupt(&session_id)
            .map_err(|e| failed(e.to_string()))
    }

    /// A screen's button, clicked by the user (in the chat, the notch or the window): its key
    /// (`action`: its index in `TerminalDialogView.actions`), sent only if the screen
    /// `dialog_id` still waits, and once.
    pub fn answer_hosted_dialog(
        &self,
        session_id: String,
        dialog_id: u64,
        action: u32,
    ) -> Result<(), CoreError> {
        self.handle
            .hosted()
            .answer_dialog(&session_id, dialog_id, action as usize)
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
            return Err(failed(tr!(
                "La session tourne encore : rien n’est ouvert dans l’éditeur."
            )));
        }
        let snapshot = self.handle.snapshot().map_err(failed)?;
        let session = snapshot
            .session(&session_id)
            .ok_or_else(|| failed(tr!("Session introuvable.")))?;
        let target = self.session_target(&snapshot, session);
        let editor = self.resume_editor(&session_id);
        let link = launcher::extension_link(&editor, None, Some(&session_id))
            .map_err(|e| failed(e.to_string()))?;
        open_then_link(&editor, &target, &link)?;
        hosted.forget(&session_id);
        Ok(())
    }

    /// « Continuer dans Mirador » : a conversation of the editor goes on in a terminal Mirador
    /// owns (`claude --resume <id>`, same conversation, same id), followed and written from the
    /// chat. The editor's tab holding it is asked to leave first (as when its window closes),
    /// only when Claude neither works nor waits there; refused when a terminal or another
    /// program holds it. « Reprendre dans Cursor » gives it back. Off the main thread (a few
    /// seconds at most).
    pub fn continue_in_mirador(&self, session_id: String) -> Result<(), CoreError> {
        self.ready_keys(self.handle.session_account(&session_id).is_some());
        self.handle
            .continue_in_mirador(&session_id)
            .map_err(failed)?;
        self.handle.scan_transcripts();
        Ok(())
    }

    /// How many sessions Mirador runs work or wait for the user: « Quitter et arrêter les
    /// sessions » asks first when some do (those resting at their prompt lose nothing).
    pub fn hosted_sessions_at_work(&self) -> u32 {
        u32::try_from(self.handle.hosted_at_work().len()).unwrap_or(u32::MAX)
    }

    /// How many sessions at work a plain quit, or the relaunch of an update, would stop: those
    /// no keeper holds (none on macOS and Linux once `keep_hosted_sessions` was called).
    pub fn hosted_sessions_lost_on_quit(&self) -> u32 {
        u32::try_from(self.handle.hosted_lost_on_quit().len()).unwrap_or(u32::MAX)
    }

    /// At start, with the app's own `mirador-hook`: the sessions' terminals are held by keepers
    /// from now on, so they go on when Mirador quits or updates, and those kept while Mirador
    /// was closed come back. Off the main thread (it connects to them). Nothing on Windows.
    pub fn keep_hosted_sessions(&self, keeper_path: String) {
        self.handle.keep_hosted_sessions(PathBuf::from(keeper_path));
    }

    /// Mirador quits and keeps its sessions and terminals: the kept ones go on, those in Mirador's own
    /// process stop (the hang-up, then the hard way after a few seconds). Blocks until those
    /// are gone; at once when none.
    pub fn quit_keeping_hosted(&self) {
        self.handle.let_go_of_kept(hosted::STOP_GRACE, CLOSE_GRACE);
    }

    /// « Quitter et arrêter les sessions » : every hosted session and terminal ends (the hang-up, then the
    /// hard way after a few seconds), kept or not. Blocks until they are gone.
    pub fn stop_all_hosted(&self) {
        self.handle.stop_everything(hosted::STOP_GRACE, CLOSE_GRACE);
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

/// The number a terminal's screen takes in the queue of requests: negative, never a request's.
pub fn terminal_request_id(dialog_id: u64) -> i64 {
    -i64::try_from(dialog_id).unwrap_or(i64::MAX)
}

/// A terminal's screen as a card of the queue (`RequestKind::Terminal`): « projet · session »
/// as for a request, its title as the sentence, a permission's command as the code.
pub(crate) fn terminal_request_view(snapshot: &Snapshot, dialog: &TerminalDialog) -> RequestView {
    let session = snapshot.session(&dialog.session_id);
    let project = session.map(|s| present::project_name(snapshot, s));
    let title = session
        .and_then(|s| s.title.as_deref())
        .filter(|t| !t.is_empty());
    let shown = ShownDialog {
        kind: dialog.kind,
        id: dialog.id,
        since: dialog.since,
    };
    RequestView {
        id: terminal_request_id(dialog.id),
        kind: RequestKind::Terminal,
        label: present::session_label(project, title),
        workspace_id: snapshot
            .workspace(session.and_then(|s| s.workspace_id))
            .map(|w| w.id),
        project: project.unwrap_or(present::unsorted()).to_string(),
        session: title.map(str::to_string),
        sentence: dialog.kind.title().to_string(),
        detail: (!dialog.prompt.is_empty()).then(|| dialog.prompt.join("\n")),
        questions: Vec::new(),
        rules: Vec::new(),
        from_subagent: false,
        received_at: dialog.since,
        opens_in: HOST_NAME.to_string(),
        session_id: dialog.session_id.clone(),
        tool: None,
        callsign: super::session_callsign(snapshot, session),
        // Its session runs in Mirador: « Ouvrir » shows the chat.
        hosted: true,
        editor_prompt: None,
        terminal: Some(dialog_view(shown, dialog.prompt.clone())),
        full_access: session.and_then(|s| s.mode) == Some(PermissionMode::FullAccess),
    }
}

fn dialog_view(shown: ShownDialog, prompt: Vec<String>) -> TerminalDialogView {
    let kind = shown.kind;
    TerminalDialogView {
        id: shown.id,
        prompt,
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
        actions: kind
            .actions()
            .iter()
            .map(|a| mirador_core::i18n::translate(a.label))
            .collect(),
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
            let shown = ShownDialog {
                kind,
                id: 3,
                since: 0,
            };
            let view = dialog_view(shown, Vec::new());
            assert_eq!(format!("{:?}", view.kind), format!("{kind:?}"));
            assert_eq!(view.actions.len(), kind.actions().len());
            assert_eq!(view.id, 3);
        }
        let trust = ShownDialog {
            kind: DialogKind::FolderTrust,
            id: 1,
            since: 0,
        };
        assert_eq!(
            dialog_view(trust, Vec::new()).actions,
            ["Faire confiance au dossier"]
        );
    }

    #[test]
    fn a_terminal_screen_is_a_card_of_the_queue() {
        use mirador_core::model::{Session, SessionState};
        let snapshot = Snapshot {
            sessions: vec![Session {
                session_id: "h".into(),
                workspace_id: None,
                title: Some("Corrige le panier".into()),
                state: SessionState::Waiting,
                cwd: "/code/boutique".into(),
                transcript_path: None,
                entrypoint: Some("cli".into()),
                started_at: 0,
                last_activity_at: 0,
                summary: None,
                ended_at: None,
                last_prompt_at: None,
                agent: Default::default(),
                mode: None,
            }],
            ..Snapshot::default()
        };
        let dialog = TerminalDialog {
            id: 12,
            session_id: "h".into(),
            kind: DialogKind::Permission,
            since: 4_000,
            prompt: vec!["Bash command".into(), "  npm test".into()],
        };
        let card = terminal_request_view(&snapshot, &dialog);
        assert_eq!(card.id, -12);
        assert_eq!(card.kind, RequestKind::Terminal);
        assert_eq!(card.label, "Non classé · Corrige le panier");
        assert_eq!(card.sentence, DialogKind::Permission.title());
        assert_eq!(card.detail.as_deref(), Some("Bash command\n  npm test"));
        assert_eq!(
            (card.received_at, card.opens_in.as_str()),
            (4_000, "Mirador")
        );
        assert_eq!(card.callsign, "BOUTIQUE");
        let terminal = card.terminal.unwrap();
        assert_eq!(terminal.id, 12);
        assert_eq!(terminal.actions, ["Autoriser", "Refuser"]);
    }
}
