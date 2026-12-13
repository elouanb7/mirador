//! « Raccourci global » : the core stores it the way the Mac writes it (« ⌃⌥Space »); this
//! module reads that text, or the words a Windows or Linux user types (« Ctrl+Alt+Espace »),
//! and turns it into a system hot key and a label for this system.

use mirador_core::tr;
use tauri_plugin_global_shortcut::Shortcut;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Modifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// ⌘ on a Mac, the Windows key, Super on Linux.
    pub super_key: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    pub modifiers: Modifiers,
    /// The key's canonical name: « Space », « Return », « F5 », « K », « 7 ».
    pub key: String,
}

const MODIFIER_WORDS: &[(&str, char)] = &[
    ("ctrl", '⌃'),
    ("control", '⌃'),
    ("contrôle", '⌃'),
    ("alt", '⌥'),
    ("opt", '⌥'),
    ("option", '⌥'),
    ("altgr", '⌥'),
    ("shift", '⇧'),
    ("maj", '⇧'),
    ("cmd", '⌘'),
    ("command", '⌘'),
    ("super", '⌘'),
    ("win", '⌘'),
    ("windows", '⌘'),
    ("meta", '⌘'),
];

/// Named keys: what may be typed → the canonical name the Mac app reads too.
const NAMED_KEYS: &[(&str, &str)] = &[
    ("space", "Space"),
    ("espace", "Space"),
    ("␣", "Space"),
    ("return", "Return"),
    ("enter", "Return"),
    ("entrée", "Return"),
    ("↩", "Return"),
    ("tab", "Tab"),
    ("⇥", "Tab"),
    ("escape", "Escape"),
    ("esc", "Escape"),
    ("échap", "Escape"),
    ("⎋", "Escape"),
    ("delete", "Delete"),
    ("backspace", "Delete"),
    ("⌫", "Delete"),
    ("left", "Left"),
    ("←", "Left"),
    ("right", "Right"),
    ("→", "Right"),
    ("up", "Up"),
    ("↑", "Up"),
    ("down", "Down"),
    ("↓", "Down"),
];

/// Reads « ⌃⌥Space », « ctrl+alt+space », « Ctrl + Maj + K ». At least one modifier other than
/// Shift is needed: a global hot key on a bare letter would eat that letter everywhere.
pub fn parse(text: &str) -> Option<Keys> {
    let mut modifiers = Modifiers {
        control: false,
        alt: false,
        shift: false,
        super_key: false,
    };
    let mut set = |symbol: char| match symbol {
        '⌃' => modifiers.control = true,
        '⌥' => modifiers.alt = true,
        '⇧' => modifiers.shift = true,
        _ => modifiers.super_key = true,
    };

    let mut rest = text.trim();
    // Words first (« ctrl+alt+space »), then symbols (« ⌃⌥Space »), as the Mac app reads them.
    while let Some(plus) = rest.find('+').filter(|&i| i > 0) {
        let word = rest[..plus].trim().to_lowercase();
        let Some(&(_, symbol)) = MODIFIER_WORDS.iter().find(|(w, _)| *w == word) else {
            break;
        };
        set(symbol);
        rest = rest[plus + 1..].trim_start();
    }
    while let Some(first) = rest.chars().next().filter(|c| "⌃⌥⇧⌘".contains(*c)) {
        set(first);
        rest = rest[first.len_utf8()..].trim_start();
    }

    let key = canonical_key(rest.trim())?;
    if !(modifiers.control || modifiers.alt || modifiers.super_key) {
        return None;
    }
    Some(Keys { modifiers, key })
}

fn canonical_key(key: &str) -> Option<String> {
    let lower = key.to_lowercase();
    if let Some(&(_, name)) = NAMED_KEYS.iter().find(|(word, _)| *word == lower) {
        return Some(name.to_string());
    }
    if let Some(number) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=12).contains(&number).then(|| format!("F{number}"));
    }
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase().to_string()),
        _ => None,
    }
}

impl Keys {
    /// As the core stores it: « ⌃⌥Space », the Mac's way.
    pub fn stored(&self) -> String {
        let m = self.modifiers;
        let mut text = String::new();
        for (on, symbol) in [
            (m.control, '⌃'),
            (m.alt, '⌥'),
            (m.shift, '⇧'),
            (m.super_key, '⌘'),
        ] {
            if on {
                text.push(symbol);
            }
        }
        text.push_str(&self.key);
        text
    }

    /// As this system writes it: « Ctrl + Alt + Espace ».
    pub fn label(&self) -> String {
        let m = self.modifiers;
        let super_name = if cfg!(windows) { "Win" } else { "Super" };
        let mut parts: Vec<&str> = Vec::new();
        for (on, name) in [
            (m.control, "Ctrl"),
            (m.alt, "Alt"),
            (m.shift, tr!("Maj")),
            (m.super_key, super_name),
        ] {
            if on {
                parts.push(name);
            }
        }
        let key = match self.key.as_str() {
            "Space" => tr!("Espace"),
            "Return" => tr!("Entrée"),
            "Escape" => tr!("Échap"),
            "Delete" => tr!("Retour arrière"),
            "Left" => "←",
            "Right" => "→",
            "Up" => "↑",
            "Down" => "↓",
            other => other,
        };
        parts.push(key);
        parts.join(" + ")
    }

    /// The system hot key.
    pub fn shortcut(&self) -> Option<Shortcut> {
        let m = self.modifiers;
        let mut accelerator: Vec<&str> = Vec::new();
        for (on, name) in [
            (m.control, "CONTROL"),
            (m.alt, "ALT"),
            (m.shift, "SHIFT"),
            (m.super_key, "SUPER"),
        ] {
            if on {
                accelerator.push(name);
            }
        }
        let key = match self.key.as_str() {
            "Space" => "SPACE".to_string(),
            "Return" => "ENTER".to_string(),
            "Tab" => "TAB".to_string(),
            "Escape" => "ESCAPE".to_string(),
            "Delete" => "BACKSPACE".to_string(),
            "Left" => "LEFT".to_string(),
            "Right" => "RIGHT".to_string(),
            "Up" => "UP".to_string(),
            "Down" => "DOWN".to_string(),
            other => other.to_uppercase(),
        };
        let accelerator = format!("{}+{key}", accelerator.join("+"));
        accelerator.parse().ok()
    }
}

/// The label of the stored shortcut, « Aucun » when there is none, the text as is when unread.
pub fn label(stored: &str) -> String {
    if stored.trim().is_empty() {
        return tr!("Aucun").to_string();
    }
    parse(stored).map_or_else(|| stored.to_string(), |keys| keys.label())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_mac_default() {
        let keys = parse("⌃⌥Space").unwrap();
        assert!(keys.modifiers.control && keys.modifiers.alt);
        assert!(!keys.modifiers.shift && !keys.modifiers.super_key);
        assert_eq!(keys.key, "Space");
        assert_eq!(keys.stored(), "⌃⌥Space");
        assert_eq!(keys.label(), "Ctrl + Alt + Espace");
        assert!(keys.shortcut().is_some());
    }

    #[test]
    fn reads_words_typed_on_windows_and_linux() {
        assert_eq!(parse("Ctrl+Alt+Espace").unwrap().stored(), "⌃⌥Space");
        assert_eq!(parse("ctrl + maj + k").unwrap().stored(), "⌃⇧K");
        assert_eq!(parse("Win+F5").unwrap().stored(), "⌘F5");
        // Stored in the Mac's order: ⌃ ⌥ ⇧ ⌘.
        assert_eq!(parse("⌘⇧K").unwrap().stored(), "⇧⌘K");
        assert_eq!(parse("Alt+Entrée").unwrap().stored(), "⌥Return");
    }

    #[test]
    fn refuses_what_would_eat_a_key_everywhere() {
        assert_eq!(parse("K"), None);
        assert_eq!(parse("Shift+K"), None);
        assert_eq!(parse("Ctrl+"), None);
        assert_eq!(parse("Ctrl+Alt+Dièse"), None);
        assert_eq!(parse("Ctrl+F13"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn labels_for_the_settings() {
        assert_eq!(label(""), "Aucun");
        assert_eq!(label("⌃⇧K"), "Ctrl + Maj + K");
        assert_eq!(label("n'importe quoi"), "n'importe quoi");
    }

    #[test]
    fn labels_in_english() {
        use mirador_core::i18n::{self, Language};
        i18n::with_language(Language::En, || {
            assert_eq!(label(""), "None");
            assert_eq!(label("⌃⇧K"), "Ctrl + Shift + K");
            assert_eq!(label("⌃⌥Space"), "Ctrl + Alt + Space");
            assert_eq!(parse("⌥Return").unwrap().label(), "Alt + Enter");
        });
    }

    #[test]
    fn every_canonical_key_makes_a_hot_key() {
        for key in [
            "Space", "Return", "Tab", "Escape", "Delete", "Left", "Right", "Up", "Down", "F1",
            "F12", "A", "Z", "0", "9",
        ] {
            let keys = parse(&format!("⌃{key}")).unwrap();
            assert!(keys.shortcut().is_some(), "{key}");
        }
    }
}
