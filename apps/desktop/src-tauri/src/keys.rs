//! « Réglages › Clés API » for the web interface: the keys the core keeps in the system's
//! keychain (Credential Manager on Windows, Secret Service on Linux), in its words. A key goes
//! from the interface to the core once, to be checked with its provider and saved; it never
//! comes back: the interface only learns whether one is saved.
//!
//! Linear has a key per Linear workspace: they are listed, added and removed by `linear.rs`.

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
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
}

/// A key in « Clés API ». Never the key itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiKeyView {
    pub kind: ApiKeyKind,
    /// « Linear », « Anthropic », « TypeSafe », « ElevenLabs », « Wispr Flow ».
    pub name: String,
    /// What it is for, and what leaves the machine with it.
    pub purpose: String,
    pub saved: bool,
    /// In the keychain, but the system refused to hand it over: « Réessayer » rather than a
    /// new key.
    pub locked: bool,
    /// « Enregistrée dans le trousseau. », « Aucune clé. », or the last failure with it.
    pub status: String,
    /// The provider's page where a key is created; `None` unless it is an https address.
    pub where_to_get: Option<String>,
    /// The button that opens it: « Créer une clé », « Demander l'accès » (Wispr Flow).
    pub get_key_label: String,
}

/// The desktop's kind of a core key; `None` for those that only pay for sessions, which this
/// interface does not offer yet.
pub(crate) fn kind(kind: ffi::ApiKeyKind) -> Option<ApiKeyKind> {
    Some(match kind {
        ffi::ApiKeyKind::Linear => ApiKeyKind::Linear,
        ffi::ApiKeyKind::Anthropic => ApiKeyKind::Anthropic,
        ffi::ApiKeyKind::TypeSafe => ApiKeyKind::TypeSafe,
        ffi::ApiKeyKind::ElevenLabs => ApiKeyKind::ElevenLabs,
        ffi::ApiKeyKind::WisprFlow => ApiKeyKind::WisprFlow,
        _ => return None,
    })
}

fn ffi_kind(kind: ApiKeyKind) -> ffi::ApiKeyKind {
    match kind {
        ApiKeyKind::Linear => ffi::ApiKeyKind::Linear,
        ApiKeyKind::Anthropic => ffi::ApiKeyKind::Anthropic,
        ApiKeyKind::TypeSafe => ffi::ApiKeyKind::TypeSafe,
        ApiKeyKind::ElevenLabs => ffi::ApiKeyKind::ElevenLabs,
        ApiKeyKind::WisprFlow => ffi::ApiKeyKind::WisprFlow,
    }
}

fn view(key: ffi::ApiKeyView) -> Option<ApiKeyView> {
    Some(ApiKeyView {
        kind: kind(key.kind)?,
        name: key.name,
        purpose: key.purpose,
        saved: key.saved,
        locked: key.locked,
        status: key.status,
        where_to_get: key
            .where_to_get
            .to_ascii_lowercase()
            .starts_with("https://")
            .then_some(key.where_to_get),
        get_key_label: key.get_key_label,
    })
}

/// « Clés API », in the core's order. No network; the core reads the keychain once, in the
/// background, then tells the interface (a new state).
#[tauri::command]
pub async fn api_keys(mirador: State<'_, Mirador>) -> CommandResult<Vec<ApiKeyView>> {
    off_main(&mirador, |core| {
        Ok(core.api_keys().into_iter().filter_map(view).collect())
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
        ] {
            assert_eq!(kind(ffi_kind(desktop)), Some(desktop));
        }
    }

    #[test]
    fn kinds_in_json_and_only_https_pages() {
        assert_eq!(
            serde_json::to_value([
                ApiKeyKind::Linear,
                ApiKeyKind::TypeSafe,
                ApiKeyKind::WisprFlow
            ])
            .unwrap(),
            serde_json::json!(["linear", "typesafe", "wisprflow"])
        );
        let https = view(core_key(
            ffi::ApiKeyKind::Anthropic,
            "https://platform.claude.com/settings/keys",
        ))
        .unwrap();
        assert_eq!(
            https.where_to_get.as_deref(),
            Some("https://platform.claude.com/settings/keys")
        );
        let other = view(core_key(ffi::ApiKeyKind::Anthropic, "file:///etc/passwd")).unwrap();
        assert_eq!(other.where_to_get, None);
    }
}
