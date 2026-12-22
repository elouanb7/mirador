//! Mirador's hooks in a Claude Code settings file.
//!
//! Merges without touching anything else, removes only Mirador's own entries, and always copies
//! the file to `<file>.bak` before writing. Writing `~/.claude/settings.json` is only done when
//! the user asks for it ("Brancher Claude Code").

use serde_json::{Map, Value, json};
use std::io;
use std::path::{Path, PathBuf};

/// Recognizes Mirador's entries in a settings file.
pub const MARKER: &str = "mirador-hook";

/// Claude Code's default timeout for a command hook; the permission hook waits up to that.
pub const PERMISSION_TIMEOUT_SECS: u64 = 600;
const EVENT_TIMEOUT_SECS: u64 = 10;

/// (event, applies to tools, timeout in seconds)
pub const HOOKED_EVENTS: &[(&str, bool, u64)] = &[
    ("SessionStart", false, EVENT_TIMEOUT_SECS),
    ("UserPromptSubmit", false, EVENT_TIMEOUT_SECS),
    ("PermissionRequest", true, PERMISSION_TIMEOUT_SECS),
    ("PostToolUse", true, EVENT_TIMEOUT_SECS),
    ("PostToolUseFailure", true, EVENT_TIMEOUT_SECS),
    ("Notification", false, EVENT_TIMEOUT_SECS),
    ("Stop", false, EVENT_TIMEOUT_SECS),
    ("SubagentStop", false, EVENT_TIMEOUT_SECS),
    ("SessionEnd", false, EVENT_TIMEOUT_SECS),
];

/// The command line Claude Code runs: the hook binary, quoted, and its socket when not default.
pub fn hook_command(hook_binary: &Path, socket: Option<&str>) -> String {
    let mut command = quote(&hook_binary.to_string_lossy());
    if let Some(socket) = socket {
        command.push_str(" --socket ");
        command.push_str(&quote(socket));
    }
    command
}

fn quote(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-:\\".contains(c))
    {
        text.to_string()
    } else {
        format!("\"{}\"", text.replace('"', "\\\""))
    }
}

/// The `hooks` object Mirador needs, for the given command.
pub fn hooks_block(command: &str) -> Value {
    let mut hooks = Map::new();
    for (event, tools, timeout) in HOOKED_EVENTS {
        let mut group =
            json!({"hooks": [{"type": "command", "command": command, "timeout": timeout}]});
        if *tools {
            group["matcher"] = json!("*");
        }
        hooks.insert(event.to_string(), json!([group]));
    }
    Value::Object(hooks)
}

/// Replaces Mirador's hooks in `settings` with the ones for `command`; the rest is kept.
pub fn install(settings: &mut Value, command: &str) {
    uninstall(settings);
    if !settings.is_object() {
        *settings = json!({});
    }
    let hooks = settings
        .as_object_mut()
        .expect("settings is an object")
        .entry("hooks")
        .or_insert_with(|| json!({}));
    if !hooks.is_object() {
        *hooks = json!({});
    }
    let hooks = hooks.as_object_mut().expect("hooks is an object");
    if let Value::Object(block) = hooks_block(command) {
        for (event, groups) in block {
            let list = hooks.entry(event).or_insert_with(|| json!([]));
            if let (Value::Array(list), Value::Array(groups)) = (list, groups) {
                list.extend(groups);
            }
        }
    }
}

/// Removes every hook whose command mentions `mirador-hook`, and the groups and events left
/// empty. Returns how many hooks were removed.
pub fn uninstall(settings: &mut Value) -> usize {
    remove_hooks(settings, |_, hook| is_mirador_hook(hook))
}

/// Removes the hooks for which `remove(event, hook)` is true, then the groups and events left
/// empty, and `hooks` itself when nothing is left. Everything else keeps its place. Returns how
/// many hooks were removed.
pub fn remove_hooks(settings: &mut Value, mut remove: impl FnMut(&str, &Value) -> bool) -> usize {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return 0;
    };
    let mut removed = 0;
    for (event, groups) in hooks.iter_mut() {
        let Some(groups) = groups.as_array_mut() else {
            continue;
        };
        for group in groups.iter_mut() {
            if let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                let before = list.len();
                list.retain(|hook| !remove(event, hook));
                removed += before - list.len();
            }
        }
        groups.retain(|group| {
            group
                .get("hooks")
                .and_then(Value::as_array)
                .is_none_or(|list| !list.is_empty())
        });
    }
    hooks.retain(|_, groups| groups.as_array().is_none_or(|g| !g.is_empty()));
    if hooks.is_empty() {
        settings.as_object_mut().map(|s| s.shift_remove("hooks"));
    }
    removed
}

/// Every hook of the file, with its event and its group's matcher.
pub fn hooks(settings: &Value) -> Vec<HookEntry<'_>> {
    let Some(events) = settings.get("hooks").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            for hook in group
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                entries.push(HookEntry {
                    event,
                    matcher: group.get("matcher"),
                    hook,
                });
            }
        }
    }
    entries
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HookEntry<'a> {
    pub event: &'a str,
    pub matcher: Option<&'a Value>,
    pub hook: &'a Value,
}

pub fn is_installed(settings: &Value) -> bool {
    settings
        .get("hooks")
        .and_then(Value::as_object)
        .is_some_and(|hooks| {
            hooks
                .values()
                .flat_map(|g| g.as_array().into_iter().flatten())
                .any(|group| {
                    group
                        .get("hooks")
                        .and_then(Value::as_array)
                        .is_some_and(|list| list.iter().any(is_mirador_hook))
                })
        })
}

/// A hook that runs `mirador-hook`.
pub fn is_mirador_hook(hook: &Value) -> bool {
    hook.get("command")
        .and_then(Value::as_str)
        .is_some_and(|c| c.contains(MARKER))
}

/// Reads a settings file; a missing file is an empty object.
pub fn read(path: &Path) -> io::Result<Value> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(json!({})),
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e),
    }
}

/// Copies the current file to `<file>.bak` (when there is one), then writes `value`.
/// Returns the backup's path.
pub fn write_with_backup(path: &Path, value: &Value) -> io::Result<Option<PathBuf>> {
    let backup = if path.exists() {
        let backup = PathBuf::from(format!("{}.bak", path.display()));
        std::fs::copy(path, &backup)?;
        Some(backup)
    } else {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        None
    };
    let mut text = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    text.push('\n');
    std::fs::write(path, text)?;
    Ok(backup)
}

// The status line (« Usage du forfait »)
//
// Claude Code hands the plan's usage limits to the `statusLine` command only. Mirador's entry
// runs `mirador-hook statusline`; a status line the user had before is kept inside its command
// (`--previous`, the whole entry encoded), run by Mirador's, and put back as it was on
// « Déconnecter ».

/// The argument that makes `mirador-hook` the status line command.
pub const STATUS_LINE_ARG: &str = "statusline";
const PREVIOUS_ARG: &str = "--previous";

/// The status line's command: the hook command, `statusline`, and the user's previous entry.
pub fn status_line_command(command: &str, previous: Option<&Value>) -> String {
    let mut line = format!("{command} {STATUS_LINE_ARG}");
    if let Some(previous) = previous {
        line.push_str(&format!(" {PREVIOUS_ARG} {}", encode_previous(previous)));
    }
    line
}

/// The user's previous status line entry, as text the shell passes untouched (hexadecimal
/// JSON).
pub fn encode_previous(previous: &Value) -> String {
    previous
        .to_string()
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn decode_previous(text: &str) -> Option<Value> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect();
    serde_json::from_slice(&bytes?).ok()
}

/// A `statusLine` entry that runs `mirador-hook statusline`.
pub fn is_mirador_status_line(entry: &Value) -> bool {
    entry
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|c| c.contains(MARKER) && c.split_whitespace().any(|w| w == STATUS_LINE_ARG))
}

/// The user's entry kept in Mirador's, `None` when there was none.
pub fn previous_status_line(entry: &Value) -> Option<Value> {
    let command = entry.get("command")?.as_str()?;
    let mut words = command.split_whitespace();
    words.find(|w| *w == PREVIOUS_ARG)?;
    decode_previous(words.next()?)
}

/// Makes Mirador's status line the file's, keeping the user's inside it (and its other fields,
/// such as `padding`, in place). Installing again keeps the user's first entry.
pub fn install_status_line(settings: &mut Value, command: &str) {
    if !settings.is_object() {
        *settings = json!({});
    }
    let current = settings.get("statusLine").cloned();
    let previous = match current {
        None | Some(Value::Null) => None,
        Some(entry) if is_mirador_status_line(&entry) => previous_status_line(&entry),
        Some(entry) => Some(entry),
    };
    let mut entry = match &previous {
        Some(Value::Object(fields)) => Value::Object(fields.clone()),
        _ => json!({}),
    };
    entry["type"] = json!("command");
    entry["command"] = json!(status_line_command(command, previous.as_ref()));
    settings["statusLine"] = entry;
}

/// Puts the user's status line back as it was, or removes Mirador's. Returns whether the file
/// had Mirador's.
pub fn uninstall_status_line(settings: &mut Value) -> bool {
    let Some(entry) = settings.get("statusLine") else {
        return false;
    };
    if !is_mirador_status_line(entry) {
        return false;
    }
    match previous_status_line(entry) {
        Some(previous) => settings["statusLine"] = previous,
        None => {
            settings
                .as_object_mut()
                .map(|s| s.shift_remove("statusLine"));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_keeps_other_hooks_and_is_idempotent() {
        let mut settings = json!({
            "permissions": {"allow": ["Bash(ls:*)"]},
            "hooks": {"Notification": [{"hooks": [{"type": "command", "command": "terminal-notifier -message hi"}]}]}
        });
        install(&mut settings, "/opt/mirador-hook");
        install(&mut settings, "/opt/mirador-hook");
        assert!(is_installed(&settings));
        assert_eq!(settings["permissions"]["allow"][0], "Bash(ls:*)");
        let notification = settings["hooks"]["Notification"].as_array().unwrap();
        assert_eq!(notification.len(), 2, "user hook kept, Mirador added once");
        let permission = &settings["hooks"]["PermissionRequest"][0];
        assert_eq!(permission["matcher"], "*");
        assert_eq!(permission["hooks"][0]["timeout"], PERMISSION_TIMEOUT_SECS);

        assert_eq!(uninstall(&mut settings), HOOKED_EVENTS.len());
        assert!(!is_installed(&settings));
        assert_eq!(
            settings["hooks"],
            json!({"Notification": [{"hooks": [{"type": "command", "command": "terminal-notifier -message hi"}]}]})
        );
    }

    #[test]
    fn uninstall_drops_an_empty_hooks_object() {
        let mut settings = json!({"model": "opus"});
        install(&mut settings, "mirador-hook");
        uninstall(&mut settings);
        assert_eq!(settings, json!({"model": "opus"}));
    }

    #[test]
    fn quotes_paths_with_spaces() {
        assert_eq!(
            hook_command(Path::new("/opt/mirador-hook"), None),
            "/opt/mirador-hook"
        );
        assert_eq!(
            hook_command(
                Path::new("/Users/a/Library/Application Support/Mirador/mirador-hook"),
                Some("/tmp/m.sock")
            ),
            "\"/Users/a/Library/Application Support/Mirador/mirador-hook\" --socket /tmp/m.sock"
        );
    }

    #[test]
    fn the_status_line_keeps_the_users_own() {
        // No status line before: Mirador's alone, removed on the way out.
        let mut settings = json!({"model": "opus"});
        install_status_line(&mut settings, "/opt/mirador-hook");
        assert_eq!(
            settings["statusLine"],
            json!({"type": "command", "command": "/opt/mirador-hook statusline"})
        );
        assert!(uninstall_status_line(&mut settings));
        assert_eq!(settings, json!({"model": "opus"}));

        // The user's own: kept inside Mirador's, with its fields, and put back exactly.
        let own =
            json!({"type": "command", "command": "~/bin/line.sh 'a b' | tr x y", "padding": 2});
        let original = json!({"statusLine": own.clone(), "model": "opus"});
        let mut settings = original.clone();
        install_status_line(
            &mut settings,
            "\"/Apps/Mirador.app/mirador-hook\" --socket /tmp/m.sock",
        );
        let entry = &settings["statusLine"];
        assert!(is_mirador_status_line(entry));
        assert_eq!(entry["padding"], 2);
        assert_eq!(previous_status_line(entry), Some(own.clone()));
        // Installing again (a new hook path) keeps the user's first entry.
        install_status_line(&mut settings, "/new/mirador-hook");
        assert_eq!(previous_status_line(&settings["statusLine"]), Some(own));
        assert!(
            settings["statusLine"]["command"]
                .as_str()
                .unwrap()
                .starts_with("/new/mirador-hook statusline --previous ")
        );
        assert!(uninstall_status_line(&mut settings));
        assert_eq!(settings, original);
        // A status line that is not Mirador's is left alone.
        assert!(!uninstall_status_line(&mut settings));
        assert_eq!(settings, original);
    }

    #[test]
    fn previous_entries_survive_the_shell() {
        let value = json!({"command": "echo \"é\" $HOME `x` ; 'y'"});
        let encoded = encode_previous(&value);
        assert!(encoded.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(decode_previous(&encoded), Some(value));
        assert_eq!(decode_previous("abc"), None);
        assert_eq!(decode_previous("zz"), None);
    }

    #[test]
    fn writes_a_backup_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".claude/settings.local.json");
        assert_eq!(read(&path).unwrap(), json!({}));
        assert_eq!(write_with_backup(&path, &json!({"a": 1})).unwrap(), None);
        let backup = write_with_backup(&path, &json!({"a": 2})).unwrap().unwrap();
        assert_eq!(read(&backup).unwrap(), json!({"a": 1}));
        assert_eq!(read(&path).unwrap(), json!({"a": 2}));
    }
}
