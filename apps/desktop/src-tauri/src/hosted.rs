//! « Sessions sans éditeur » in the chat, for Windows and Linux: Claude Code runs in a
//! terminal Mirador owns (core `hosted`: ConPTY on Windows, a pseudo-terminal on Linux), and the
//! chat is its window. These commands cross to `mirador-ffi`'s calls, the Mac's own; the work and
//! the words are the core's. Each follows the user's click or ↩: nothing is written into a
//! session on its own, no screen of Claude Code is answered on its own.

use crate::chat::TargetArg;
use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

/// Tells the main window to ask before a quit that would stop sessions at work.
const QUIT_EVENT: &str = "quit-question";

/// A blocking screen of Claude Code (`ffi::TerminalDialogKind`), as the interface names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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

impl TerminalDialogKind {
    fn from_ffi(kind: ffi::TerminalDialogKind) -> Self {
        match kind {
            ffi::TerminalDialogKind::FolderTrust => Self::FolderTrust,
            ffi::TerminalDialogKind::Theme => Self::Theme,
            ffi::TerminalDialogKind::Login => Self::Login,
            ffi::TerminalDialogKind::ApiKey => Self::ApiKey,
            ffi::TerminalDialogKind::BypassPermissions => Self::BypassPermissions,
            ffi::TerminalDialogKind::McpServers => Self::McpServers,
            ffi::TerminalDialogKind::McpServer => Self::McpServer,
            ffi::TerminalDialogKind::Permission => Self::Permission,
            ffi::TerminalDialogKind::Continue => Self::Continue,
        }
    }
}

/// What Claude Code waits for in its terminal, and the buttons that answer it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalDialogView {
    pub kind: TerminalDialogKind,
    pub title: String,
    pub detail: String,
    /// The buttons' words, the main one first (`answer_hosted_dialog` takes the index). Empty
    /// when it is answered elsewhere: « Arrêter » is then the only way out.
    pub actions: Vec<String>,
    /// This screen's number, what `answer_hosted_dialog` answers: a card left from an earlier
    /// screen never answers the next one.
    pub id: u64,
    /// A permission prompt's own lines (the tool, the command), to show as code.
    pub prompt: Vec<String>,
}

/// A session Mirador started in this run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostedSessionView {
    pub session_id: String,
    pub running: bool,
    /// « Lancée dans Mirador, arrêtée quand Mirador quitte », or how it ended.
    pub status_label: String,
    /// What Claude Code waits for in its terminal; `None` most of the time.
    pub dialog: Option<TerminalDialogView>,
    /// The terminal's last lines, when the session ended on its own; empty otherwise.
    pub screen_tail: Vec<String>,
    /// The editor « Reprendre dans … » opens (« Cursor »).
    pub editor_name: String,
    /// « API · DeepSeek » for a session paid with a key.
    pub account_label: Option<String>,
    /// Milliseconds.
    pub started_at: i64,
}

fn session_view(view: ffi::HostedSessionView) -> HostedSessionView {
    HostedSessionView {
        session_id: view.session_id,
        running: view.running,
        status_label: view.status_label,
        dialog: view.dialog.map(dialog_view),
        screen_tail: view.screen_tail,
        editor_name: view.editor_name,
        account_label: view.account_label,
        started_at: view.started_at,
    }
}

pub fn dialog_view(view: ffi::TerminalDialogView) -> TerminalDialogView {
    TerminalDialogView {
        kind: TerminalDialogKind::from_ffi(view.kind),
        title: view.title,
        detail: view.detail,
        actions: view.actions,
        id: view.id,
        prompt: view.prompt,
    }
}

/// « Lancer dans Mirador » : Claude Code in the project (or the scratch folder of « Sans
/// workspace »), in a terminal Mirador owns, with the user's request as its first message.
/// Returns the session id: the chat shows it at once. Reads the login environment the first
/// time (a few seconds at most).
#[tauri::command]
pub async fn launch_hosted(
    mirador: State<'_, Mirador>,
    target: TargetArg,
    text: String,
    suggested_id: Option<i64>,
    choice: ffi::ChatSessionChoice,
) -> CommandResult<String> {
    off_main(&mirador, move |core| {
        core.launch_hosted(target.ffi(), text, suggested_id, choice)
    })
    .await
}

/// « API · DeepSeek » for a session of Mirador's paid with a key, running or not (one of a previous
/// run has no `hosted_session`); `None`: the subscription.
#[tauri::command]
pub async fn session_account_label(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<Option<String>> {
    off_main(&mirador, move |core| {
        Ok(core.session_account_label(session_id))
    })
    .await
}

/// Another permission mode for a session Mirador runs, picked in the chat, even while Claude works;
/// for « Accès complet », between two turns, its process stops, then takes the same conversation up
/// again.
#[tauri::command]
pub async fn change_hosted_mode(
    mirador: State<'_, Mirador>,
    session_id: String,
    mode: ffi::PermissionModeKind,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.change_hosted_mode(session_id, mode)
    })
    .await
}

/// Another model, effort or Ultracode for a session Mirador runs, picked in the chat, even while
/// Claude works.
#[tauri::command]
pub async fn change_hosted_choice(
    mirador: State<'_, Mirador>,
    session_id: String,
    choice: ffi::ChatSessionChoice,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.change_hosted_choice(session_id, choice)
    })
    .await
}

/// What « Accès complet » would mean for this session, read before it changes to it.
#[tauri::command]
pub async fn hosted_full_access_notice(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<String> {
    off_main(&mirador, move |core| {
        Ok(core.full_access_notice_for(session_id))
    })
    .await
}

/// Where a session Mirador started stands; `None` for the others (and for those of a previous
/// run).
#[tauri::command]
pub async fn hosted_session(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<Option<HostedSessionView>> {
    off_main(&mirador, move |core| {
        Ok(core.hosted_session(session_id).map(session_view))
    })
    .await
}

/// The user's message (after ↩), into the session's terminal: typed, then Enter. `pasted`: what
/// they pasted in Mirador's field. Refused while Claude Code shows a screen (the Enter would answer
/// it).
#[tauri::command]
pub async fn send_to_hosted(
    mirador: State<'_, Mirador>,
    session_id: String,
    text: String,
    pasted: Vec<String>,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.send_to_hosted(session_id, text, pasted)
    })
    .await
}

/// « Interrompre » : Échap in the session's terminal (Claude stops its turn; the session stays).
#[tauri::command]
pub async fn interrupt_hosted(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.interrupt_hosted(session_id)).await
}

/// A button of the screen Claude Code shows (`dialog_id`: the screen's number, `action`: the
/// button's index), from the chat, the floating window or the main window: its key, sent only
/// if that screen still waits, and once.
#[tauri::command]
pub async fn answer_hosted_dialog(
    mirador: State<'_, Mirador>,
    session_id: String,
    dialog_id: u64,
    action: u32,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.answer_hosted_dialog(session_id, dialog_id, action)
    })
    .await
}

/// « Arrêter » : the session ends as when its terminal is closed (a few seconds at most).
#[tauri::command]
pub async fn stop_hosted(mirador: State<'_, Mirador>, session_id: String) -> CommandResult<()> {
    off_main(&mirador, move |core| core.stop_hosted(session_id)).await
}

/// « Reprendre dans Cursor » : the session stops in Mirador first, then the editor opens its
/// folder and the extension brings the same conversation back.
#[tauri::command]
pub async fn resume_hosted_in_editor(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.resume_hosted_in_editor(session_id)
    })
    .await
}

/// « Continuer dans Mirador » : the editor's conversation goes on in a terminal Mirador owns
/// (`claude --resume`); its idle tab in the editor is asked to leave first.
#[tauri::command]
pub async fn continue_in_mirador(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.continue_in_mirador(session_id)).await
}

/// Whether the sessions Mirador runs go on when it quits or updates: on Linux a keeper process
/// holds each one's terminal (core `hosted::keeper`). Not on Windows yet: they stop with it.
pub fn sessions_outlive_mirador() -> bool {
    cfg!(target_os = "linux")
}

/// At start, on Linux: the sessions' terminals are held by keepers from now on (`mirador-hook
/// keeper`, the install's own hook), and those kept while Mirador was closed come back. Off the
/// main thread: it connects to them.
pub fn keep_sessions(core: &std::sync::Arc<ffi::MiradorCore>) {
    if !sessions_outlive_mirador() {
        return;
    }
    let Some(program) = crate::hook::hook_path() else {
        return;
    };
    let core = std::sync::Arc::clone(core);
    let _ = std::thread::Builder::new()
        .name("mirador-keep-sessions".into())
        .spawn(move || core.keep_hosted_sessions(program.to_string_lossy().into_owned()));
}

/// Mirador quits, or closes for an update: the windows go, the kept sessions go on (Linux), the
/// others end (the hang-up a closed terminal sends, the hard way after a few seconds). Blocks
/// until those are gone; at once when none runs.
pub fn on_quit(app: &AppHandle) {
    let Some(core) = app.state::<Mirador>().core.clone() else {
        return;
    };
    for window in app.webview_windows().values() {
        let _ = window.hide();
    }
    // A copy being prepared says so: « Préparer à nouveau » at the next start.
    core.stop_copy_preparations();
    core.quit_keeping_hosted();
}

/// What the window asks before a quit that would stop sessions at work.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct QuitQuestion {
    /// The sessions that work or wait for the user, and would stop.
    count: u32,
    /// « Quitter et arrêter les sessions », rather than « Quitter Mirador ».
    stopping: bool,
}

/// The tray's « Quitter Mirador », or « Quitter et arrêter les sessions » (`stopping`): asked first
/// in the main window when sessions at work would stop (on Windows, any quit stops them); their
/// conversation is kept either way.
pub fn ask_to_quit(app: &AppHandle, stopping: bool) {
    let count = app.state::<Mirador>().core.as_ref().map_or(0, |core| {
        if stopping {
            core.hosted_sessions_at_work()
        } else {
            core.hosted_sessions_lost_on_quit()
        }
    });
    if count == 0 {
        return quit(app, stopping);
    }
    crate::desktop::show_main(app);
    let question = QuitQuestion { count, stopping };
    let _ = app.emit_to(crate::desktop::MAIN, QUIT_EVENT, question);
}

/// Mirador quits: `on_quit` does the rest, but for « Quitter et arrêter les sessions », where
/// every session ends, kept or not.
pub fn quit(app: &AppHandle, stopping: bool) {
    if stopping && let Some(core) = app.state::<Mirador>().core.clone() {
        for window in app.webview_windows().values() {
            let _ = window.hide();
        }
        core.stop_all_hosted();
    }
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_kinds_cross_both_ways() {
        for kind in [
            TerminalDialogKind::FolderTrust,
            TerminalDialogKind::Theme,
            TerminalDialogKind::Login,
            TerminalDialogKind::ApiKey,
            TerminalDialogKind::BypassPermissions,
            TerminalDialogKind::McpServers,
            TerminalDialogKind::McpServer,
            TerminalDialogKind::Permission,
            TerminalDialogKind::Continue,
        ] {
            // The names match the core's, one for one.
            let name = serde_json::to_value(kind).unwrap();
            let back: TerminalDialogKind = serde_json::from_value(name).unwrap();
            assert_eq!(back, kind);
        }
        assert_eq!(
            TerminalDialogKind::from_ffi(ffi::TerminalDialogKind::Permission),
            TerminalDialogKind::Permission
        );
        assert_eq!(
            serde_json::to_value(TerminalDialogKind::FolderTrust).unwrap(),
            "folderTrust"
        );
        let kind: TerminalDialogKind = serde_json::from_str("\"mcpServers\"").unwrap();
        assert_eq!(kind, TerminalDialogKind::McpServers);
    }

    #[test]
    fn a_session_view_in_json() {
        let view = session_view(ffi::HostedSessionView {
            session_id: "s1".into(),
            running: true,
            status_label: "Lancée dans Mirador, arrêtée quand Mirador quitte".into(),
            dialog: Some(ffi::TerminalDialogView {
                kind: ffi::TerminalDialogKind::FolderTrust,
                title: "Faire confiance à ce dossier ?".into(),
                detail: "Claude Code demande d’abord.".into(),
                actions: vec!["Faire confiance au dossier".into()],
                id: 7,
                prompt: Vec::new(),
            }),
            screen_tail: Vec::new(),
            editor_name: "Cursor".into(),
            account_label: Some("API · DeepSeek".into()),
            started_at: 1_000,
        });
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["sessionId"], "s1");
        assert_eq!(json["dialog"]["kind"], "folderTrust");
        assert_eq!(json["dialog"]["actions"][0], "Faire confiance au dossier");
        assert_eq!(json["dialog"]["id"], 7);
        assert_eq!(json["editorName"], "Cursor");
        assert_eq!(json["accountLabel"], "API · DeepSeek");
        assert_eq!(json["screenTail"], serde_json::json!([]));
    }
}
