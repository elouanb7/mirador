//! The app's settings (« Réglages »). They live in the core so Windows and Linux get the same
//! ones (cahier des charges: « Le réglage vit dans le cœur »). Stored as one JSON object in the
//! `settings` table; a missing or unreadable field falls back to its default alone, so a value
//! written by a newer Mirador never resets the others.

use crate::api_keys::Provider;
use crate::currency::Currency;
use crate::dictation;
use crate::i18n::Language;
use crate::palette;
use crate::picker::{DEFAULT_OLLAMA_MODEL, FallbackPicker};
use crate::session_accounts;
use crate::session_accounts::openrouter::{MAX_PICKED, OpenRouterModel};
use crate::store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The key of the `settings` table that holds them.
pub const SETTINGS_KEY: &str = "app_settings";
/// Answered requests are kept this long (cahier des charges: 30 days).
pub const DEFAULT_HISTORY_DAYS: u32 = 30;
pub const DEFAULT_SHORTCUT: &str = "⌃⌥Space";
pub const MAX_HOVER_DELAY_MS: u32 = 3000;
/// « Délai avant fermeture » : under half a second the answer would seem to slam the notch shut.
pub const CLOSE_DELAY_RANGE_MS: std::ops::RangeInclusive<u32> = 500..=10_000;
pub const MAX_NOTCH_CARDS: u32 = 5;
pub const MAX_HISTORY_DAYS: u32 = 365;
/// The sounds « Son à l'arrivée d'une demande » offers, by their macOS name (the Windows and
/// Linux app plays its own sound of the same name). The first is the default.
pub const NOTCH_SOUNDS: [&str; 2] = ["Tink", "Glass"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follows the system.
    #[default]
    Auto,
    Light,
    Dark,
}

/// « Thème de l'encoche » (of the floating window on Windows and Linux): black like the screen's
/// edge whatever the app's theme, light, or the app's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotchAppearance {
    #[default]
    Dark,
    Light,
    /// The app's: [`AppSettings::appearance`], the system's when it is on Auto.
    App,
}

/// « Bouton Autoriser » : in the signal color, or in ink for a quieter app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AllowButtonStyle {
    #[default]
    Color,
    Ink,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// « Langue » : the interface's language; `None` follows the system (English when the
    /// system's is one Mirador does not speak). See [`crate::i18n`].
    pub language: Option<Language>,
    /// « Monnaie » : the currency the « équivalent API » shows in (`EUR`); `None` follows the
    /// system's country. See [`crate::currency`].
    pub currency: Option<String>,
    pub appearance: Appearance,
    pub notch_appearance: NotchAppearance,
    /// « Couleur » : `#rrggbb`; `None` is the charter's orange (see [`palette::SWATCHES`]).
    /// It colors what waits for an answer and, through [`AppSettings::accent_palette`], the
    /// accent too (« En cours », selection, switches, focus).
    pub signal_color: Option<String>,
    /// « Couleur d'accent du Mac » (« du système » on Windows and Linux) : « Couleur » follows
    /// the system's accent, which the app reads and hands to the core; `signal_color` is then
    /// left aside (kept for when a swatch is chosen again). Off for settings saved before it.
    pub follow_system_accent: bool,
    pub allow_button: AllowButtonStyle,
    /// « Verre » : the glass (translucent material) also on the content's blocks, not only on the
    /// sidebar and the toolbar. The system's « Réduire la transparence » wins over it.
    pub glass_content: bool,
    /// The notch opens when the pointer rests on it...
    pub notch_open_on_hover: bool,
    /// ...for this long.
    pub notch_hover_delay_ms: u32,
    /// The open notch closes by itself once nothing is left to answer, even with the pointer on
    /// it... (On Windows and Linux the floating window always hides then.)
    pub notch_close_after_answer: bool,
    /// ...after this long.
    pub notch_close_delay_ms: u32,
    /// A discreet sound when a request arrives...
    pub notch_sound: bool,
    /// ...this one, one of [`NOTCH_SOUNDS`] (« Aucun » is `notch_sound` off).
    pub notch_sound_name: String,
    /// Requests shown in the open notch; the others wait in the window.
    pub notch_cards: u32,
    /// « Ramener l'éditeur quand une autorisation l'attend » : when Claude Code shows a
    /// permission in the editor (auto mode took it back from the hook), the editor's window of
    /// that session comes to the front. Only shows the window: never an answer. Off by default.
    pub raise_editor_for_prompts: bool,
    /// Opens the command bar from any app; empty: none.
    pub global_shortcut: String,
    /// The editor new sessions open in (`cursor`, `vscode`, `windsurf`…: `editors::Editor::id`).
    /// A workspace opens in the editor of its latest session.
    pub editor: String,
    /// The editors chosen at the first setup (or in Réglages › Éditeurs): their windows get
    /// thumbnails and are put in front. Empty: every editor found with the Claude Code extension.
    pub editors: Vec<String>,
    /// The first setup was gone through (or skipped).
    pub setup_done: bool,
    /// Days answered requests are kept.
    pub history_days: u32,
    /// Applied by the app (login item).
    pub launch_at_login: bool,
    /// The app's icon in the Dock (taskbar on Windows and Linux), even with its window closed.
    pub show_in_dock: bool,
    /// An icon in the menu bar (system tray on Windows and Linux) with the pending count.
    pub show_in_menu_bar: bool,
    /// « Masquer les workspaces au repos » : the window's sidebar lists only the workspaces with
    /// something waiting, at work or to review; the pinned ones and the one open stay.
    pub sidebar_hide_idle: bool,
    /// « Choix du projet » : the steps after the keywords, in this order, each when on
    /// (`picker::cascade`). Apple's model, on the Mac only (run by the app).
    pub picker_apple: bool,
    /// Jev (TypeSafe), with a TypeSafe key saved.
    pub picker_jev: bool,
    /// Claude Haiku: the API with an Anthropic key saved, `claude -p` otherwise.
    pub picker_haiku: bool,
    /// A local model served by Ollama.
    pub picker_ollama: bool,
    /// Before the four switches above. Not read by the cascade: it mirrors the switches, and is
    /// turned into them when an interface that only knows it changes it
    /// ([`AppSettings::with_legacy_picker`]), or when settings saved before them are read.
    pub fallback_picker: FallbackPicker,
    /// The Ollama model for [`AppSettings::picker_ollama`].
    pub ollama_model: String,
    /// « Vignettes en direct » : a picture of each editor window next to its workspace, taken
    /// every 2 s while Mirador's window is on screen. Needs the screen recording permission.
    pub live_thumbnails: bool,
    /// « Message de suivi depuis Mirador » : a message typed in Mirador is pasted into the
    /// conversation in the editor and sent. Fragile (it depends on the extension's layout).
    pub follow_up_messages: bool,
    /// « Quotas demandés à Claude Code » : Mirador starts Claude Code without a prompt now and
    /// then to read the plan's usage limits (`usage_probe`), which the editor's sessions never
    /// hand over. No message to Claude, no token spent.
    pub usage_from_claude_code: bool,
    /// « Afficher les sessions Codex » (Réglages › Outils d'IA) : Codex's sessions are read
    /// from its folder and listed beside Claude Code's, read only. Off: the core stops reading
    /// them and leaves them out of what it lists. On by default.
    pub show_codex_sessions: bool,
    /// « Automatique » (Réglages › Outils d'IA), tool by tool, by their ids in `tool_updates`: a
    /// new version of these is installed as soon as it is seen. None by default: it changes what
    /// the user installed.
    pub auto_updated_tools: Vec<String>,
    /// « Compte par défaut » (Réglages › Clés API) : the provider whose key pays for the sessions
    /// started in Mirador ([`crate::session_accounts`]); `None`, the default: the subscription.
    pub session_account: Option<String>,
    /// The models picked in OpenRouter's list, offered with its key.
    pub openrouter_models: Vec<OpenRouterModel>,
    /// « Réponse proposée » : when Claude ends its turn with « Fait / À valider / Suite », Jev
    /// and Claude Haiku suggest a short reply, shown in the chat's field (`reply_suggestion`).
    /// Sends Claude's closing lines out: off by default.
    pub suggest_replies: bool,
    /// « Sessions sans éditeur » while they were a trial: the Windows and Linux interface still
    /// shows « Lancer dans Mirador » only when it is on. The Mac offers them always (« Lancer »
    /// starts in Mirador, its menu opens the editor instead) and the core no longer checks it.
    pub hosted_sessions: bool,
    /// « Dictée » : who turns the composer's dictation into text. Apple's speech recognition,
    /// on the Mac, by default (nothing leaves the machine); a cloud engine with its key.
    pub dictation_engine: dictation::Engine,
    /// « Relecture par Haiku » : Claude Haiku corrects the dictated text once the dictation is
    /// over. On by default: it only runs once an Anthropic key is saved, and the text it
    /// proposes is never sent without the user's ↩.
    pub dictation_review: bool,
    /// « Mises à jour automatiques » : at launch then every hour (`UPDATE_CHECK_INTERVAL_SECS`,
    /// the computer's sleep counted), the app reads the latest
    /// version's notice on GitHub (Sparkle's appcast on the Mac, Tauri's `latest.json`
    /// elsewhere), downloads a newer one in the background and offers « Installer et relancer ».
    /// Without that click, the Mac installs it when Mirador quits (Sparkle's way); Windows and
    /// Linux wait for the click.
    pub check_for_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: None,
            currency: None,
            appearance: Appearance::Auto,
            notch_appearance: NotchAppearance::Dark,
            signal_color: None,
            follow_system_accent: false,
            allow_button: AllowButtonStyle::Color,
            glass_content: true,
            notch_open_on_hover: true,
            notch_hover_delay_ms: 400,
            notch_close_after_answer: true,
            notch_close_delay_ms: 1000,
            notch_sound: true,
            notch_sound_name: NOTCH_SOUNDS[0].to_string(),
            notch_cards: 3,
            raise_editor_for_prompts: false,
            global_shortcut: DEFAULT_SHORTCUT.to_string(),
            editor: crate::editors::DEFAULT_EDITOR.to_string(),
            editors: Vec::new(),
            setup_done: false,
            history_days: DEFAULT_HISTORY_DAYS,
            launch_at_login: false,
            show_in_dock: true,
            show_in_menu_bar: true,
            sidebar_hide_idle: false,
            picker_apple: false,
            picker_jev: true,
            picker_haiku: true,
            picker_ollama: false,
            fallback_picker: legacy_picker(true, false),
            ollama_model: DEFAULT_OLLAMA_MODEL.to_string(),
            live_thumbnails: false,
            follow_up_messages: false,
            usage_from_claude_code: true,
            show_codex_sessions: true,
            auto_updated_tools: Vec::new(),
            session_account: None,
            openrouter_models: Vec::new(),
            suggest_replies: false,
            hosted_sessions: false,
            dictation_engine: dictation::Engine::Apple,
            dictation_review: true,
            check_for_updates: true,
        }
    }
}

impl AppSettings {
    /// Reads the stored JSON. Each field that is missing or unreadable takes its default.
    /// Settings saved before the four switches of « Choix du projet » get them from
    /// `fallback_picker` ([`AppSettings::migrated_picker`]).
    pub fn from_json(text: &str) -> Self {
        let defaults = Self::default();
        let Ok(Value::Object(stored)) = serde_json::from_str::<Value>(text) else {
            return defaults;
        };
        let before_switches = stored.contains_key("fallback_picker")
            && !PICKER_SWITCHES.iter().any(|key| stored.contains_key(*key));
        let Ok(Value::Object(mut merged)) = serde_json::to_value(&defaults) else {
            return defaults;
        };
        for (key, value) in stored {
            let Some(slot) = merged.get_mut(&key) else {
                continue;
            };
            let previous = std::mem::replace(slot, value);
            if serde_json::from_value::<Self>(Value::Object(merged.clone())).is_err() {
                merged.insert(key, previous);
            }
        }
        match serde_json::from_value::<Self>(Value::Object(merged)) {
            Ok(settings) if before_switches => settings.migrated_picker().sanitized(),
            Ok(settings) => settings.sanitized(),
            Err(_) => defaults,
        }
    }

    /// Settings saved before the switches: `fallback_picker` was the user's choice. « Ollama »
    /// keeps everything on the machine (Haiku off); « Claude Haiku » keeps Haiku; « Aucun »
    /// was the default, so the new defaults apply (Jev and Haiku on). Apple's model stays off.
    pub fn migrated_picker(mut self) -> Self {
        match self.fallback_picker {
            FallbackPicker::Off => {}
            FallbackPicker::Ollama => {
                self.picker_ollama = true;
                self.picker_haiku = false;
            }
            FallbackPicker::Haiku => self.picker_haiku = true,
        }
        self
    }

    /// An interface that only knows `fallback_picker` (the Windows and Linux app, an older Mac
    /// app) changed it and left the switches as they were: its choice goes to the switches.
    /// « Aucun » turns Haiku and Ollama off, the others turn one on and the other off; Jev and
    /// Apple's model are left alone.
    pub fn with_legacy_picker(mut self, previous: &AppSettings) -> Self {
        let switches_unchanged = self.picker_apple == previous.picker_apple
            && self.picker_jev == previous.picker_jev
            && self.picker_haiku == previous.picker_haiku
            && self.picker_ollama == previous.picker_ollama;
        if switches_unchanged && self.fallback_picker != previous.fallback_picker {
            self.picker_haiku = self.fallback_picker == FallbackPicker::Haiku;
            self.picker_ollama = self.fallback_picker == FallbackPicker::Ollama;
        }
        self.fallback_picker = legacy_picker(self.picker_haiku, self.picker_ollama);
        self
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }

    /// What the user asked for, checked: a color must be `#rrggbb`. Numbers are brought back
    /// into range.
    pub fn validated(self) -> Result<Self, String> {
        match &self.signal_color {
            Some(color) if palette::normalize_hex(color).is_none() => Err(tr!(
                "« {0} » n'est pas une couleur : il faut la forme #rrggbb.",
                color
            )),
            _ => Ok(self.sanitized()),
        }
    }

    /// Values back into range; the charter's orange, or an unreadable color, stored as none.
    pub fn sanitized(mut self) -> Self {
        let defaults = Self::default();
        self.currency = self
            .currency
            .as_deref()
            .and_then(Currency::from_code)
            .map(|currency| currency.code.to_string());
        self.signal_color = self
            .signal_color
            .as_deref()
            .and_then(palette::normalize_hex)
            .filter(|hex| hex != palette::DEFAULT_SIGNAL);
        self.notch_hover_delay_ms = self.notch_hover_delay_ms.min(MAX_HOVER_DELAY_MS);
        self.notch_close_delay_ms = self
            .notch_close_delay_ms
            .clamp(*CLOSE_DELAY_RANGE_MS.start(), *CLOSE_DELAY_RANGE_MS.end());
        self.notch_cards = self.notch_cards.clamp(1, MAX_NOTCH_CARDS);
        self.notch_sound_name = NOTCH_SOUNDS
            .iter()
            .find(|name| name.eq_ignore_ascii_case(self.notch_sound_name.trim()))
            .unwrap_or(&NOTCH_SOUNDS[0])
            .to_string();
        self.history_days = self.history_days.clamp(1, MAX_HISTORY_DAYS);
        self.global_shortcut = self.global_shortcut.trim().to_string();
        self.ollama_model = match self.ollama_model.trim() {
            "" => defaults.ollama_model,
            model => model.to_string(),
        };
        self.fallback_picker = legacy_picker(self.picker_haiku, self.picker_ollama);
        let id_like = |id: &String| {
            !id.is_empty()
                && id.len() <= 40
                && id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        };
        if !id_like(&self.editor) {
            self.editor = defaults.editor;
        }
        let mut seen = std::collections::HashSet::new();
        self.editors
            .retain(|id| id_like(id) && seen.insert(id.clone()));
        self.editors.truncate(20);
        let mut seen = std::collections::HashSet::new();
        self.auto_updated_tools
            .retain(|id| crate::tool_updates::tool(id).is_some() && seen.insert(id.clone()));
        let mut seen = std::collections::HashSet::new();
        self.openrouter_models
            .retain(|model| model.is_valid() && seen.insert(model.id.clone()));
        self.openrouter_models.truncate(MAX_PICKED);
        // An account that has no model to start a session with is no default.
        self.session_account = self.session_account.filter(|id| {
            session_accounts::provider(id)
                .is_some_and(|p| p != Provider::OpenRouter || !self.openrouter_models.is_empty())
        });
        self
    }

    /// The signal colors for a theme.
    pub fn signal_palette(&self, dark: bool) -> palette::SignalPalette {
        self.signal_palette_with(None, dark)
    }

    /// The accent colors for a theme (fill, soft background, text on the fill): the same
    /// « Couleur » as the signal (see [`palette::accent_palette`]).
    pub fn accent_palette(&self, dark: bool) -> palette::SignalPalette {
        self.accent_palette_with(None, dark)
    }

    /// The signal colors for a theme, `system_accent` being the system's accent as the app
    /// read it (`#rrggbb`; `None`: none). It only counts with [`Self::follow_system_accent`].
    pub fn signal_palette_with(
        &self,
        system_accent: Option<&str>,
        dark: bool,
    ) -> palette::SignalPalette {
        if self.follow_system_accent {
            palette::system_signal_palette(system_accent, dark)
        } else {
            palette::signal_palette(self.signal_color.as_deref(), dark)
        }
    }

    /// The accent colors for a theme, with the system's accent (see
    /// [`Self::signal_palette_with`]).
    pub fn accent_palette_with(
        &self,
        system_accent: Option<&str>,
        dark: bool,
    ) -> palette::SignalPalette {
        if self.follow_system_accent {
            palette::system_accent_palette(system_accent, dark)
        } else {
            palette::accent_palette(&self.signal_palette(dark), dark)
        }
    }
}

/// The switches of « Choix du projet », as stored.
const PICKER_SWITCHES: [&str; 4] = [
    "picker_apple",
    "picker_jev",
    "picker_haiku",
    "picker_ollama",
];

/// `fallback_picker` mirroring the switches: Haiku when on, else Ollama when on, else none.
fn legacy_picker(haiku: bool, ollama: bool) -> FallbackPicker {
    match (haiku, ollama) {
        (true, _) => FallbackPicker::Haiku,
        (false, true) => FallbackPicker::Ollama,
        (false, false) => FallbackPicker::Off,
    }
}

pub fn load(store: &Store) -> Result<AppSettings, StoreError> {
    Ok(store
        .setting(SETTINGS_KEY)?
        .map(|text| AppSettings::from_json(&text))
        .unwrap_or_default())
}

pub fn save(store: &Store, settings: &AppSettings) -> Result<(), StoreError> {
    store.set_setting(SETTINGS_KEY, &settings.to_json())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_follow_the_cahier() {
        let s = AppSettings::default();
        assert_eq!(s.language, None, "the system's");
        assert_eq!(s.appearance, Appearance::Auto);
        assert_eq!(s.notch_appearance, NotchAppearance::Dark, "asked for");
        assert_eq!(s.signal_color, None);
        assert!(!s.follow_system_accent, "the charter's orange");
        assert_eq!(s.allow_button, AllowButtonStyle::Color);
        assert!(s.notch_open_on_hover);
        assert_eq!(s.notch_hover_delay_ms, 400);
        assert!(s.notch_close_after_answer);
        assert_eq!(s.notch_close_delay_ms, 1000);
        assert!(s.notch_sound);
        assert_eq!(s.notch_sound_name, "Tink");
        assert_eq!(s.notch_cards, 3);
        assert!(!s.raise_editor_for_prompts, "takes the focus: asked for");
        assert_eq!(s.global_shortcut, "⌃⌥Space");
        assert_eq!(s.editor, "cursor");
        assert!(
            s.editors.is_empty() && !s.setup_done,
            "the first setup chooses them"
        );
        assert_eq!(s.history_days, 30);
        assert!(!s.launch_at_login);
        assert!(!s.sidebar_hide_idle, "every workspace in the sidebar");
        assert!(!s.picker_apple);
        assert!(s.picker_jev);
        assert!(s.picker_haiku);
        assert!(!s.picker_ollama);
        assert_eq!(
            s.fallback_picker,
            FallbackPicker::Haiku,
            "mirrors the switches"
        );
        assert_eq!(s.ollama_model, "llama3.2:3b");
        assert!(!s.live_thumbnails, "V2: off until the user turns it on");
        assert!(!s.follow_up_messages, "V2: fragile, off by default");
        assert!(s.usage_from_claude_code, "the quotas, asked of Claude Code");
        assert!(s.show_codex_sessions, "read only: shown when found");
        assert!(
            s.auto_updated_tools.is_empty(),
            "changes the user's tools: asked for"
        );
        let chosen = json!({ "auto_updated_tools": ["codex", "nothing-known", "codex"] });
        let chosen = AppSettings::from_json(&chosen.to_string());
        assert_eq!(chosen.auto_updated_tools, ["codex"]);
        assert_eq!(
            s.session_account, None,
            "the subscription, unless asked for"
        );
        let chosen = json!({
            "session_account": "linear",
            "openrouter_models": [
                { "id": "x-ai/grok-4.7", "name": "Grok 4.7", "context": 1000000 },
                { "id": "x-ai/grok-4.7", "name": "Twice", "context": 1000000 },
                { "id": "--dangerous", "name": "No", "context": 1 },
            ],
        });
        let chosen = AppSettings::from_json(&chosen.to_string());
        assert_eq!(chosen.session_account, None, "its key runs no session");
        assert_eq!(chosen.openrouter_models.len(), 1);
        let without_model = json!({ "session_account": "openrouter" });
        let without_model = AppSettings::from_json(&without_model.to_string());
        assert_eq!(without_model.session_account, None, "nothing to start with");
        assert!(!s.suggest_replies, "sends Claude's lines out: asked for");
        assert!(!s.hosted_sessions, "Windows and Linux: still a trial there");
        assert_eq!(s.dictation_engine, dictation::Engine::Apple, "on the Mac");
        assert!(s.dictation_review, "runs once an Anthropic key is saved");
        assert!(
            s.check_for_updates,
            "only reads a notice; installing takes a click"
        );
        assert_eq!(s.signal_palette(false), palette::charter_palette(false));
    }

    #[test]
    fn the_currency_is_kept_and_an_unknown_one_is_the_system() {
        let read = |text: &str| AppSettings::from_json(text).currency;
        assert_eq!(read("{}"), None);
        assert_eq!(read(r#"{"currency": "eur"}"#).as_deref(), Some("EUR"));
        assert_eq!(read(r#"{"currency": "DOGE"}"#), None);
    }

    #[test]
    fn the_language_is_kept_and_an_unknown_one_is_the_system() {
        let store = Store::open_in_memory().unwrap();
        let english = AppSettings {
            language: Some(Language::En),
            ..AppSettings::default()
        };
        save(&store, &english).unwrap();
        assert_eq!(load(&store).unwrap().language, Some(Language::En));
        assert!(english.to_json().contains(r#""language":"en""#));
        let unknown = AppSettings::from_json(r#"{"language": "tlh", "notch_cards": 2}"#);
        assert_eq!(unknown.language, None);
        assert_eq!(unknown.notch_cards, 2, "the other fields are kept");
    }

    #[test]
    fn raising_the_editor_for_a_prompt_is_kept() {
        let before = AppSettings::from_json(r#"{"notch_cards": 2}"#);
        assert!(!before.raise_editor_for_prompts, "settings saved before it");
        let store = Store::open_in_memory().unwrap();
        let on = AppSettings {
            raise_editor_for_prompts: true,
            ..AppSettings::default()
        };
        save(&store, &on).unwrap();
        assert!(load(&store).unwrap().raise_editor_for_prompts);
    }

    #[test]
    fn looking_for_updates_is_kept() {
        let before = AppSettings::from_json(r#"{"show_in_dock": false}"#);
        assert!(before.check_for_updates, "settings saved before it look");
        let store = Store::open_in_memory().unwrap();
        let off = AppSettings {
            check_for_updates: false,
            ..AppSettings::default()
        };
        save(&store, &off).unwrap();
        assert!(!load(&store).unwrap().check_for_updates);
    }

    #[test]
    fn hiding_idle_workspaces_is_kept() {
        let before = AppSettings::from_json(r#"{"show_in_dock": false}"#);
        assert!(
            !before.sidebar_hide_idle,
            "settings saved before it show every workspace"
        );
        let store = Store::open_in_memory().unwrap();
        let on = AppSettings {
            sidebar_hide_idle: true,
            ..AppSettings::default()
        };
        save(&store, &on).unwrap();
        assert!(load(&store).unwrap().sidebar_hide_idle);
    }

    #[test]
    fn settings_written_before_v2_keep_the_new_ones_off() {
        let settings = AppSettings::from_json(r#"{"notch_cards": 2}"#);
        assert_eq!(settings.notch_cards, 2);
        assert!(!settings.live_thumbnails);
        assert!(!settings.follow_up_messages);
        assert!(!settings.suggest_replies);
        assert!(!settings.hosted_sessions);
        let on = AppSettings {
            live_thumbnails: true,
            follow_up_messages: true,
            suggest_replies: true,
            hosted_sessions: true,
            ..AppSettings::default()
        };
        assert_eq!(AppSettings::from_json(&on.to_json()), on);
    }

    #[test]
    fn round_trips_through_the_store() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(load(&store).unwrap(), AppSettings::default());
        let settings = AppSettings {
            appearance: Appearance::Dark,
            notch_appearance: NotchAppearance::App,
            signal_color: Some("#2F74C0".into()),
            allow_button: AllowButtonStyle::Ink,
            editor: "vscode".into(),
            editors: vec!["vscode".into(), "kiro".into(), "vscode".into()],
            picker_haiku: false,
            picker_ollama: true,
            notch_cards: 5,
            ..AppSettings::default()
        }
        .validated()
        .unwrap();
        assert_eq!(settings.signal_color.as_deref(), Some("#2f74c0"));
        save(&store, &settings).unwrap();
        assert_eq!(load(&store).unwrap(), settings);
        let stored: Value =
            serde_json::from_str(&store.setting(SETTINGS_KEY).unwrap().unwrap()).unwrap();
        assert_eq!(stored["editor"], "vscode");
        assert_eq!(stored["editors"], json!(["vscode", "kiro"]));
        assert_eq!(stored["fallback_picker"], "ollama");
        assert_eq!(stored["picker_haiku"], false);
        assert_eq!(stored["picker_jev"], true);
        assert_eq!(stored["allow_button"], "ink");
        assert_eq!(stored["notch_appearance"], "app");
    }

    #[test]
    fn settings_saved_before_the_switches_keep_the_users_choice() {
        let read = |fallback: &str| {
            AppSettings::from_json(
                &json!({"fallback_picker": fallback, "notch_cards": 2}).to_string(),
            )
        };
        let ollama = read("ollama");
        assert!(ollama.picker_ollama);
        assert!(
            !ollama.picker_haiku,
            "local only: nothing sent to Anthropic"
        );
        assert!(ollama.picker_jev, "Jev sends nothing without a key");
        assert!(!ollama.picker_apple);
        assert_eq!(ollama.notch_cards, 2);
        let haiku = read("haiku");
        assert!(haiku.picker_haiku && !haiku.picker_ollama);
        let none = read("none");
        assert_eq!(
            (
                none.picker_apple,
                none.picker_jev,
                none.picker_haiku,
                none.picker_ollama
            ),
            (false, true, true, false),
            "the old default: the new defaults"
        );
        assert_eq!(none.fallback_picker, FallbackPicker::Haiku);
        // Once the switches are saved, the old field no longer decides.
        let saved = AppSettings::from_json(
            &json!({"fallback_picker": "ollama", "picker_haiku": true, "picker_ollama": false})
                .to_string(),
        );
        assert!(saved.picker_haiku && !saved.picker_ollama);
        assert_eq!(saved.fallback_picker, FallbackPicker::Haiku);
    }

    #[test]
    fn an_interface_that_only_knows_the_old_field_still_works() {
        let previous = AppSettings::default();
        let mut from_old_ui = previous.clone();
        from_old_ui.fallback_picker = FallbackPicker::Ollama;
        let next = from_old_ui.with_legacy_picker(&previous);
        assert!(next.picker_ollama && !next.picker_haiku && next.picker_jev);
        assert_eq!(next.fallback_picker, FallbackPicker::Ollama);
        let mut off = next.clone();
        off.fallback_picker = FallbackPicker::Off;
        let off = off.with_legacy_picker(&next);
        assert!(!off.picker_ollama && !off.picker_haiku && off.picker_jev);
        // A new interface changes the switches and sends the old field back as it got it.
        let mut from_new_ui = previous.clone();
        from_new_ui.picker_haiku = false;
        let next = from_new_ui.with_legacy_picker(&previous);
        assert!(!next.picker_haiku);
        assert_eq!(next.fallback_picker, FallbackPicker::Off);
    }

    #[test]
    fn the_dictation_engine_is_kept() {
        let read = AppSettings::from_json(
            r#"{"dictation_engine": "wispr_flow", "dictation_review": false}"#,
        );
        assert_eq!(read.dictation_engine, dictation::Engine::WisprFlow);
        assert!(!read.dictation_review);
        let unknown = AppSettings::from_json(r#"{"dictation_engine": "superwhisper"}"#);
        assert_eq!(unknown.dictation_engine, dictation::Engine::Apple);
        let before = AppSettings::from_json(r#"{"notch_cards": 2}"#);
        assert_eq!(before.dictation_engine, dictation::Engine::Apple);
        assert!(before.dictation_review);
        let store = Store::open_in_memory().unwrap();
        let eleven = AppSettings {
            dictation_engine: dictation::Engine::ElevenLabs,
            ..AppSettings::default()
        };
        save(&store, &eleven).unwrap();
        assert_eq!(load(&store).unwrap(), eleven);
        let stored: Value =
            serde_json::from_str(&store.setting(SETTINGS_KEY).unwrap().unwrap()).unwrap();
        assert_eq!(stored["dictation_engine"], "elevenlabs");
    }

    #[test]
    fn a_bad_field_only_resets_itself() {
        let text = json!({
            "appearance": "sepia",
            "notch_cards": 1,
            "editor": 42,
            "history_days": "trente",
            "future_setting": true,
        })
        .to_string();
        let settings = AppSettings::from_json(&text);
        assert_eq!(settings.appearance, Appearance::Auto);
        assert_eq!(settings.notch_cards, 1);
        assert_eq!(settings.editor, "cursor");
        assert_eq!(settings.history_days, 30);
        assert_eq!(
            AppSettings::from_json("pas du json"),
            AppSettings::default()
        );
    }

    #[test]
    fn following_the_system_accent_is_kept() {
        let before = AppSettings::from_json(r##"{"signal_color": "#2f74c0"}"##);
        assert!(
            !before.follow_system_accent,
            "settings saved before it keep their swatch"
        );
        assert_eq!(before.signal_color.as_deref(), Some("#2f74c0"));
        let unreadable = AppSettings::from_json(r#"{"follow_system_accent": "oui"}"#);
        assert!(!unreadable.follow_system_accent);

        let store = Store::open_in_memory().unwrap();
        let follow = AppSettings {
            signal_color: Some("#2F74C0".into()),
            follow_system_accent: true,
            ..AppSettings::default()
        }
        .validated()
        .unwrap();
        save(&store, &follow).unwrap();
        let read = load(&store).unwrap();
        assert!(read.follow_system_accent);
        assert_eq!(
            read.signal_color.as_deref(),
            Some("#2f74c0"),
            "the swatch waits for its turn"
        );
        let stored: Value =
            serde_json::from_str(&store.setting(SETTINGS_KEY).unwrap().unwrap()).unwrap();
        assert_eq!(stored["follow_system_accent"], true);
    }

    #[test]
    fn the_palettes_follow_the_system_accent_when_asked() {
        let blue = Some("#007aff");
        let swatch = AppSettings {
            signal_color: Some("#3f9a5c".into()),
            ..AppSettings::default()
        };
        // Not following: the system's accent changes nothing.
        assert_eq!(
            swatch.signal_palette_with(blue, true),
            palette::signal_palette(Some("#3f9a5c"), true)
        );
        assert_eq!(
            swatch.accent_palette_with(blue, false),
            swatch.accent_palette(false)
        );
        let follow = AppSettings {
            follow_system_accent: true,
            ..swatch
        };
        for dark in [false, true] {
            assert_eq!(
                follow.signal_palette_with(blue, dark),
                palette::system_signal_palette(blue, dark)
            );
            assert_eq!(
                follow.accent_palette_with(blue, dark),
                palette::system_accent_palette(blue, dark)
            );
            // Graphite: the orange signal, a gray accent.
            let graphite = Some("#8e8e93");
            assert_eq!(
                follow.signal_palette_with(graphite, dark),
                palette::charter_palette(dark)
            );
            assert_eq!(follow.accent_palette_with(graphite, true).signal, "#8e8e93");
            // Nothing read from the system (yet): the charter's orange.
            assert_eq!(follow.signal_palette(dark), palette::charter_palette(dark));
        }
        assert_eq!(follow.signal_palette_with(blue, true).signal, "#007aff");
    }

    #[test]
    fn values_are_checked_and_kept_in_range() {
        let wrong = AppSettings {
            signal_color: Some("orange".into()),
            ..AppSettings::default()
        };
        assert!(wrong.validated().unwrap_err().contains("#rrggbb"));
        let settings = AppSettings {
            signal_color: Some("#E8772E".into()),
            notch_cards: 0,
            notch_hover_delay_ms: 60_000,
            notch_close_delay_ms: 0,
            history_days: 0,
            global_shortcut: "  ⌘⇧M ".into(),
            ollama_model: " ".into(),
            notch_sound_name: "Sosumi".into(),
            ..AppSettings::default()
        }
        .validated()
        .unwrap();
        assert_eq!(
            settings.notch_sound_name, "Tink",
            "an unknown sound: the default"
        );
        let glass = AppSettings {
            notch_sound_name: " glass".into(),
            ..AppSettings::default()
        }
        .sanitized();
        assert_eq!(glass.notch_sound_name, "Glass");
        assert_eq!(
            settings.signal_color, None,
            "the charter's orange is the default"
        );
        assert_eq!(settings.notch_cards, 1);
        assert_eq!(settings.notch_hover_delay_ms, MAX_HOVER_DELAY_MS);
        assert_eq!(settings.notch_close_delay_ms, 500);
        assert_eq!(settings.history_days, 1);
        assert_eq!(settings.global_shortcut, "⌘⇧M");
        assert_eq!(settings.ollama_model, DEFAULT_OLLAMA_MODEL);
    }
}
