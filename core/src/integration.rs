//! « Brancher Claude Code » (Réglages › Intégrations): Mirador's hooks in the user's Claude
//! Code settings, its status line (the plan's usage, the user's own status line kept inside),
//! the other notch apps found there, and a notification hook Mirador would replace (only if
//! the user agrees).
//!
//! Every function takes the settings file's path: the app passes
//! [`crate::paths::claude_user_settings`], tests a temporary file. A file that is not valid JSON
//! is never written. Writing goes through [`claude_settings::write_with_backup`] (`<file>.bak`
//! first), and only when something changes.

use crate::claude_settings::{self, HookEntry};
use serde_json::Value;
use std::io;
use std::path::{Path, PathBuf};

/// Notch apps that also hook Claude Code: (what their hook command contains, their name).
/// Matched without case, spaces or punctuation.
pub const OTHER_NOTCH_APPS: &[(&str, &str)] = &[
    ("coder-island", "Coder Island"),
    ("codeisland", "CodeIsland"),
    ("claude-island", "Claude Island"),
    ("vibe-notch", "Vibe Notch"),
    ("claude-notch", "Claude Notch"),
];

const NOTIFICATION: &str = "Notification";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IntegrationStatus {
    /// Some Mirador hook is there.
    pub installed: bool,
    /// Mirador's hooks are exactly the ones for this hook binary: every event, nothing stale.
    pub up_to_date: bool,
    /// Other notch apps hooked into Claude Code, by name, once each.
    pub other_apps: Vec<String>,
    /// Notification hooks that are neither Mirador's nor another notch app's (for instance
    /// `terminal-notifier`): their command, or URL.
    pub foreign_notifications: Vec<String>,
    /// Mirador's status line is there (it hands over the plan's usage).
    pub status_line: bool,
    /// Mirador's hooks are up to date, whatever the status line.
    pub hooks_up_to_date: bool,
}

impl IntegrationStatus {
    /// One sentence for Réglages › Intégrations.
    pub fn label(&self) -> String {
        match (self.installed, self.up_to_date) {
            (true, true) => tr!("Claude Code est connecté à Mirador.").to_string(),
            (true, false) if self.hooks_up_to_date => {
                tr!("La ligne d'état de Mirador manque ou vise un autre mirador-hook : Claude Code est à reconnecter pour relever l'usage du forfait.")
                    .to_string()
            }
            (true, false) => {
                tr!("Les hooks de Mirador sont anciens ou visent un autre mirador-hook : Claude Code est à reconnecter.")
                    .to_string()
            }
            _ => tr!("Claude Code n'est pas connecté : Mirador lit les sessions dans leurs transcripts, sans les demandes ni l'usage du forfait.").to_string(),
        }
    }

    /// Where the plan's usage comes from, one sentence.
    pub fn usage_label(&self) -> &'static str {
        if self.status_line {
            tr!("Usage du forfait : relevé par la ligne d'état.")
        } else {
            tr!("Usage du forfait : non relevé, la ligne d'état de Mirador n'est pas installée.")
        }
    }

    /// For the chat, while no usage has arrived: why, and what to do.
    pub fn usage_missing_label(&self) -> &'static str {
        if self.status_line {
            tr!(
                "Quotas en attente : Claude Code les donne à la ligne d'état dans les sessions du terminal. L'extension de Cursor ne semble pas la lancer."
            )
        } else if cfg!(target_os = "macos") {
            // The Mac has « Outils d'IA »; Windows and Linux keep Claude Code in Intégrations
            // until their interface gets the tab.
            tr!(
                "Quotas non relevés : « Connecter Claude Code » (Réglages › Outils d’IA) installe la ligne d'état qui les lit."
            )
        } else {
            tr!(
                "Quotas non relevés : « Connecter Claude Code » (Réglages › Intégrations) installe la ligne d'état qui les lit."
            )
        }
    }
}

/// What `connect` may also remove, with the user's consent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConnectOptions {
    /// Remove the foreign Notification hooks: Mirador's notification replaces them.
    pub replace_notification_hooks: bool,
    /// Remove the other notch apps' hooks, on every event.
    pub remove_other_notch_apps: bool,
}

/// What a change did to the file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Change {
    /// False when the file already was as asked: nothing written, no backup.
    pub written: bool,
    pub backup: Option<PathBuf>,
    pub removed_notifications: usize,
    pub removed_other_apps: usize,
    pub removed_mirador: usize,
    /// Mirador's status line was removed (the user's own put back, if there was one).
    pub removed_status_line: bool,
}

/// Some hook of Mirador's is in `settings`.
fn has_mirador_hook(settings: &Value) -> bool {
    claude_settings::hooks(settings)
        .iter()
        .any(|e| claude_settings::is_mirador_hook(e.hook))
}

/// Mirador's status line is in `settings`.
fn has_mirador_status_line(settings: &Value) -> bool {
    settings
        .get("statusLine")
        .is_some_and(claude_settings::is_mirador_status_line)
}

/// Some hook of Mirador's, or its status line, is in `settings`: what « Débrancher » takes out.
pub fn has_mirador(settings: &Value) -> bool {
    has_mirador_hook(settings) || has_mirador_status_line(settings)
}

/// The status of `settings` for Mirador's hook `command` (see [`claude_settings::hook_command`]).
pub fn status(settings: &Value, command: &str) -> IntegrationStatus {
    let entries = claude_settings::hooks(settings);
    let hooked = has_mirador_hook(settings);
    let status_line = has_mirador_status_line(settings);
    let installed = hooked || status_line;
    let mut expected = settings.clone();
    claude_settings::install(&mut expected, command);
    claude_settings::install_status_line(&mut expected, command);
    let hooks_up_to_date = hooked
        && same_entries(
            &mirador_entries(&entries),
            &mirador_entries(&claude_settings::hooks(&expected)),
        );
    let status_line_up_to_date = settings.get("statusLine") == expected.get("statusLine");
    let up_to_date = hooks_up_to_date && status_line_up_to_date;
    let mut other_apps: Vec<String> = Vec::new();
    for name in entries.iter().filter_map(|e| other_notch_app(e.hook)) {
        if !other_apps.iter().any(|known| known == name) {
            other_apps.push(name.to_string());
        }
    }
    let foreign_notifications = entries
        .iter()
        .filter(|e| is_foreign_notification(e.event, e.hook))
        .map(|e| describe(e.hook))
        .collect();
    IntegrationStatus {
        installed,
        up_to_date,
        other_apps,
        foreign_notifications,
        status_line,
        hooks_up_to_date,
    }
}

/// Reads the file and gives its status; a missing file is not connected.
pub fn read_status(path: &Path, command: &str) -> io::Result<IntegrationStatus> {
    Ok(status(&claude_settings::read(path)?, command))
}

/// Installs Mirador's hooks (replacing older ones of Mirador's), after removing what the user
/// agreed to remove. The rest of the file stays as it was.
pub fn apply_connect(settings: &mut Value, command: &str, options: ConnectOptions) -> Change {
    let removed_other_apps = if options.remove_other_notch_apps {
        claude_settings::remove_hooks(settings, |_, hook| other_notch_app(hook).is_some())
    } else {
        0
    };
    let removed_notifications = if options.replace_notification_hooks {
        claude_settings::remove_hooks(settings, is_foreign_notification)
    } else {
        0
    };
    claude_settings::install(settings, command);
    claude_settings::install_status_line(settings, command);
    Change {
        removed_notifications,
        removed_other_apps,
        ..Change::default()
    }
}

/// « Brancher Claude Code ». The command must name `mirador-hook`: that is how Mirador finds
/// its hooks again to update or remove them.
pub fn connect(path: &Path, command: &str, options: ConnectOptions) -> io::Result<Change> {
    if !command.contains(claude_settings::MARKER) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the hook command must run {}", claude_settings::MARKER),
        ));
    }
    let before = claude_settings::read(path)?;
    let mut after = before.clone();
    let change = apply_connect(&mut after, command, options);
    write_if_changed(path, &before, &after, change)
}

/// « Débrancher » : removes Mirador's hooks only, and puts the user's status line back as it
/// was before Mirador's.
pub fn disconnect(path: &Path) -> io::Result<Change> {
    let before = claude_settings::read(path)?;
    let mut after = before.clone();
    let removed_mirador = claude_settings::uninstall(&mut after);
    let removed_status_line = claude_settings::uninstall_status_line(&mut after);
    let change = Change {
        removed_mirador,
        removed_status_line,
        ..Change::default()
    };
    write_if_changed(path, &before, &after, change)
}

fn write_if_changed(
    path: &Path,
    before: &Value,
    after: &Value,
    mut change: Change,
) -> io::Result<Change> {
    // Same content, same order: rewriting would only replace the backup with a copy.
    if serde_json::to_string(before).ok() == serde_json::to_string(after).ok() {
        return Ok(change);
    }
    change.backup = claude_settings::write_with_backup(path, after)?;
    change.written = true;
    Ok(change)
}

/// The notch app a hook belongs to, read in its command or URL.
pub fn other_notch_app(hook: &Value) -> Option<&'static str> {
    let text = squash(&hook_text(hook));
    OTHER_NOTCH_APPS
        .iter()
        .find(|(pattern, _)| text.contains(&squash(pattern)))
        .map(|(_, name)| *name)
}

fn is_foreign_notification(event: &str, hook: &Value) -> bool {
    event == NOTIFICATION
        && !claude_settings::is_mirador_hook(hook)
        && other_notch_app(hook).is_none()
}

/// Mirador's entries as comparable values: event, matcher, hook.
fn mirador_entries(entries: &[HookEntry]) -> Vec<Value> {
    entries
        .iter()
        .filter(|e| claude_settings::is_mirador_hook(e.hook))
        .map(|e| serde_json::json!([e.event, e.matcher, e.hook]))
        .collect()
}

/// Same values, whatever their order.
fn same_entries(a: &[Value], b: &[Value]) -> bool {
    let count = |list: &[Value], value: &Value| list.iter().filter(|v| *v == value).count();
    a.len() == b.len() && a.iter().all(|v| count(a, v) == count(b, v))
}

fn hook_text(hook: &Value) -> String {
    ["command", "url"]
        .iter()
        .filter_map(|key| hook.get(key).and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

/// What to show for a hook: its command or URL, short.
fn describe(hook: &Value) -> String {
    let text = hook_text(hook);
    if text.is_empty() {
        let kind = hook.get("type").and_then(Value::as_str).unwrap_or("?");
        format!("hook {kind}")
    } else {
        crate::util::truncate(&text, 120)
    }
}

/// Lower case letters and digits only: « Claude Island.app » and `claude-island` meet.
fn squash(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const COMMAND: &str = "/Applications/Mirador.app/Contents/Helpers/mirador-hook";

    fn crowded() -> Value {
        json!({
            "model": "opus",
            "permissions": {"allow": ["Bash(ls:*)"]},
            "hooks": {
                "Notification": [
                    {"hooks": [{"type": "command", "command": "terminal-notifier -title Claude -message 'Claude attend'"}]},
                    {"hooks": [{"type": "command", "command": "~/.claude/hooks/claude-island-state.py"}]}
                ],
                "PreToolUse": [
                    {"matcher": "Bash", "hooks": [{"type": "command", "command": "~/bin/check-bash.sh"}]},
                    {"matcher": "*", "hooks": [{"type": "http", "url": "http://localhost:51234/Coder-Island/hook"}]}
                ],
                "Stop": [
                    {"hooks": [{"type": "command", "command": "\"/Applications/Vibe Notch.app/Contents/MacOS/bridge\" stop"}]}
                ]
            }
        })
    }

    #[test]
    fn sees_other_apps_and_a_foreign_notification() {
        let status = status(&crowded(), COMMAND);
        assert!(!status.installed);
        assert!(!status.up_to_date);
        assert_eq!(
            status.other_apps,
            ["Claude Island", "Coder Island", "Vibe Notch"]
        );
        assert_eq!(
            status.foreign_notifications,
            ["terminal-notifier -title Claude -message 'Claude attend'"]
        );
        assert!(status.label().contains("n'est pas connecté"));
        assert_eq!(
            other_notch_app(&json!({"command": "/usr/local/bin/CodeIsland --hook"})),
            Some("CodeIsland")
        );
        assert_eq!(other_notch_app(&json!({"command": "mirador-hook"})), None);
    }

    #[test]
    fn connect_keeps_everything_unless_asked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        claude_settings::write_with_backup(&path, &crowded()).unwrap();

        let change = connect(&path, COMMAND, ConnectOptions::default()).unwrap();
        assert!(change.written);
        assert_eq!(change.backup, Some(dir.path().join("settings.json.bak")));
        assert_eq!(
            claude_settings::read(&change.backup.unwrap()).unwrap(),
            crowded()
        );
        let after = claude_settings::read(&path).unwrap();
        let status = status(&after, COMMAND);
        assert!(status.installed && status.up_to_date);
        assert_eq!(status.other_apps.len(), 3);
        assert_eq!(status.foreign_notifications.len(), 1);
        assert_eq!(after["model"], "opus");
        assert!(status.status_line);
        assert_eq!(
            status.usage_label(),
            "Usage du forfait : relevé par la ligne d'état."
        );
        // The user's keys keep their order.
        let keys: Vec<&String> = after.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "permissions", "hooks", "statusLine"]);

        // Connecting again changes nothing: the backup stays the original.
        let again = connect(&path, COMMAND, ConnectOptions::default()).unwrap();
        assert!(!again.written);
        assert_eq!(
            claude_settings::read(&dir.path().join("settings.json.bak")).unwrap(),
            crowded()
        );
    }

    #[test]
    fn connect_removes_what_the_user_agreed_to() {
        let mut settings = crowded();
        let change = apply_connect(
            &mut settings,
            COMMAND,
            ConnectOptions {
                replace_notification_hooks: true,
                remove_other_notch_apps: true,
            },
        );
        assert_eq!(change.removed_notifications, 1);
        assert_eq!(change.removed_other_apps, 3);
        let status = status(&settings, COMMAND);
        assert!(status.up_to_date);
        assert!(status.other_apps.is_empty());
        assert!(status.foreign_notifications.is_empty());
        // The user's own PreToolUse hook is still there, Stop holds Mirador's only.
        assert_eq!(
            settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
            "~/bin/check-bash.sh"
        );
        assert_eq!(settings["hooks"]["Stop"].as_array().unwrap().len(), 1);
        assert_eq!(
            settings["hooks"]["Notification"].as_array().unwrap().len(),
            1
        );
    }

    #[test]
    fn another_hook_path_is_not_up_to_date() {
        let mut settings = json!({});
        claude_settings::install(&mut settings, "/old/place/mirador-hook");
        let status = status(&settings, COMMAND);
        assert!(status.installed);
        assert!(!status.up_to_date);
        assert!(status.label().contains("à reconnecter"));

        // Only one event left: still to reconnect.
        let mut partial = json!({});
        claude_settings::install(&mut partial, COMMAND);
        claude_settings::install_status_line(&mut partial, COMMAND);
        assert!(super::status(&partial, COMMAND).up_to_date);
        partial["hooks"]
            .as_object_mut()
            .unwrap()
            .shift_remove("Stop");
        assert!(!super::status(&partial, COMMAND).up_to_date);

        // Hooks connected before the status line existed: to reconnect, for the usage.
        let mut hooks_only = json!({});
        claude_settings::install(&mut hooks_only, COMMAND);
        let status = super::status(&hooks_only, COMMAND);
        assert!(status.installed && status.hooks_up_to_date && !status.up_to_date);
        assert!(!status.status_line);
        assert!(status.label().contains("ligne d'état"));
        assert!(status.usage_label().contains("non relevé"));
    }

    #[test]
    fn the_users_status_line_comes_back_on_disconnect() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let original = json!({"statusLine": {"type": "command", "command": "npx ccusage statusline", "padding": 0}});
        claude_settings::write_with_backup(&path, &original).unwrap();
        connect(&path, COMMAND, ConnectOptions::default()).unwrap();
        let connected = claude_settings::read(&path).unwrap();
        assert!(claude_settings::is_mirador_status_line(
            &connected["statusLine"]
        ));
        assert_eq!(
            claude_settings::previous_status_line(&connected["statusLine"]),
            Some(original["statusLine"].clone())
        );
        assert!(read_status(&path, COMMAND).unwrap().up_to_date);
        let change = disconnect(&path).unwrap();
        assert!(change.removed_status_line);
        assert_eq!(claude_settings::read(&path).unwrap(), original);
    }

    #[test]
    fn disconnect_removes_only_mirador() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(
            disconnect(&path).unwrap(),
            Change::default(),
            "no file, nothing to do"
        );
        assert!(!path.exists());

        connect(&path, COMMAND, ConnectOptions::default()).unwrap();
        assert!(read_status(&path, COMMAND).unwrap().up_to_date);
        let mut settings = claude_settings::read(&path).unwrap();
        settings["hooks"]["Notification"]
            .as_array_mut()
            .unwrap()
            .push(json!({"hooks": [{"type": "command", "command": "say done"}]}));
        claude_settings::write_with_backup(&path, &settings).unwrap();

        let change = disconnect(&path).unwrap();
        assert!(change.written);
        assert_eq!(change.removed_mirador, claude_settings::HOOKED_EVENTS.len());
        assert_eq!(
            claude_settings::read(&path).unwrap(),
            json!({"hooks": {"Notification": [{"hooks": [{"type": "command", "command": "say done"}]}]}})
        );
    }

    #[test]
    fn an_unreadable_file_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(read_status(&path, COMMAND).is_err());
        assert!(connect(&path, COMMAND, ConnectOptions::default()).is_err());
        assert!(disconnect(&path).is_err());
        let elsewhere = dir.path().join("other.json");
        assert!(connect(&elsewhere, "/opt/bridge", ConnectOptions::default()).is_err());
        assert!(!elsewhere.exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
        assert!(!dir.path().join("settings.json.bak").exists());
    }
}
