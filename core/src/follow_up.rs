//! « Message de suivi » : a short message typed in Mirador and sent into a conversation that is
//! open in the editor (cahier des charges, V2). The interface brings the editor window to the
//! front, focuses the extension's message box, pastes the text, then presses the send key.
//!
//! Fragile by nature (it depends on the extension's layout), so it is a setting, off by default,
//! and every step checks what it can before typing anything. What does not depend on the
//! screen lives here: what may be sent, the message box's label, and the send key.

use crate::detect::manifest::strip_jsonc;
use crate::launcher::Editor;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Longest message Mirador sends, the same as a link's prompt (see
/// [`crate::launcher::MAX_PROMPT_CHARS`]).
pub const MAX_CHARS: usize = crate::launcher::MAX_PROMPT_CHARS;

/// The accessible name of the extension's message box (`aria-label` of its `contenteditable`
/// div, read in the extension's webview code, version 2.1.335). The interface finds the box by
/// this name, through the system's accessibility API.
pub const INPUT_LABEL: &str = "Message input";

/// The extension's setting that moves « send » from Enter to Ctrl+Enter (Cmd+Enter on macOS).
const CTRL_ENTER_SETTING: &str = "claudeCode.useCtrlEnterToSend";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FollowUpError {
    #[error("{}", tr!("Le message est vide."))]
    Empty,
    #[error("{}", tr!("Le message dépasse {0} caractères.", MAX_CHARS))]
    TooLong,
    #[error("{}", tr!("Le message contient des caractères de contrôle."))]
    ControlCharacters,
    /// The extension would run it as a command (`/clear` empties the conversation), and this
    /// one does not work as a message.
    #[error(
        "{}",
        tr!("Cette commande « / » se lance directement dans l'éditeur : Mirador ne l'envoie pas.")
    )]
    SlashCommand,
}

/// The message as it will be pasted: trimmed, checked. A `/` command is refused.
pub fn validate(text: &str) -> Result<String, FollowUpError> {
    validate_with(text, |_| false)
}

/// [`validate`], with the `/` commands `sends_command` accepts (those that work as a message:
/// see `chat_tools::commands::sendable`). `/clear` and the extension's dialogs stay refused.
pub fn validate_with(
    text: &str,
    sends_command: impl Fn(&str) -> bool,
) -> Result<String, FollowUpError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(FollowUpError::Empty);
    }
    if text.chars().count() > MAX_CHARS {
        return Err(FollowUpError::TooLong);
    }
    if text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(FollowUpError::ControlCharacters);
    }
    if text.starts_with('/') && !sends_command(text) {
        return Err(FollowUpError::SlashCommand);
    }
    Ok(text.to_string())
}

/// The key that sends a message in the extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendKey {
    /// Enter (the default).
    Enter,
    /// Ctrl+Enter, Cmd+Enter on macOS (`claudeCode.useCtrlEnterToSend`).
    ModifiedEnter,
}

/// The send key from the editor's user settings; Enter when they cannot be read.
pub fn send_key(editor: &Editor) -> SendKey {
    user_settings_path(editor)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| send_key_from_settings(&text))
        .unwrap_or(SendKey::Enter)
}

/// The send key from the text of a `settings.json` (JSON with comments).
pub fn send_key_from_settings(text: &str) -> SendKey {
    let modified = serde_json::from_str::<Value>(&strip_jsonc(text))
        .ok()
        .and_then(|json| json.get(CTRL_ENTER_SETTING).and_then(Value::as_bool))
        .unwrap_or(false);
    if modified {
        SendKey::ModifiedEnter
    } else {
        SendKey::Enter
    }
}

/// `<config dir>/Cursor/User/settings.json` (`Code` for VS Code, the editor's own folder for
/// the others).
pub fn user_settings_path(editor: &Editor) -> Option<PathBuf> {
    dirs::config_dir().and_then(|base| settings_path_in(&base, editor))
}

fn settings_path_in(config_dir: &Path, editor: &Editor) -> Option<PathBuf> {
    let folder = editor.data_dir.as_deref()?;
    Some(config_dir.join(folder).join("User").join("settings.json"))
}

/// Whether a session runs in the editor's extension (and not in a terminal), from the
/// `CLAUDE_CODE_ENTRYPOINT` the hook read.
pub fn runs_in_editor(entrypoint: Option<&str>) -> bool {
    entrypoint == Some("claude-vscode")
}

/// Longest tab title the extension gives a conversation; a longer name is cut there, without
/// « … » (`rename_tab` in the extension, version 2.1.340).
const TAB_TITLE_CHARS: usize = 200;

/// The editor window titled `window_title` shows the conversation named `conversation` in front.
/// A VS Code window is titled after its active tab (`${activeEditorShort} — ${rootName}`), and
/// the extension names a conversation's tab after the conversation: the whole name, its first
/// 200 characters, or a start cut with « … ». Case and spaces around are left out. Lets the
/// interface skip the extension's link, or stop waiting as soon as the tab has come.
pub fn window_shows_conversation(window_title: &str, conversation: &str) -> bool {
    let title = crate::editor_windows::title_parts(window_title);
    // A single part is the folder: no tab is open.
    let [tab, _, ..] = title.parts.as_slice() else {
        return false;
    };
    let name = conversation
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if tab.is_empty() || name.is_empty() {
        return false;
    }
    if *tab == name {
        return true;
    }
    if let Some(stem) = tab.strip_suffix('\u{2026}') {
        let stem = stem.trim_end();
        return !stem.is_empty() && name.starts_with(stem);
    }
    tab.chars().count() >= TAB_TITLE_CHARS && name.starts_with(tab.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_message() {
        assert_eq!(
            validate("  Lance les tests.\n").unwrap(),
            "Lance les tests."
        );
        assert_eq!(validate("ligne 1\nligne 2").unwrap(), "ligne 1\nligne 2");
        assert_eq!(validate(" \n "), Err(FollowUpError::Empty));
        assert_eq!(validate("a\u{1b}b"), Err(FollowUpError::ControlCharacters));
        assert_eq!(validate("/clear"), Err(FollowUpError::SlashCommand));
        assert_eq!(
            validate_with("/compact", |text| text.starts_with("/compact")).unwrap(),
            "/compact"
        );
        assert_eq!(
            validate_with("/clear", |text| text.starts_with("/compact")),
            Err(FollowUpError::SlashCommand)
        );
        assert_eq!(
            validate(&"a".repeat(MAX_CHARS + 1)),
            Err(FollowUpError::TooLong)
        );
        assert!(validate(&"é".repeat(MAX_CHARS)).is_ok());
    }

    #[test]
    fn reads_the_send_key() {
        assert_eq!(send_key_from_settings("{}"), SendKey::Enter);
        assert_eq!(send_key_from_settings("pas du json"), SendKey::Enter);
        let settings = r#"{
            // Cmd+Enter to send
            "claudeCode.useCtrlEnterToSend": true,
            "editor.fontSize": 13,
        }"#;
        assert_eq!(send_key_from_settings(settings), SendKey::ModifiedEnter);
        assert_eq!(
            send_key_from_settings(r#"{"claudeCode.useCtrlEnterToSend": false}"#),
            SendKey::Enter
        );
    }

    #[test]
    fn settings_paths() {
        let base = Path::new("/config");
        assert_eq!(
            settings_path_in(base, &crate::editors::known("cursor").unwrap()).unwrap(),
            PathBuf::from("/config/Cursor/User/settings.json")
        );
        assert_eq!(
            settings_path_in(base, &crate::editors::known("vscode").unwrap()).unwrap(),
            PathBuf::from("/config/Code/User/settings.json")
        );
    }

    #[test]
    fn only_extension_sessions_take_a_follow_up() {
        assert!(runs_in_editor(Some("claude-vscode")));
        assert!(!runs_in_editor(Some("cli")));
        assert!(!runs_in_editor(None));
    }

    #[test]
    fn tells_the_conversation_in_front() {
        let shows = window_shows_conversation;
        assert!(shows(
            "Projet depuis le zip — mirador",
            "Projet depuis le zip"
        ));
        assert!(shows(
            "● projet depuis le zip — mirador — Cursor",
            "Projet depuis le zip\n"
        ));
        assert!(shows(
            "Authentification GFA via… — VPS (Workspace)",
            "Authentification GFA via GD com"
        ));
        let long = "a".repeat(230);
        assert!(shows(&format!("{} — mirador", &long[..200]), &long));
        // Another conversation, the folder alone, no name.
        assert!(!shows("Points bloquants — mirador", "Projet depuis le zip"));
        assert!(!shows("Projet — mirador", "Projet depuis le zip"));
        assert!(!shows("mirador", "mirador"));
        assert!(!shows("Cursor", "Cursor"));
        assert!(!shows("Projet depuis le zip — mirador", "  "));
        assert!(!shows("… — mirador", "Projet"));
    }
}
