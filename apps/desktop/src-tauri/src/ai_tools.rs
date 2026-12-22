//! « Réglages › Outils d'IA » for the web interface: the AI tools of this computer, the version of
//! their command line and its update. The core finds, words and updates them
//! (`mirador_core::ai_tools`, `mirador_core::tool_updates`); it tells the interface (a new state)
//! when a version is read and when an update starts or ends.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use tauri::State;

/// The tools Mirador follows, then those to come. Looks through the `PATH` and the apps folders.
#[tauri::command]
pub async fn ai_tools(mirador: State<'_, Mirador>) -> CommandResult<Vec<ffi::AiToolView>> {
    off_main(&mirador, |core| Ok(core.ai_tools())).await
}

/// The versions as last read, for the tools with a command line here.
#[tauri::command]
pub async fn tool_versions(
    mirador: State<'_, Mirador>,
) -> CommandResult<Vec<ffi::ToolVersionView>> {
    off_main(&mirador, |core| Ok(core.tool_versions())).await
}

/// Réglages › Outils d'IA opens: reads the versions again. Starts the tools with `--version` and
/// may ask where they are published.
#[tauri::command]
pub async fn check_tool_updates(mirador: State<'_, Mirador>) -> CommandResult<()> {
    off_main(&mirador, |core| {
        core.check_tool_updates();
        Ok(())
    })
    .await
}

/// « Mettre à jour » : runs the tool's own update in the background.
#[tauri::command]
pub async fn update_tool(mirador: State<'_, Mirador>, id: String) -> CommandResult<()> {
    off_main(&mirador, move |core| core.update_tool(id)).await
}
