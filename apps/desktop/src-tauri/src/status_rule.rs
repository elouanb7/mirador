//! « Règles dans CLAUDE.md » for the web interface: the state of Mirador's rules in
//! `~/.claude/CLAUDE.md` (« Suivi des tâches dans STATUS.md », and « Lignes de fin des réponses »
//! as an option), their exact text, and the writes; then « Désinstaller Mirador ». The core
//! reads, words and writes (`mirador_ffi::StatusRuleView`, `UninstallView`); this module only
//! lays it out for TypeScript. The interface calls the writes only after a click and its
//! confirmation.

use crate::commands::{CommandResult, off_main};
use crate::desktop::{self, Mirador};
use mirador_ffi as ffi;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StatusRuleState {
    Missing,
    UpToDate,
    Outdated,
    Personal,
    Unreadable,
}

/// A rule Mirador can add, as the interface names it: `statusFile`, `closingLines`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClaudeRule {
    StatusFile,
    ClosingLines,
}

impl From<ClaudeRule> for ffi::ClaudeRule {
    fn from(rule: ClaudeRule) -> Self {
        match rule {
            ClaudeRule::StatusFile => ffi::ClaudeRule::StatusFile,
            ClaudeRule::ClosingLines => ffi::ClaudeRule::ClosingLines,
        }
    }
}

/// One rule's state and text.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeRuleView {
    pub state: StatusRuleState,
    /// « Pas encore ajoutée », « Déjà en place », « Règle personnelle détectée »…
    pub state_label: String,
    pub detail: String,
    /// The block Mirador writes, markers included.
    pub rule_text: String,
    /// « Ajouter à CLAUDE.md », « Mettre à jour »; `None` when there is nothing to write.
    pub install_label: Option<String>,
    pub can_remove: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusRuleView {
    /// « Suivi des tâches dans STATUS.md ».
    pub state: StatusRuleState,
    pub state_label: String,
    pub detail: String,
    /// `~/.claude/CLAUDE.md`.
    pub path: String,
    pub rule_text: String,
    pub install_label: Option<String>,
    pub can_remove: bool,
    pub backup_note: String,
    /// « Lignes de fin des réponses », the option.
    pub closing_lines: ClaudeRuleView,
}

fn state(state: ffi::StatusRuleState) -> StatusRuleState {
    match state {
        ffi::StatusRuleState::Missing => StatusRuleState::Missing,
        ffi::StatusRuleState::UpToDate => StatusRuleState::UpToDate,
        ffi::StatusRuleState::Outdated => StatusRuleState::Outdated,
        ffi::StatusRuleState::Personal => StatusRuleState::Personal,
        ffi::StatusRuleState::Unreadable => StatusRuleState::Unreadable,
    }
}

pub fn view(rule: ffi::StatusRuleView) -> StatusRuleView {
    let closing = rule.closing_lines;
    StatusRuleView {
        state: state(rule.state),
        state_label: rule.state_label,
        detail: rule.detail,
        path: rule.path,
        rule_text: rule.rule_text,
        install_label: rule.install_label,
        can_remove: rule.can_remove,
        backup_note: rule.backup_note,
        closing_lines: ClaudeRuleView {
            state: state(closing.state),
            state_label: closing.state_label,
            detail: closing.detail,
            rule_text: closing.rule_text,
            install_label: closing.install_label,
            can_remove: closing.can_remove,
        },
    }
}

fn ffi_rules(rules: Vec<ClaudeRule>) -> Vec<ffi::ClaudeRule> {
    rules.into_iter().map(ffi::ClaudeRule::from).collect()
}

/// Reads `~/.claude/CLAUDE.md`.
#[tauri::command]
pub async fn status_rule(mirador: State<'_, Mirador>) -> CommandResult<StatusRuleView> {
    off_main(&mirador, |core| Ok(view(core.status_rule()))).await
}

/// « Ajouter à CLAUDE.md » or « Mettre à jour », after the interface's confirmation: the blocks
/// of `rules` in one write, a dated copy first, the rest of the file unchanged.
#[tauri::command]
pub async fn install_claude_rules(
    mirador: State<'_, Mirador>,
    rules: Vec<ClaudeRule>,
) -> CommandResult<StatusRuleView> {
    off_main(&mirador, move |core| {
        core.install_claude_rules(ffi_rules(rules)).map(view)
    })
    .await
}

/// « Retirer », after the interface's confirmation: only Mirador's blocks of `rules` go.
#[tauri::command]
pub async fn remove_claude_rules(
    mirador: State<'_, Mirador>,
    rules: Vec<ClaudeRule>,
) -> CommandResult<StatusRuleView> {
    off_main(&mirador, move |core| {
        core.remove_claude_rules(ffi_rules(rules)).map(view)
    })
    .await
}

/// « Désinstaller Mirador » : what Mirador left in Claude Code's files, in the core's words.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallView {
    pub items: Vec<String>,
    pub note: String,
    pub unreadable: Vec<String>,
}

/// Reads Claude Code's files.
#[tauri::command]
pub async fn uninstall_view(mirador: State<'_, Mirador>) -> CommandResult<UninstallView> {
    off_main(&mirador, |core| {
        let view = core.uninstall_view();
        Ok(UninstallView {
            items: view.items,
            note: view.note,
            unreadable: view.unreadable,
        })
    })
    .await
}

/// « Retirer et quitter », after the interface's confirmation: the core takes Mirador out of
/// Claude Code's files (each copied first) and turns its login setting off, the login item goes,
/// then Mirador quits. An error leaves Mirador open, to show it.
#[tauri::command]
pub async fn uninstall(app: AppHandle, mirador: State<'_, Mirador>) -> CommandResult<()> {
    off_main(&mirador, |core| core.uninstall()).await?;
    desktop::apply_launch_at_login(&app, false);
    app.exit(0);
    Ok(())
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
        assert_eq!(json["closingLines"]["state"], "missing");
        assert_eq!(json["closingLines"]["stateLabel"], "Pas encore ajoutées");
        assert!(
            json["closingLines"]["ruleText"]
                .as_str()
                .unwrap()
                .starts_with("<!-- mirador:closing-lines:start v1 -->")
        );
        // The interface names the rules in camelCase.
        let rules: Vec<ClaudeRule> =
            serde_json::from_value(serde_json::json!(["statusFile", "closingLines"])).unwrap();
        assert_eq!(rules, [ClaudeRule::StatusFile, ClaudeRule::ClosingLines]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
