//! « Règles dans CLAUDE.md » (Réglages › Intégrations, first launch), as Swift and the Tauri
//! shell see them: the state of Mirador's two rules in `~/.claude/CLAUDE.md` (« Suivi des tâches
//! dans STATUS.md », and « Lignes de fin des réponses » as an option), their exact text, and the
//! writes, done only on a click. The work is in `mirador_core::claude_rules`.

use super::{CoreError, MiradorCore, failed};
use mirador_core::claude_rules::{self, Rule, RuleState, RuleStatus};
use mirador_core::{paths, present, tr};
use std::path::Path;

/// A rule Mirador can add to `~/.claude/CLAUDE.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ClaudeRule {
    /// « Suivi des tâches dans STATUS.md ».
    StatusFile,
    /// « Lignes de fin des réponses » : « Fait — À valider — Suite », an option.
    ClosingLines,
}

impl From<ClaudeRule> for Rule {
    fn from(rule: ClaudeRule) -> Self {
        match rule {
            ClaudeRule::StatusFile => Rule::StatusFile,
            ClaudeRule::ClosingLines => Rule::ClosingLines,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum StatusRuleState {
    /// Neither Mirador's rule nor the user's: « Ajouter à CLAUDE.md ».
    Missing,
    /// Mirador's rule, as this version writes it.
    UpToDate,
    /// Mirador's rule, older, changed by hand or in another language: « Mettre à jour ».
    Outdated,
    /// A rule of the user's own: nothing to add.
    Personal,
    /// The file cannot be read: nothing is written.
    Unreadable,
}

/// One rule's state and text.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ClaudeRuleView {
    pub state: StatusRuleState,
    /// « Pas encore ajoutée », « Déjà en place », « Règle personnelle détectée »…
    pub state_label: String,
    /// One sentence under the row (or why the file cannot be read).
    pub detail: String,
    /// The block Mirador writes, markers included: what is shown before it is added.
    pub rule_text: String,
    /// « Ajouter à CLAUDE.md », « Mettre à jour »; `None` when there is nothing to write.
    pub install_label: Option<String>,
    /// « Retirer » removes Mirador's block.
    pub can_remove: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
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
    /// « Mirador ne modifie ce fichier qu’après un clic… » : under the buttons.
    pub backup_note: String,
    /// « Lignes de fin des réponses », the option.
    pub closing_lines: ClaudeRuleView,
}

/// The view of the rules in the file at `path`.
pub(crate) fn status_rule_view(path: &Path) -> StatusRuleView {
    let shown = present::tilde(&path.to_string_lossy());
    let backup_note = tr!("Mirador ne modifie ce fichier qu’après un clic, et le copie d’abord en CLAUDE.md.bak.<date>. Le reste du fichier ne change pas.").to_string();
    let rule_view = |rule: Rule| match claude_rules::read_status(path, rule) {
        Ok(status) => view_of(&status),
        Err(error) => ClaudeRuleView {
            state: StatusRuleState::Unreadable,
            state_label: tr!("Illisible").to_string(),
            detail: tr!(
                "{0} ne peut pas être lu : {1}. Mirador n’y touche pas.",
                shown,
                error
            ),
            rule_text: rule.block(),
            install_label: None,
            can_remove: false,
        },
    };
    let status = rule_view(Rule::StatusFile);
    StatusRuleView {
        state: status.state,
        state_label: status.state_label,
        detail: status.detail,
        path: shown.clone(),
        rule_text: status.rule_text,
        install_label: status.install_label,
        can_remove: status.can_remove,
        backup_note,
        closing_lines: rule_view(Rule::ClosingLines),
    }
}

fn view_of(status: &RuleStatus) -> ClaudeRuleView {
    ClaudeRuleView {
        state: match status.state {
            RuleState::Missing => StatusRuleState::Missing,
            RuleState::UpToDate => StatusRuleState::UpToDate,
            RuleState::Outdated | RuleState::Modified | RuleState::OtherLanguage => {
                StatusRuleState::Outdated
            }
            RuleState::Personal => StatusRuleState::Personal,
        },
        state_label: status.state_label().to_string(),
        detail: status.detail().to_string(),
        rule_text: status.rule.block(),
        install_label: status.install_label().map(str::to_string),
        can_remove: status.can_remove(),
    }
}

fn rule_error(path: &Path, error: std::io::Error) -> CoreError {
    failed(tr!(
        "{0} n’a pas pu être modifié : {1}",
        present::tilde(&path.to_string_lossy()),
        error
    ))
}

fn core_rules(list: Vec<ClaudeRule>) -> Vec<Rule> {
    list.into_iter().map(Rule::from).collect()
}

#[uniffi::export]
impl MiradorCore {
    /// The state of Mirador's rules in `~/.claude/CLAUDE.md`. Reads the file.
    pub fn status_rule(&self) -> StatusRuleView {
        status_rule_view(&paths::claude_user_memory())
    }

    /// « Ajouter à CLAUDE.md » or « Mettre à jour » : writes the blocks of `rules` that are
    /// missing or to update in `~/.claude/CLAUDE.md` (created when missing), in one write after a
    /// dated copy. Call it only on the user's click. Returns the new state.
    pub fn install_claude_rules(
        &self,
        rules: Vec<ClaudeRule>,
    ) -> Result<StatusRuleView, CoreError> {
        let path = paths::claude_user_memory();
        claude_rules::install(&path, &core_rules(rules), mirador_core::util::now_ms())
            .map_err(|e| rule_error(&path, e))?;
        Ok(status_rule_view(&path))
    }

    /// « Retirer » : takes the blocks of `rules` out of `~/.claude/CLAUDE.md`, after a dated
    /// copy; the rest stays. Returns the new state.
    pub fn remove_claude_rules(&self, rules: Vec<ClaudeRule>) -> Result<StatusRuleView, CoreError> {
        let path = paths::claude_user_memory();
        claude_rules::remove(&path, &core_rules(rules), mirador_core::util::now_ms())
            .map_err(|e| rule_error(&path, e))?;
        Ok(status_rule_view(&path))
    }
}

/// The state of the rules in the file at `path`, without the core started: the apps' previews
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

        claude_rules::install(&path, &[Rule::StatusFile], 0).unwrap();
        let view = status_rule_view(&path);
        assert_eq!(view.state, StatusRuleState::UpToDate);
        assert_eq!(view.state_label, "Déjà en place");
        assert_eq!(view.install_label, None);
        assert!(view.can_remove);
        // The option, on its own.
        assert_eq!(view.closing_lines.state, StatusRuleState::Missing);
        assert_eq!(view.closing_lines.state_label, "Pas encore ajoutées");
        assert!(
            view.closing_lines
                .rule_text
                .starts_with("<!-- mirador:closing-lines:start v1 -->")
        );
        claude_rules::install(&path, &[Rule::ClosingLines], 0).unwrap();
        let view = status_rule_view(&path);
        assert_eq!(view.closing_lines.state, StatusRuleState::UpToDate);
        assert!(view.closing_lines.can_remove);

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
        assert_eq!(view.closing_lines.state, StatusRuleState::Unreadable);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
