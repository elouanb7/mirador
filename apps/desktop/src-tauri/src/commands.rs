//! The commands the interface calls, one per action. Each follows a click or a key press: the
//! interface never answers a request on its own, and neither does this file. Calls that wait
//! (the editor, files, the small model) run off the main thread.

use crate::desktop::{self, Mirador};
use crate::views::{self, Answers};
use crate::{hook, shortcut};
use mirador_core::tr;
use mirador_ffi as ffi;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

pub(crate) type CommandResult<T> = Result<T, String>;

pub(crate) fn core(mirador: &Mirador) -> CommandResult<Arc<ffi::MiradorCore>> {
    mirador.core.clone().ok_or_else(|| {
        mirador
            .start_error
            .clone()
            .unwrap_or_else(|| tr!("Le cœur de Mirador n’a pas démarré.").to_string())
    })
}

/// Runs a core call on a worker thread; the core's errors are sentences to show as they are.
pub(crate) async fn off_main<T: Send + 'static>(
    mirador: &Mirador,
    call: impl FnOnce(&ffi::MiradorCore) -> Result<T, ffi::CoreError> + Send + 'static,
) -> CommandResult<T> {
    let core = core(mirador)?;
    tauri::async_runtime::spawn_blocking(move || call(&core).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn get_state(mirador: State<'_, Mirador>) -> views::AppState {
    mirador.state()
}

// MARK: Requests

#[tauri::command]
pub async fn allow(mirador: State<'_, Mirador>, id: i64) -> CommandResult<()> {
    off_main(&mirador, move |core| core.allow(id)).await
}

#[tauri::command]
pub async fn allow_always(
    mirador: State<'_, Mirador>,
    id: i64,
    rule_index: u32,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.allow_always(id, rule_index)).await
}

#[tauri::command]
pub async fn deny(mirador: State<'_, Mirador>, id: i64) -> CommandResult<()> {
    off_main(&mirador, move |core| core.deny(id)).await
}

#[tauri::command]
pub async fn answer_questions(
    mirador: State<'_, Mirador>,
    id: i64,
    answers: Answers,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.answer_questions(id, answers)).await
}

/// « Ouvrir dans Cursor » : the request goes back to the editor, which opens the workspace.
/// A request of a session Mirador runs (Sessions sans éditeur) is answered in the chat instead:
/// the main window comes up on its conversation (the Mac's `AppModel.openInEditor`).
#[tauri::command]
pub async fn open_in_editor(
    app: AppHandle,
    mirador: State<'_, Mirador>,
    id: i64,
) -> CommandResult<()> {
    let in_chat = off_main(&mirador, move |core| {
        let pending = core.snapshot().map(|s| s.pending).unwrap_or_default();
        match desktop::chat_session_of_request(&pending, id) {
            Some(session_id) => Ok(Some(session_id)),
            None => core.open_in_editor(id).map(|()| None),
        }
    })
    .await?;
    if let Some(session_id) = in_chat {
        desktop::show_conversation(&app, &session_id);
    }
    Ok(())
}

// MARK: Workspaces

#[tauri::command]
pub async fn workspace_requests(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
) -> CommandResult<Vec<views::RequestView>> {
    let now = ffi::current_time_ms();
    off_main(&mirador, move |core| core.workspace_requests(workspace_id))
        .await
        .map(|list| list.into_iter().map(|r| views::request(r, now)).collect())
}

#[tauri::command]
pub async fn workspace_sessions(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
) -> CommandResult<Vec<views::SessionView>> {
    let now = ffi::current_time_ms();
    off_main(&mirador, move |core| core.workspace_sessions(workspace_id))
        .await
        .map(|list| list.into_iter().map(|s| views::session(s, now)).collect())
}

/// Every workspace, the set-aside ones too (Réglages › Workspaces).
#[tauri::command]
pub async fn all_workspaces(
    mirador: State<'_, Mirador>,
) -> CommandResult<Vec<views::WorkspaceView>> {
    let now = ffi::current_time_ms();
    off_main(&mirador, |core| core.all_workspaces())
        .await
        .map(|list| list.into_iter().map(|w| views::workspace(w, now)).collect())
}

#[tauri::command]
pub async fn validate_workspace(mirador: State<'_, Mirador>, id: i64) -> CommandResult<()> {
    off_main(&mirador, move |core| core.validate_workspace(id)).await
}

#[tauri::command]
pub async fn ignore_workspace(mirador: State<'_, Mirador>, id: i64) -> CommandResult<()> {
    off_main(&mirador, move |core| core.ignore_workspace(id)).await
}

#[tauri::command]
pub async fn restore_workspace(mirador: State<'_, Mirador>, id: i64) -> CommandResult<()> {
    off_main(&mirador, move |core| core.restore_workspace(id)).await
}

/// « Créer un workspace pour ce dossier » on a session of « Non classé ».
#[tauri::command]
pub async fn create_workspace_for_session(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<i64> {
    off_main(&mirador, move |core| {
        core.create_workspace_for_session(session_id)
    })
    .await
}

// MARK: Ponctuelle (core `one_off`)

/// « Marquer ponctuelle » (`true`) or « Remettre dans Non classé » (`false`) on a session no
/// workspace covers: out of « Non classé », no workspace made; its requests still come.
#[tauri::command]
pub async fn set_session_one_off(
    mirador: State<'_, Mirador>,
    session_id: String,
    one_off: bool,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.set_session_one_off(session_id, one_off)
    })
    .await
}

/// « Toujours ponctuel dans ce dossier » : the session's folder joins « Dossiers ponctuels ».
/// Returns it, `~/…`.
#[tauri::command]
pub async fn keep_folder_one_off(
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<String> {
    off_main(&mirador, move |core| core.keep_folder_one_off(session_id)).await
}

/// « Retirer » in « Dossiers ponctuels » (the folder's full path).
#[tauri::command]
pub async fn remove_one_off_folder(mirador: State<'_, Mirador>, path: String) -> CommandResult<()> {
    off_main(&mirador, move |core| core.remove_one_off_folder(path)).await
}

#[tauri::command]
pub async fn one_off_settings(
    mirador: State<'_, Mirador>,
) -> CommandResult<views::OneOffSettingsView> {
    // `mirador-ffi` keeps the view in a private module: read field by field.
    off_main(&mirador, |core| {
        let view = core.one_off_settings()?;
        Ok(views::OneOffSettingsView {
            folders: view
                .folders
                .into_iter()
                .map(|f| views::OneOffFolderView {
                    path: f.path,
                    label: f.label,
                })
                .collect(),
            scratch_folder: view.scratch_folder,
            scratch_is_default: view.scratch_is_default,
            default_scratch_folder: view.default_scratch_folder,
            editor_name: view.editor_name,
        })
    })
    .await
}

/// The folder of « Sans workspace » (absolute or `~/…`); `None` or empty for the default one.
/// Errors are sentences.
#[tauri::command]
pub async fn set_scratch_folder(
    mirador: State<'_, Mirador>,
    path: Option<String>,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.set_scratch_folder(path)).await
}

/// « Sans workspace » : the request in the scratch folder (made if needed), in the editor
/// chosen in Réglages, filled in there (the user sends it).
#[tauri::command]
pub async fn launch_without_workspace(
    mirador: State<'_, Mirador>,
    text: String,
    editor_id: Option<String>,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.launch_without_workspace(text, editor_id)
    })
    .await
}

/// « Épingler » / « Désépingler » : first in the sidebar (pinning also validates).
#[tauri::command]
pub async fn pin_workspace(
    mirador: State<'_, Mirador>,
    id: i64,
    pinned: bool,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.set_workspace_pinned(id, pinned)).await
}

/// « Ouvrir dans Cursor » on a workspace page: the whole workspace.
#[tauri::command]
pub async fn open_workspace(mirador: State<'_, Mirador>, workspace_id: i64) -> CommandResult<()> {
    off_main(&mirador, move |core| core.open_workspace(workspace_id)).await
}

/// « Détecter les workspaces » : reads the editors' recent folders again.
#[tauri::command]
pub async fn detect_workspaces(mirador: State<'_, Mirador>) -> CommandResult<()> {
    off_main(&mirador, |core| core.detect_workspaces()).await
}

/// Shows a workspace folder (`~/…` as the core writes it) in the file manager.
#[tauri::command]
pub fn reveal_folder(app: AppHandle, folder: String) -> CommandResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let path = match folder.strip_prefix("~") {
        Some(rest) => {
            let rest = rest.trim_start_matches(['/', '\\']);
            mirador_core::paths::home().join(rest)
        }
        None => PathBuf::from(&folder),
    };
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| tr!("Impossible d’ouvrir {0} : {1}", folder, e))
}

// MARK: Command bar

#[tauri::command]
pub async fn suggest_project(
    mirador: State<'_, Mirador>,
    text: String,
) -> CommandResult<views::ProjectSuggestion> {
    off_main(&mirador, move |core| core.suggest_project(text))
        .await
        .map(views::suggestion)
}

#[tauri::command]
pub async fn settle_project(
    mirador: State<'_, Mirador>,
    text: String,
    model_answer: Option<String>,
) -> CommandResult<views::ProjectSuggestion> {
    off_main(&mirador, move |core| {
        core.settle_project(text, model_answer)
    })
    .await
    .map(views::suggestion)
}

/// The cascade of « Choix du projet » (Jev, Claude Haiku, Ollama, as switched on): the
/// preselected workspace when one answer is confident, otherwise three choices. Waits on the
/// network.
#[tauri::command]
pub async fn pick_project(
    mirador: State<'_, Mirador>,
    text: String,
) -> CommandResult<views::ProjectSuggestion> {
    off_main(&mirador, move |core| core.pick_project(text, None))
        .await
        .map(views::suggestion)
}

/// Before `pick_project`: the cascade's first pick, for `settle_project`.
#[tauri::command]
pub async fn pick_with_fallback(
    mirador: State<'_, Mirador>,
    text: String,
) -> CommandResult<Option<String>> {
    off_main(&mirador, move |core| Ok(core.pick_with_fallback(text))).await
}

/// « Lancer » : the workspace in the editor, the request filled in there (the user sends it).
#[tauri::command]
pub async fn launch(
    mirador: State<'_, Mirador>,
    workspace_id: i64,
    text: String,
    suggested_id: Option<i64>,
    editor_id: Option<String>,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.launch(workspace_id, text, suggested_id, editor_id)
    })
    .await
}

/// « Ouvrir dans Cursor » on a session: looking at it from Mirador ends « À relire » (core
/// `review`), then the editor opens its conversation. A session Mirador runs has no editor: the
/// main window comes up, its chat on the conversation (the Mac's `AppModel.openSession`).
#[tauri::command]
pub async fn open_session(
    app: AppHandle,
    mirador: State<'_, Mirador>,
    session_id: String,
) -> CommandResult<()> {
    let id = session_id.clone();
    let in_chat = off_main(&mirador, move |core| {
        if core.hosted_session(id.clone()).is_some_and(|h| h.running) {
            return Ok(true);
        }
        // The editor opens even when the store could not note it.
        let _ = core.mark_session_read(id.clone());
        core.open_session(id).map(|()| false)
    })
    .await?;
    if in_chat {
        desktop::show_conversation(&app, &session_id);
    }
    Ok(())
}

// MARK: Réglages

#[tauri::command]
pub async fn update_settings(
    mirador: State<'_, Mirador>,
    settings: views::SettingsView,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        let mut current = core.settings()?;
        views::apply_settings(&mut current, settings);
        core.update_settings(current)
    })
    .await
}

/// Reads a shortcut typed in Réglages and returns it as the core stores it (« ⌃⌥Space »).
#[tauri::command]
pub fn normalize_shortcut(text: String) -> CommandResult<String> {
    shortcut::parse(&text)
        .map(|keys| keys.stored())
        .ok_or_else(|| {
            tr!("Raccourci non reconnu. Exemples : Ctrl+Alt+Espace, Ctrl+Maj+K.").to_string()
        })
}

/// The editors of the VS Code family Mirador knows, installed first (Réglages › Éditeurs,
/// first setup). Scans the apps folders: off the main thread.
#[tauri::command]
pub async fn editors(mirador: State<'_, Mirador>) -> CommandResult<Vec<views::EditorView>> {
    off_main(&mirador, |core| Ok(core.editors()))
        .await
        .map(|list| list.into_iter().map(views::editor).collect())
}

#[tauri::command]
pub fn signal_swatches() -> Vec<views::Swatch> {
    ffi::signal_swatches()
        .into_iter()
        .map(views::swatch)
        .collect()
}

/// « Langue » : the languages Mirador speaks, after « Système » (`SettingsView.language` null).
#[tauri::command]
pub fn interface_languages() -> Vec<views::LanguageOption> {
    ffi::interface_languages()
        .into_iter()
        .map(|option| views::LanguageOption {
            code: option.code,
            name: option.name,
        })
        .collect()
}

/// « Monnaie » : the currencies after « Système » (`SettingsView.currency` null), and the rate.
#[tauri::command]
pub fn currency_menu() -> views::CurrencyMenu {
    let menu = ffi::currency_menu();
    views::CurrencyMenu {
        system_label: menu.system_label,
        options: menu
            .options
            .into_iter()
            .map(|option| views::CurrencyOption {
                code: option.code,
                label: option.label,
            })
            .collect(),
        status: menu.status,
    }
}

fn hook_path_text() -> Option<String> {
    hook::hook_path().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn claude_integration(
    mirador: State<'_, Mirador>,
) -> CommandResult<views::IntegrationStatus> {
    off_main(&mirador, |core| {
        let hook = hook_path_text();
        let status = core.claude_integration(hook.clone().unwrap_or_default());
        Ok(views::integration(status, hook))
    })
    .await
}

/// Writes Mirador's hooks into `~/.claude/settings.json`, after the core's `.bak` copy. The
/// interface calls it only after its confirmation dialog.
#[tauri::command]
pub async fn connect_claude_code(
    mirador: State<'_, Mirador>,
    replace_notifications: bool,
    remove_other_apps: bool,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        let hook = hook_path_text().unwrap_or_default();
        core.connect_claude_code(hook, replace_notifications, remove_other_apps)
    })
    .await
}

#[tauri::command]
pub async fn disconnect_claude_code(mirador: State<'_, Mirador>) -> CommandResult<()> {
    off_main(&mirador, |core| core.disconnect_claude_code()).await
}

#[tauri::command]
pub async fn allow_rules(mirador: State<'_, Mirador>) -> CommandResult<Vec<views::AllowRuleView>> {
    off_main(&mirador, |core| core.allow_rules())
        .await
        .map(|list| list.into_iter().map(views::allow_rule).collect())
}

#[tauri::command]
pub async fn remove_allow_rule(
    mirador: State<'_, Mirador>,
    file: String,
    rule: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.remove_allow_rule(file, rule)).await
}

#[tauri::command]
pub async fn allow_rule_targets(
    mirador: State<'_, Mirador>,
) -> CommandResult<Vec<views::RuleTargetView>> {
    off_main(&mirador, |core| core.allow_rule_targets())
        .await
        .map(|list| list.into_iter().map(views::rule_target).collect())
}

/// What `text` would add to `file`: nothing is written.
#[tauri::command]
pub async fn draft_allow_rules(
    mirador: State<'_, Mirador>,
    file: String,
    text: String,
) -> CommandResult<views::RuleDraftView> {
    off_main(&mirador, move |core| core.draft_allow_rules(file, text))
        .await
        .map(views::rule_draft)
}

/// « Ajouter … règles », on its click: written after a copy of the file.
#[tauri::command]
pub async fn add_allow_rules(
    mirador: State<'_, Mirador>,
    file: String,
    text: String,
) -> CommandResult<views::AddedRulesView> {
    off_main(&mirador, move |core| core.add_allow_rules(file, text))
        .await
        .map(|added| views::AddedRulesView {
            message: added.message,
            left: added.left,
        })
}

// MARK: Windows

#[tauri::command]
pub fn show_main(app: AppHandle) {
    desktop::show_main(&app);
}

/// « Quitter quand même », after the question that sessions at work would stop.
#[tauri::command]
pub fn quit(app: AppHandle, stopping: bool) {
    crate::hosted::quit(&app, stopping);
}

/// « Réduire » in the floating window: it comes back with the next request.
#[tauri::command]
pub fn hide_float(app: AppHandle) {
    desktop::hide_float(&app);
}

/// The floating window's content measured `height` (logical pixels).
#[tauri::command]
pub fn fit_float(app: AppHandle, height: f64) {
    desktop::fit_float(&app, height);
}

/// Asks for a fresh state (after the window comes back, for instance).
#[tauri::command]
pub fn refresh(app: AppHandle) {
    app.state::<Mirador>().request_refresh();
}
