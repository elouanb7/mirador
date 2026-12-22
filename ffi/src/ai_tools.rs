//! Réglages › Outils d'IA, as Swift and the Tauri shell see it: Claude Code and Codex, found on
//! this machine or not, then the tools to come. The work is in `mirador_core::ai_tools`.

use super::{CoreError, MiradorCore, failed};
use mirador_core::ai_tools::{self, AiTool, Places};
use mirador_core::tool_updates::{State, ToolVersion};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "camelCase")]
pub enum ToolUpdateState {
    /// The last version is not known: not read yet, or only the tool can tell.
    Unknown,
    UpToDate,
    Available,
    Updating,
    Failed,
}

/// The version of a tool's command line, in Réglages › Outils d'IA.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
#[serde(rename_all = "camelCase")]
pub struct ToolVersionView {
    /// As in [`AiToolView`].
    pub id: String,
    pub state: ToolUpdateState,
    /// « Version 2.1.336, la 2.1.355 est disponible ».
    pub label: String,
    /// What the last update said, when the version stayed the same; or why Mirador cannot
    /// update this copy.
    pub note: Option<String>,
    /// Why the last update failed, in a sentence.
    pub error: Option<String>,
    /// « Mettre à jour » has something to do: a newer version is out, or may be.
    pub can_update: bool,
    /// Mirador knows how to update this copy: « Automatique » can be offered.
    pub updatable: bool,
}

impl From<ToolVersion> for ToolVersionView {
    fn from(version: ToolVersion) -> Self {
        Self {
            can_update: version.can_update,
            updatable: version.updatable,
            state: match version.state {
                State::Unknown => ToolUpdateState::Unknown,
                State::UpToDate => ToolUpdateState::UpToDate,
                State::Available => ToolUpdateState::Available,
                State::Updating => ToolUpdateState::Updating,
                State::Failed => ToolUpdateState::Failed,
            },
            id: version.id,
            label: version.label,
            note: version.note,
            error: version.error,
        }
    }
}

#[uniffi::export]
impl MiradorCore {
    /// Follows the versions of the AI tools from now on: the last ones published are asked for
    /// every 6 h, and installed alone for the tools set to « Automatique ». For the app that
    /// shows them, once at start.
    pub fn follow_tool_updates(&self) {
        self.handle.follow_tool_updates();
    }

    /// The versions as last read, for the tools with a command line here. Quick.
    pub fn tool_versions(&self) -> Vec<ToolVersionView> {
        self.handle
            .tool_versions()
            .into_iter()
            .map(ToolVersionView::from)
            .collect()
    }

    /// Reads the versions again (Réglages › Outils d'IA opens). Starts the tools with
    /// `--version` and may ask where they are published: off the main thread.
    pub fn check_tool_updates(&self) {
        self.handle.check_tool_updates();
    }

    /// « Mettre à jour » : runs the tool's own update in the background; the listener is told
    /// when it starts and when it ends. Nothing when it already runs.
    pub fn update_tool(&self, id: String) -> Result<(), CoreError> {
        self.handle.update_tool(&id).map_err(failed)
    }

    /// Réglages › Outils d'IA: the tools Mirador follows, then those to come. A few `stat`
    /// calls (the `PATH`, the apps folders): off the main thread all the same.
    pub fn ai_tools(&self) -> Vec<AiToolView> {
        ai_tools::all(&Places::here())
            .into_iter()
            .map(AiToolView::from)
            .collect()
    }
}
