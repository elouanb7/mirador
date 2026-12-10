//! « Désinstaller Mirador » (Réglages › Général): what Mirador wrote in Claude Code's files, and
//! taking it all out before the app goes. Left there, Claude Code would run on every event a
//! `mirador-hook` gone with the app, and keep following Mirador's rules.
//!
//! Only what Mirador added goes, each file copied first, as with the buttons of Réglages ›
//! Intégrations: its hooks and status line in `settings.json` (the user's own status line comes
//! back), its blocks in `CLAUDE.md`. What stays is said to the user: the « Toujours autorisé »
//! rules (Claude Code's own, written on the user's clicks), Mirador's data folder and its keys in
//! the keychain.
//!
//! Every function takes the files' paths: the app passes [`crate::paths::claude_user_settings`]
//! and [`crate::paths::claude_user_memory`], tests temporary files.

use crate::claude_rules::{self, Rule};
use crate::{claude_settings, integration, present};
use std::path::Path;

/// What Mirador left in Claude Code's files.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Footprint {
    /// Mirador's hooks or status line are in `settings.json`.
    pub hooks: bool,
    /// Mirador's blocks in `CLAUDE.md`.
    pub rules: Vec<Rule>,
    /// A file that cannot be read, in a sentence: nothing will be written there.
    pub unreadable: Vec<String>,
}

impl Footprint {
    /// Nothing of Mirador's in Claude Code's files.
    pub fn is_empty(&self) -> bool {
        !self.hooks && self.rules.is_empty()
    }

    /// What « Désinstaller » takes out, one sentence each, with its file (`settings`, `memory`).
    /// `launch_at_login`: Mirador opens at login, which goes too.
    pub fn items(&self, settings: &Path, memory: &Path, launch_at_login: bool) -> Vec<String> {
        let mut items = Vec::new();
        if self.hooks {
            items.push(tr!(
                "Ses hooks et sa ligne d’état, dans {0} (copié d’abord en settings.json.bak)",
                tilde(settings)
            ));
        }
        if !self.rules.is_empty() {
            items.push(trn!(
                self.rules.len(),
                "Sa règle, dans {1} (copié d’abord en CLAUDE.md.bak.<date>)",
                "Ses {0} règles, dans {1} (copié d’abord en CLAUDE.md.bak.<date>)",
                tilde(memory)
            ));
        }
        if launch_at_login {
            items.push(tr!("Son ouverture à la connexion").to_string());
        }
        items
    }
}

/// What Mirador left in the files at `settings` and `memory`.
pub fn footprint(settings: &Path, memory: &Path) -> Footprint {
    let mut found = Footprint::default();
    match claude_settings::read(settings) {
        Ok(value) => found.hooks = integration::has_mirador(&value),
        Err(error) => found.unreadable.push(unreadable(settings, &error)),
    }
    match claude_rules::installed(memory) {
        Ok(rules) => found.rules = rules,
        Err(error) => found.unreadable.push(unreadable(memory, &error)),
    }
    found
}

/// What stays after « Désinstaller », and what is left to do: under the list.
pub fn what_stays(data_dir: &Path) -> String {
    let keychain = if cfg!(target_os = "macos") {
        tr!("ses clés API, dans le trousseau")
    } else {
        tr!("ses clés API, dans le trousseau du système")
    };
    let last_step = if cfg!(target_os = "macos") {
        tr!("Il ne reste qu’à mettre Mirador à la corbeille.")
    } else {
        tr!("Il ne reste qu’à désinstaller Mirador du système.")
    };
    tr!(
        "Restent : les règles « Toujours autorisé », qui sont celles de Claude Code ; l’historique et les réglages de Mirador, dans {0} ; {1}. {2}",
        tilde(data_dir),
        keychain,
        last_step
    )
}

/// « Désinstaller » : takes Mirador's hooks and status line out of `settings`, its blocks out of
/// `memory`, each after a copy. Both are tried; the errors come back, one sentence per file left
/// as it was. `now`: milliseconds, for the copy's name.
pub fn remove_all(settings: &Path, memory: &Path, now: i64) -> Vec<String> {
    let mut errors = Vec::new();
    if let Err(error) = integration::disconnect(settings) {
        errors.push(not_changed(settings, &error));
    }
    if let Err(error) = claude_rules::remove(memory, &Rule::ALL, now) {
        errors.push(not_changed(memory, &error));
    }
    errors
}

fn tilde(path: &Path) -> String {
    present::tilde(&path.to_string_lossy())
}

fn unreadable(path: &Path, error: &dyn std::fmt::Display) -> String {
    tr!(
        "{0} ne peut pas être lu : {1}. Mirador n’y touche pas.",
        tilde(path),
        error
    )
}

fn not_changed(path: &Path, error: &dyn std::fmt::Display) -> String {
    tr!("{0} n’a pas pu être modifié : {1}", tilde(path), error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_796_745_600_000;
    const HOOK: &str = "/Applications/Mirador.app/Contents/MacOS/mirador-hook";

    #[test]
    fn takes_out_only_what_mirador_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        let memory = dir.path().join("CLAUDE.md");
        // The user's own hook, status line and rules.
        let theirs = json!({
            "model": "opus",
            "statusLine": { "type": "command", "command": "~/bin/my-status" },
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }] }
        });
        std::fs::write(&settings, serde_json::to_string_pretty(&theirs).unwrap()).unwrap();
        let mine = "# Mes règles\n\nRépondre en français.\n";
        std::fs::write(&memory, mine).unwrap();
        assert!(footprint(&settings, &memory).is_empty());

        integration::connect(&settings, HOOK, integration::ConnectOptions::default()).unwrap();
        claude_rules::install(&memory, &Rule::ALL, NOW).unwrap();
        let found = footprint(&settings, &memory);
        assert!(found.hooks);
        assert_eq!(found.rules, Rule::ALL);
        assert!(found.unreadable.is_empty());
        let items = found.items(&settings, &memory, true);
        assert_eq!(items.len(), 3);
        assert!(items[1].starts_with("Ses 2 règles, dans "), "{}", items[1]);
        assert_eq!(items[2], "Son ouverture à la connexion");

        assert!(remove_all(&settings, &memory, NOW + 1000).is_empty());
        assert!(footprint(&settings, &memory).is_empty());
        // The user's own things are back as they were.
        assert_eq!(std::fs::read_to_string(&memory).unwrap(), mine);
        let after: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(after["model"], "opus");
        assert_eq!(after["statusLine"], theirs["statusLine"]);
        assert_eq!(after["hooks"]["Stop"], theirs["hooks"]["Stop"]);
        // Once more: nothing to do, nothing written.
        assert!(remove_all(&settings, &memory, NOW + 2000).is_empty());
    }

    #[test]
    fn nothing_there_and_a_broken_file() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings.json");
        let memory = dir.path().join("CLAUDE.md");
        // No file at all: nothing to take out, nothing created.
        let found = footprint(&settings, &memory);
        assert!(found.is_empty() && found.unreadable.is_empty());
        assert!(found.items(&settings, &memory, false).is_empty());
        assert!(remove_all(&settings, &memory, NOW).is_empty());
        assert!(!settings.exists() && !memory.exists());

        // A settings file that is not JSON: left alone, the rules still go.
        std::fs::write(&settings, "{ not json").unwrap();
        claude_rules::install(&memory, &[Rule::StatusFile], NOW).unwrap();
        let found = footprint(&settings, &memory);
        assert_eq!(found.rules, [Rule::StatusFile]);
        assert_eq!(found.unreadable.len(), 1);
        assert_eq!(
            found.items(&settings, &memory, false)[0].split(',').next(),
            Some("Sa règle")
        );
        let errors = remove_all(&settings, &memory, NOW + 1000);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("settings.json"), "{}", errors[0]);
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{ not json");
        assert!(claude_rules::installed(&memory).unwrap().is_empty());
    }

    #[test]
    fn says_what_stays() {
        let note = what_stays(Path::new("/tmp/Mirador"));
        assert!(note.contains("« Toujours autorisé »"));
        assert!(note.contains("/tmp/Mirador"));
    }
}
