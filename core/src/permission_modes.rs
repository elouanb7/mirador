//! The permission modes « Lancer dans Mirador » offers: how freely the new session works. The
//! one picked goes to Claude Code as an option (`--permission-mode`), for that session only:
//! Mirador answers nothing itself, and keeps « Accès complet » for no other launch.

use crate::model::PermissionMode;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeOption {
    /// `None`: no option passed, Claude Code starts in the mode of its own settings.
    pub mode: Option<PermissionMode>,
    /// « Accès complet », « Réglage de Claude Code (Auto) ».
    pub label: String,
    /// What it means, in a few words.
    pub detail: String,
    /// Why it cannot be picked: Claude Code's settings turn it off.
    pub unavailable: Option<String>,
}

/// Claude Code's own setting first (what a session starts in without a choice), then the modes
/// a user picks, from the most asked to the least. `home`: the user's home folder.
pub fn launch_options(home: &Path) -> Vec<ModeOption> {
    let settings = [managed_settings(), home.join(".claude/settings.json")];
    options(&settings.map(|file| read(&file)))
}

/// `settings`: the managed ones, then the user's.
fn options(settings: &[Value]) -> Vec<ModeOption> {
    let permissions = |key: &str| {
        settings
            .iter()
            .find_map(|file| file.get("permissions")?.get(key)?.as_str())
    };
    let own = permissions("defaultMode").and_then(PermissionMode::parse);
    let turned_off = |key: &str| {
        (permissions(key) == Some("disable"))
            .then(|| tr!("désactivé par les réglages de Claude Code").to_string())
    };
    let mut list = vec![ModeOption {
        mode: None,
        label: match own {
            Some(mode) => tr!("Réglage de Claude Code ({0})", mode.label()),
            None => tr!("Réglage de Claude Code").to_string(),
        },
        detail: tr!("comme dans un terminal").to_string(),
        unavailable: None,
    }];
    let offered = [
        (
            PermissionMode::Supervised,
            tr!("demande avant de modifier un fichier ou de lancer une commande"),
            None,
        ),
        (
            PermissionMode::AcceptEdits,
            tr!("les fichiers changent sans demander, les commandes demandent"),
            None,
        ),
        (
            PermissionMode::Auto,
            tr!("Claude Code juge chaque action et demande pour les risquées"),
            turned_off("disableAutoMode"),
        ),
        (
            PermissionMode::FullAccess,
            tr!("rien n’est demandé"),
            turned_off("disableBypassPermissionsMode"),
        ),
    ];
    list.extend(offered.map(|(mode, detail, unavailable)| ModeOption {
        mode: Some(mode),
        label: mode.label().to_string(),
        detail: detail.to_string(),
        unavailable,
    }));
    list
}

/// What « Accès complet » means where the session works, said before it starts or changes.
pub fn full_access_notice(in_copy: bool) -> String {
    if in_copy {
        tr!("Accès complet : Claude ne demandera rien. La copie protège les fichiers des autres tâches, pas le reste de l’ordinateur.").to_string()
    } else {
        tr!("Accès complet, sans copie isolée : Claude ne demandera rien, ni pour les fichiers du dossier, ni pour le reste de l’ordinateur.").to_string()
    }
}

/// `{}` when missing or unreadable: Claude Code then goes by its defaults too.
fn read(file: &Path) -> Value {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Where an organization sets Claude Code (https://code.claude.com/docs/en/settings).
fn managed_settings() -> PathBuf {
    PathBuf::from(if cfg!(target_os = "macos") {
        "/Library/Application Support/ClaudeCode/managed-settings.json"
    } else if cfg!(windows) {
        r"C:\Program Files\ClaudeCode\managed-settings.json"
    } else {
        "/etc/claude-code/managed-settings.json"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_settings_mode_comes_first_and_the_turned_off_ones_say_so() {
        let plain = options(&[json!({}), json!({})]);
        assert_eq!(plain.len(), 5);
        assert_eq!(plain[0].mode, None);
        assert_eq!(plain[0].label, "Réglage de Claude Code");
        assert!(plain.iter().all(|option| option.unavailable.is_none()));
        assert_eq!(plain[4].mode, Some(PermissionMode::FullAccess));

        let set = options(&[
            json!({"permissions": {"disableBypassPermissionsMode": "disable"}}),
            json!({"permissions": {"defaultMode": "auto", "allow": ["Bash(ls)"]}}),
        ]);
        assert_eq!(set[0].label, "Réglage de Claude Code (Auto)");
        assert!(set[3].unavailable.is_none());
        assert!(set[4].unavailable.is_some());
    }

    #[test]
    fn modes_go_by_claude_code_s_names() {
        for (mode, name) in [
            (PermissionMode::Supervised, "default"),
            (PermissionMode::FullAccess, "bypassPermissions"),
        ] {
            assert_eq!(mode.as_str(), name);
            assert_eq!(PermissionMode::parse(name), Some(mode));
        }
        assert_eq!(PermissionMode::parse("yolo"), None);
    }
}
