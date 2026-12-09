//! « Renommer… » and « Épingler » on a session. The core does the work: the name goes into the
//! session's transcript as Claude Code's extension writes it, the pin into Mirador's base.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use tauri::State;

/// Returns the name as written (spaces around taken off); the core's refusal is a sentence to
/// show as it is (« Le nom ne peut pas être vide. »).
#[tauri::command]
pub async fn rename_session(
    mirador: State<'_, Mirador>,
    session_id: String,
    name: String,
) -> CommandResult<String> {
    off_main(&mirador, move |core| core.rename_session(session_id, name)).await
}

#[tauri::command]
pub async fn set_session_pinned(
    mirador: State<'_, Mirador>,
    session_id: String,
    pinned: bool,
) -> CommandResult<()> {
    off_main(&mirador, move |core| {
        core.set_session_pinned(session_id, pinned)
    })
    .await
}
