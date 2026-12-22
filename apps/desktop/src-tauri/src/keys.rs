//! « Réglages › Clés API » for the web interface: the keys the core keeps in the system's
//! keychain (Credential Manager on Windows, Secret Service on Linux), in its words. A key goes
//! from the interface to the core once, to be checked with its provider and saved; it never
//! comes back: the interface only learns whether one is saved.
//!
//! Linear has a key per Linear workspace: they are listed, added and removed by `linear.rs`.
//!
//! Also what the keys open: OpenRouter's list of models, and the steps of « Choix du projet ».

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use crate::views::OpenRouterModel;
use mirador_ffi as ffi;
use serde::{Deserialize, Serialize};
use tauri::State;

/// A key the desktop app offers (`ffi::ApiKeyKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApiKeyKind {
    /// The Linear page: a personal key per Linear workspace.
    Linear,
    /// Claude Haiku: the project picker, « Réponse proposée », « Relecture par Haiku ».
    Anthropic,
    /// Jev: the project picker, « Réponse proposée ».
    TypeSafe,
    /// ElevenLabs Scribe, for the dictation.
    ElevenLabs,
    /// Wispr Flow, for the dictation.
    WisprFlow,
    /// This one and those below pay for sessions started in Mirador, nothing else.
    DeepSeek,
    Kimi,
    Meta,
    Zai,
    OpenRouter,
}

/// A key in « Clés API ». Never the key itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyView {
    pub kind: ApiKeyKind,
    /// « Linear », « Anthropic », « TypeSafe », « ElevenLabs », « Wispr Flow ».
    pub name: String,
    /// What it is for, in a few words: « La page Linear », « Dictée ».
    pub usage: String,
    pub saved: bool,
    /// In the keychain, but the system refused to hand it over: « Réessayer » rather than a
    /// new key.
    pub locked: bool,
    /// « Enregistrée dans le trousseau. », « Aucune clé. », or the last failure with it.
    pub status: String,
    /// No key, and nothing else to say: « Ajouter la clé » says it.
    pub is_absent: bool,
    /// The provider's page where a key is created; `None` unless it is an https address.
    pub where_to_get: Option<String>,
    /// The button that opens it: « Créer une clé », « Demander l'accès » (Wispr Flow).
    pub get_key_label: String,
    /// A session started in Mirador can be paid with it (« Compte par défaut », the models).
    pub runs_sessions: bool,
    /// Its account, for `SettingsView::session_account` and a launch.
    pub account: String,
}

pub(crate) fn kind(kind: ffi::ApiKeyKind) -> ApiKeyKind {
    match kind {
        ffi::ApiKeyKind::Linear => ApiKeyKind::Linear,
        ffi::ApiKeyKind::Anthropic => ApiKeyKind::Anthropic,
        ffi::ApiKeyKind::TypeSafe => ApiKeyKind::TypeSafe,
        ffi::ApiKeyKind::ElevenLabs => ApiKeyKind::ElevenLabs,
        ffi::ApiKeyKind::WisprFlow => ApiKeyKind::WisprFlow,
        ffi::ApiKeyKind::DeepSeek => ApiKeyKind::DeepSeek,
        ffi::ApiKeyKind::Kimi => ApiKeyKind::Kimi,
        ffi::ApiKeyKind::Meta => ApiKeyKind::Meta,
        ffi::ApiKeyKind::Zai => ApiKeyKind::Zai,
        ffi::ApiKeyKind::OpenRouter => ApiKeyKind::OpenRouter,
    }
}

fn ffi_kind(kind: ApiKeyKind) -> ffi::ApiKeyKind {
    match kind {
        ApiKeyKind::Linear => ffi::ApiKeyKind::Linear,
        ApiKeyKind::Anthropic => ffi::ApiKeyKind::Anthropic,
        ApiKeyKind::TypeSafe => ffi::ApiKeyKind::TypeSafe,
        ApiKeyKind::ElevenLabs => ffi::ApiKeyKind::ElevenLabs,
        ApiKeyKind::WisprFlow => ffi::ApiKeyKind::WisprFlow,
        ApiKeyKind::DeepSeek => ffi::ApiKeyKind::DeepSeek,
        ApiKeyKind::Kimi => ffi::ApiKeyKind::Kimi,
        ApiKeyKind::Meta => ffi::ApiKeyKind::Meta,
        ApiKeyKind::Zai => ffi::ApiKeyKind::Zai,
        ApiKeyKind::OpenRouter => ffi::ApiKeyKind::OpenRouter,
    }
}

fn view(key: ffi::ApiKeyView) -> ApiKeyView {
    ApiKeyView {
        kind: kind(key.kind),
        name: key.name,
        usage: key.usage,
        saved: key.saved,
        locked: key.locked,
        status: key.status,
        is_absent: key.is_absent,
        where_to_get: key
            .where_to_get
            .to_ascii_lowercase()
            .starts_with("https://")
            .then_some(key.where_to_get),
        get_key_label: key.get_key_label,
        runs_sessions: key.runs_sessions,
        account: key.account,
    }
}

/// « Clés API », in the core's order. No network; the core reads the keychain once, in the
/// background, then tells the interface (a new state).
#[tauri::command]
pub async fn api_keys(mirador: State<'_, Mirador>) -> CommandResult<Vec<ApiKeyView>> {
    off_main(&mirador, |core| {
        Ok(core.api_keys().into_iter().map(view).collect())
    })
    .await
}

/// « Enregistrer » : the core checks the key with its provider (nothing spent), then saves it
/// in the keychain. A refused key is not kept; the error is a sentence to show. Waits on the
/// network.
#[tauri::command]
pub async fn save_api_key(
    mirador: State<'_, Mirador>,
    kind: ApiKeyKind,
    key: String,
) -> CommandResult<()> {
    off_main(&mirador, move |core| core.save_api_key(ffi_kind(kind), key)).await
}

/// « Retirer » (after the interface's confirmation): out of the keychain.
#[tauri::command]
pub async fn remove_api_key(mirador: State<'_, Mirador>, kind: ApiKeyKind) -> CommandResult<()> {
    off_main(&mirador, move |core| core.remove_api_key(ffi_kind(kind))).await
}

/// « Réessayer » after the system refused the keychain: asks it again. True when the key could
/// be read. Waits on the keychain.
#[tauri::command]
pub async fn retry_api_key(mirador: State<'_, Mirador>, kind: ApiKeyKind) -> CommandResult<bool> {
    off_main(&mirador, move |core| Ok(core.retry_api_key(ffi_kind(kind)))).await
}

// MARK: OpenRouter

/// A line of OpenRouter's list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterChoice {
    pub model: OpenRouterModel,
    /// « OpenAI ».
    pub maker: String,
    /// « 2 $ / 10 $ » per million tokens, sent then produced; empty when unknown.
    pub price_label: String,
}

/// OpenRouter's public list, for « Ajouter un modèle ». Nothing about the user is sent. Waits on
/// the network.
#[tauri::command]
pub async fn openrouter_models(
    mirador: State<'_, Mirador>,
) -> CommandResult<Vec<OpenRouterChoice>> {
    off_main(&mirador, |core| {
        Ok(core
            .openrouter_models()?
            .into_iter()
            .map(|choice| OpenRouterChoice {
                model: choice.model.into(),
                maker: choice.maker,
                price_label: choice.price_label,
            })
            .collect())
    })
    .await
}

/// The most models of OpenRouter the settings keep.
#[tauri::command]
pub async fn openrouter_models_limit(mirador: State<'_, Mirador>) -> CommandResult<u32> {
    off_main(&mirador, |core| Ok(core.openrouter_models_limit())).await
}

// MARK: Choix du projet

/// A step of the cascade this platform runs (Apple's model is the Mac's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PickerStepKind {
    Keywords,
    Jev,
    Haiku,
    Ollama,
}

/// A step of « Choix du projet », in the core's words.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickerStepView {
    pub kind: PickerStepKind,
    pub name: String,
    pub enabled: bool,
    /// Can answer now: key saved, model present, last call worked.
    pub available: bool,
    /// What it sends where, or why it is unavailable.
    pub detail: String,
}

fn picker_step(step: ffi::PickerStepView) -> Option<PickerStepView> {
    let kind = match step.kind {
        ffi::PickerStepKind::Keywords => PickerStepKind::Keywords,
        ffi::PickerStepKind::Apple => return None,
        ffi::PickerStepKind::Jev => PickerStepKind::Jev,
        ffi::PickerStepKind::Haiku => PickerStepKind::Haiku,
        ffi::PickerStepKind::Ollama => PickerStepKind::Ollama,
    };
    Some(PickerStepView {
        kind,
        name: step.name,
        enabled: step.enabled,
        available: step.available,
        detail: step.detail,
    })
}

/// « Choix du projet », in the cascade's order. No network, no keychain.
#[tauri::command]
pub async fn picker_steps(mirador: State<'_, Mirador>) -> CommandResult<Vec<PickerStepView>> {
    off_main(&mirador, |core| {
        Ok(core
            .picker_steps()
            .into_iter()
            .filter_map(picker_step)
            .collect())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core_key(kind: ffi::ApiKeyKind, where_to_get: &str) -> ffi::ApiKeyView {
        ffi::ApiKeyView {
            kind,
            name: "Anthropic".into(),
            usage: "Choix du projet".into(),
            purpose: "Claude Haiku.".into(),
            saved: false,
            locked: false,
            status: "Aucune clé.".into(),
            is_absent: true,
            where_to_get: where_to_get.into(),
            get_key_label: "Créer une clé".into(),
            runs_sessions: false,
            account: "anthropic".into(),
        }
    }

    #[test]
    fn every_key_crosses_unchanged() {
        for desktop in [
            ApiKeyKind::Linear,
            ApiKeyKind::Anthropic,
            ApiKeyKind::TypeSafe,
            ApiKeyKind::ElevenLabs,
            ApiKeyKind::WisprFlow,
            ApiKeyKind::DeepSeek,
            ApiKeyKind::Kimi,
            ApiKeyKind::Meta,
            ApiKeyKind::Zai,
            ApiKeyKind::OpenRouter,
        ] {
            assert_eq!(kind(ffi_kind(desktop)), desktop);
        }
    }

    #[test]
    fn kinds_in_json_and_only_https_pages() {
        assert_eq!(
            serde_json::to_value([
                ApiKeyKind::Linear,
                ApiKeyKind::TypeSafe,
                ApiKeyKind::WisprFlow,
                ApiKeyKind::DeepSeek,
                ApiKeyKind::OpenRouter
            ])
            .unwrap(),
            serde_json::json!(["linear", "typesafe", "wisprflow", "deepseek", "openrouter"])
        );
        let https = view(core_key(
            ffi::ApiKeyKind::Anthropic,
            "https://platform.claude.com/settings/keys",
        ));
        assert_eq!(
            https.where_to_get.as_deref(),
            Some("https://platform.claude.com/settings/keys")
        );
        let other = view(core_key(ffi::ApiKeyKind::Anthropic, "file:///etc/passwd"));
        assert_eq!(other.where_to_get, None);
    }

    #[test]
    fn apple_s_model_is_the_mac_s_alone() {
        let step = |kind| ffi::PickerStepView {
            kind,
            name: "Jev (TypeSafe)".into(),
            enabled: true,
            available: true,
            detail: String::new(),
            is_problem: false,
        };
        assert!(picker_step(step(ffi::PickerStepKind::Apple)).is_none());
        let jev = picker_step(step(ffi::PickerStepKind::Jev)).unwrap();
        assert_eq!(jev.kind, PickerStepKind::Jev);
    }
}
