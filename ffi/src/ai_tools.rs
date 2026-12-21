//! Réglages › Outils d'IA, as Swift and the Tauri shell see it: Claude Code and Codex, found on
//! this machine or not, then the tools to come. The work is in `mirador_core::ai_tools`.

use super::MiradorCore;
use mirador_core::ai_tools::{self, AiTool, Places};
use serde::{Deserialize, Serialize};

/// One tool of Réglages › Outils d'IA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct AiToolView {
    /// `claude-code`, `codex`, `gemini-cli`…
    pub id: String,
    /// « Claude Code », « Codex ».
    pub name: String,
    /// Found on this machine (its command line, its folder or its app).
    pub installed: bool,
    /// Not followed by Mirador yet: shown greyed, « À venir ».
    pub upcoming: bool,
    /// « Installé », « Non installé », « À venir ».
    pub state: String,
    /// What Mirador does with it, in one sentence; none for a tool to come.
    pub role: Option<String>,
    /// Its folder, as `~/.codex`; none for a tool to come.
    pub folder: Option<String>,
    /// Its Mac app when found: its icon stands for the tool.
    pub app_path: Option<String>,
    /// That app's bundle identifier, to find it elsewhere.
    pub bundle_identifier: Option<String>,
}

impl From<AiTool> for AiToolView {
    fn from(tool: AiTool) -> Self {
        Self {
            id: tool.id,
            name: tool.name,
            installed: tool.installed,
            upcoming: tool.upcoming,
            state: tool.state,
            role: tool.role,
            folder: tool.folder,
            app_path: tool
                .app_path
                .map(|path| path.to_string_lossy().into_owned()),
            bundle_identifier: tool.bundle_id,
        }
    }
}

#[uniffi::export]
impl MiradorCore {
    /// Réglages › Outils d'IA: the tools Mirador follows, then those to come. A few `stat`
    /// calls (the `PATH`, the apps folders): off the main thread all the same.
    pub fn ai_tools(&self) -> Vec<AiToolView> {
        ai_tools::all(&Places::here())
            .into_iter()
            .map(AiToolView::from)
            .collect()
    }
}
