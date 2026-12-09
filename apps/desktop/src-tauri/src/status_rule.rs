//! « Suivi des tâches dans STATUS.md » for the web interface: the state of Mirador's rule in
//! `~/.claude/CLAUDE.md`, its exact text, and the two writes. The core reads, words and writes
//! (`mirador_ffi::StatusRuleView`); this module only lays it out for TypeScript. The interface
//! calls the writes only after a click and its confirmation.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use mirador_ffi as ffi;
use serde::Serialize;
use tauri::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusRuleState {
    Missing,
    UpToDate,
    Outdated,
    Personal,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusRuleView {
    pub state: StatusRuleState,
    /// « Pas encore ajoutée », « Déjà en place », « Règle personnelle détectée »…
    pub state_label: String,
    pub detail: String,
    /// `~/.claude/CLAUDE.md`.
    pub path: String,
    /// The block Mirador writes, markers included.
    pub rule_text: String,
    /// « Ajouter à CLAUDE.md », « Mettre à jour »; `None` when there is nothing to write.
    pub install_label: Option<String>,
    pub can_remove: bool,
    pub backup_note: String,
}

pub fn view(rule: ffi::StatusRuleView) -> StatusRuleView {
    StatusRuleView {
        state: match rule.state {
            ffi::StatusRuleState::Missing => StatusRuleState::Missing,
            ffi::StatusRuleState::UpToDate => StatusRuleState::UpToDate,
            ffi::StatusRuleState::Outdated => StatusRuleState::Outdated,
            ffi::StatusRuleState::Personal => StatusRuleState::Personal,
            ffi::StatusRuleState::Unreadable => StatusRuleState::Unreadable,
        },
        state_label: rule.state_label,
        detail: rule.detail,
        path: rule.path,
        rule_text: rule.rule_text,
        install_label: rule.install_label,
        can_remove: rule.can_remove,
        backup_note: rule.backup_note,
    }
}

/// Reads `~/.claude/CLAUDE.md`.
#[tauri::command]
pub async fn status_rule(mirador: State<'_, Mirador>) -> CommandResult<StatusRuleView> {
    off_main(&mirador, |core| Ok(view(core.status_rule()))).await
}

/// « Ajouter à CLAUDE.md » or « Mettre à jour », after the interface's confirmation: a dated
/// copy first, the rest of the file unchanged.
#[tauri::command]
pub async fn install_status_rule(mirador: State<'_, Mirador>) -> CommandResult<StatusRuleView> {
    off_main(&mirador, |core| core.install_status_rule().map(view)).await
}

/// « Retirer », after the interface's confirmation: only Mirador's block goes.
#[tauri::command]
pub async fn remove_status_rule(mirador: State<'_, Mirador>) -> CommandResult<StatusRuleView> {
    off_main(&mirador, |core| core.remove_status_rule().map(view)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_the_rule_out_for_typescript() {
        // A sample file in the system's temporary folder, never the user's.
        let dir = std::env::temp_dir().join(format!("mirador-tauri-rule-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("CLAUDE.md");
        let _ = std::fs::remove_file(&path);
        let json =
            serde_json::to_value(view(ffi::status_rule_at(path.to_string_lossy().into()))).unwrap();
        assert_eq!(json["state"], "missing");
        assert_eq!(json["stateLabel"], "Pas encore ajoutée");
        assert_eq!(json["installLabel"], "Ajouter à CLAUDE.md");
        assert_eq!(json["canRemove"], false);
        assert!(
            json["ruleText"]
                .as_str()
                .unwrap()
                .starts_with("<!-- mirador:status-rule:start v1 -->")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
