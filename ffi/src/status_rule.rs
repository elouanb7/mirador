//! « Suivi des tâches dans STATUS.md » (Réglages › Intégrations, first launch), as Swift and the
//! Tauri shell see it: the state of Mirador's rule in `~/.claude/CLAUDE.md`, its exact text,
//! and the two writes, done only on a click. The work is in `mirador_core::claude_rules`.

use super::{CoreError, MiradorCore, failed};
use mirador_core::claude_rules::{self, RuleState, RuleStatus};
use mirador_core::{paths, present, tr};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum StatusRuleState {
    /// Neither Mirador's rule nor the user's: « Ajouter à CLAUDE.md ».
    Missing,
    /// Mirador's rule, as this version writes it.
    UpToDate,
    /// Mirador's rule, older or changed by hand: « Mettre à jour ».
    Outdated,
    /// A rule of the user's own: nothing to add.
    Personal,
    /// The file cannot be read: nothing is written.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatusRuleView {
    pub state: StatusRuleState,
    /// « Pas encore ajoutée », « Déjà en place », « Règle personnelle détectée »…
    pub state_label: String,
    /// One sentence under the row (or why the file cannot be read).
    pub detail: String,
    /// `~/.claude/CLAUDE.md`.
    pub path: String,
    /// The block Mirador writes, markers included: what is shown before it is added.
    pub rule_text: String,
    /// « Ajouter à CLAUDE.md », « Mettre à jour »; `None` when there is nothing to write.
    pub install_label: Option<String>,
    /// « Retirer » removes Mirador's block.
    pub can_remove: bool,
    /// « Mirador copie ~/.claude/CLAUDE.md en CLAUDE.md.bak.<date> avant d'écrire. » : under the
    /// buttons.
    pub backup_note: String,
}

/// The view of the rule in the file at `path`.
pub(crate) fn status_rule_view(path: &Path) -> StatusRuleView {
    let shown = present::tilde(&path.to_string_lossy());
    let rule_text = claude_rules::block();
    let backup_note = tr!("Mirador ne modifie ce fichier qu’après un clic, et le copie d’abord en CLAUDE.md.bak.<date>. Le reste du fichier ne change pas.").to_string();
    match claude_rules::read_status(path) {
        Ok(status) => view_of(&status, shown, rule_text, backup_note),
        Err(error) => StatusRuleView {
            state: StatusRuleState::Unreadable,
            state_label: tr!("Illisible").to_string(),
            detail: tr!(
                "{0} ne peut pas être lu : {1}. Mirador n’y touche pas.",
                shown,
                error
            ),
            path: shown,
            rule_text,
            install_label: None,
            can_remove: false,
            backup_note,
        },
    }
}

fn view_of(
    status: &RuleStatus,
    path: String,
    rule_text: String,
    backup_note: String,
) -> StatusRuleView {
    StatusRuleView {
        state: match status.state {
            RuleState::Missing => StatusRuleState::Missing,
            RuleState::UpToDate => StatusRuleState::UpToDate,
            RuleState::Outdated | RuleState::Modified => StatusRuleState::Outdated,
            RuleState::Personal => StatusRuleState::Personal,
        },
        state_label: status.state_label().to_string(),
        detail: status.detail().to_string(),
        path,
        rule_text,
        install_label: status.install_label().map(str::to_string),
        can_remove: status.can_remove(),
        backup_note,
    }
}

fn rule_error(path: &Path, error: std::io::Error) -> CoreError {
    failed(tr!(
        "{0} n’a pas pu être modifié : {1}",
        present::tilde(&path.to_string_lossy()),
        error
    ))
}

#[uniffi::export]
impl MiradorCore {
    /// The state of Mirador's rule in `~/.claude/CLAUDE.md`. Reads the file.
    pub fn status_rule(&self) -> StatusRuleView {
        status_rule_view(&paths::claude_user_memory())
    }

    /// « Ajouter à CLAUDE.md » or « Mettre à jour » : writes Mirador's block in
    /// `~/.claude/CLAUDE.md` (created when missing), after a dated copy. Call it only on the
    /// user's click. Returns the new state.
    pub fn install_status_rule(&self) -> Result<StatusRuleView, CoreError> {
        let path = paths::claude_user_memory();
        claude_rules::install(&path, mirador_core::util::now_ms())
            .map_err(|e| rule_error(&path, e))?;
        Ok(status_rule_view(&path))
    }

    /// « Retirer » : takes Mirador's block out of `~/.claude/CLAUDE.md`, after a dated copy;
    /// the rest stays. Returns the new state.
    pub fn remove_status_rule(&self) -> Result<StatusRuleView, CoreError> {
        let path = paths::claude_user_memory();
        claude_rules::remove(&path, mirador_core::util::now_ms())
            .map_err(|e| rule_error(&path, e))?;
        Ok(status_rule_view(&path))
    }
}

/// The state of the rule in the file at `path`, without the core started: the apps' previews
/// read sample files with it, never the user's.
#[uniffi::export]
pub fn status_rule_at(path: String) -> StatusRuleView {
    status_rule_view(Path::new(&path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_each_state() {
        // A folder of its own in the system's temporary folder, never the real `~/.claude`.
        let dir = std::env::temp_dir().join(format!(
            "mirador-status-rule-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("CLAUDE.md");
        let view = status_rule_view(&path);
        assert_eq!(view.state, StatusRuleState::Missing);
        assert_eq!(view.state_label, "Pas encore ajoutée");
        assert_eq!(view.install_label.as_deref(), Some("Ajouter à CLAUDE.md"));
        assert!(!view.can_remove);
        assert!(
            view.rule_text
                .starts_with("<!-- mirador:status-rule:start v1 -->")
        );

        claude_rules::install(&path, 0).unwrap();
        let view = status_rule_view(&path);
        assert_eq!(view.state, StatusRuleState::UpToDate);
        assert_eq!(view.state_label, "Déjà en place");
        assert_eq!(view.install_label, None);
        assert!(view.can_remove);

        std::fs::write(&path, "STATUS.md, avec une section « En cours ».\n").unwrap();
        let view = status_rule_view(&path);
        assert_eq!(view.state, StatusRuleState::Personal);
        assert_eq!(view.state_label, "Règle personnelle détectée");
        assert_eq!(view.install_label, None);
        assert!(!view.can_remove);

        // A folder where the file should be: unreadable, nothing offered.
        let folder = dir.join("dossier");
        std::fs::create_dir(&folder).unwrap();
        let view = status_rule_view(&folder);
        assert_eq!(view.state, StatusRuleState::Unreadable);
        assert_eq!(view.install_label, None);
        assert!(!view.can_remove);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
