//! « Réglages › Dictée » for the web interface: the engines this app can offer, in the core's
//! words, and « Relecture par Haiku ». The choice itself is a setting (`SettingsView`'s
//! `dictation_engine` and `dictation_review`, saved by `update_settings`). Apple's engine is
//! left out: it is run by the Mac app, and this app has no Apple speech recognition (core
//! `dictation::Engine::offered`).

use crate::commands::{CommandResult, off_main};
use crate::desktop::Mirador;
use crate::keys::{self, ApiKeyKind};
use mirador_core::dictation::Engine;
use mirador_ffi as ffi;
use serde::Serialize;
use tauri::State;

/// This interface runs no engine of its own: only the cloud ones, called by the core.
const APPLE_SPEECH: bool = false;

/// An engine in « Dictée ».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationEngineView {
    pub engine: Engine,
    /// « ElevenLabs Scribe », « Wispr Flow ».
    pub name: String,
    /// What it is, what leaves the machine, and the key when it is missing.
    pub detail: String,
    /// Usable now: its key saved.
    pub available: bool,
    /// The key it needs, for « Enregistrer la clé ».
    pub key: Option<ApiKeyKind>,
}

/// « Dictée », in the core's words.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationSettingView {
    /// The engines this app offers, in Réglages order.
    pub engines: Vec<DictationEngineView>,
    /// The engine the dictation uses here: the one chosen when this app offers it; `None`
    /// before a cloud engine is chosen (none is chosen for the user).
    pub chosen: Option<Engine>,
    /// « Relecture par Haiku ».
    pub review_title: String,
    /// What it does, what is sent where, or which key is missing.
    pub review_detail: String,
    /// An Anthropic key is saved.
    pub review_available: bool,
    /// Superwhisper has no API: its own shortcut types into the field.
    pub superwhisper_note: String,
}

pub(crate) fn engine(view: ffi::DictationEngine) -> Engine {
    match view {
        ffi::DictationEngine::Apple => Engine::Apple,
        ffi::DictationEngine::ElevenLabs => Engine::ElevenLabs,
        ffi::DictationEngine::WisprFlow => Engine::WisprFlow,
    }
}

pub(crate) fn ffi_engine(engine: Engine) -> ffi::DictationEngine {
    match engine {
        Engine::Apple => ffi::DictationEngine::Apple,
        Engine::ElevenLabs => ffi::DictationEngine::ElevenLabs,
        Engine::WisprFlow => ffi::DictationEngine::WisprFlow,
    }
}

fn setting(view: ffi::DictationSettingView, chosen: Engine) -> DictationSettingView {
    DictationSettingView {
        engines: view
            .engines
            .into_iter()
            .filter(|choice| engine(choice.engine).offered(APPLE_SPEECH))
            .map(|choice| DictationEngineView {
                engine: engine(choice.engine),
                name: choice.name,
                detail: choice.detail,
                available: choice.available,
                key: choice.key.and_then(keys::kind),
            })
            .collect(),
        chosen: Engine::in_use(chosen, APPLE_SPEECH),
        review_title: view.review_title,
        review_detail: view.review_detail,
        review_available: view.review_available,
        superwhisper_note: view.superwhisper_note,
    }
}

/// « Dictée » : the engines this app offers (and which can run now), the review, the note on
/// Superwhisper. No network, no keychain.
#[tauri::command]
pub async fn dictation_setting(mirador: State<'_, Mirador>) -> CommandResult<DictationSettingView> {
    off_main(&mirador, |core| {
        let chosen = engine(core.settings()?.dictation_engine);
        Ok(setting(core.dictation_setting(), chosen))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core_setting() -> ffi::DictationSettingView {
        let choice = |engine, name: &str, key| ffi::DictationEngineView {
            engine,
            name: name.into(),
            summary: String::new(),
            detail: format!("{name}."),
            available: false,
            key,
        };
        ffi::DictationSettingView {
            engines: vec![
                choice(ffi::DictationEngine::Apple, "Apple sur le Mac", None),
                choice(
                    ffi::DictationEngine::ElevenLabs,
                    "ElevenLabs Scribe",
                    Some(ffi::ApiKeyKind::ElevenLabs),
                ),
                choice(
                    ffi::DictationEngine::WisprFlow,
                    "Wispr Flow",
                    Some(ffi::ApiKeyKind::WisprFlow),
                ),
            ],
            review_title: "Relecture par Haiku".into(),
            review_detail: "Claude Haiku corrige le texte.".into(),
            review_available: false,
            review_active: false,
            superwhisper_note: "Superwhisper n'a pas d'API.".into(),
            max_seconds: 300,
        }
    }

    #[test]
    fn engines_cross_unchanged() {
        for core in Engine::ALL {
            assert_eq!(engine(ffi_engine(core)), core);
        }
    }

    #[test]
    fn only_the_cloud_engines_and_never_one_chosen_for_the_user() {
        let view = setting(core_setting(), Engine::Apple);
        let names: Vec<_> = view.engines.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["ElevenLabs Scribe", "Wispr Flow"]);
        assert_eq!(view.engines[0].key, Some(ApiKeyKind::ElevenLabs));
        assert_eq!(view.chosen, None, "Apple's default does not run here");
        let wispr = setting(core_setting(), Engine::WisprFlow);
        assert_eq!(wispr.chosen, Some(Engine::WisprFlow));
        let json = serde_json::to_value(&wispr).unwrap();
        assert_eq!(json["chosen"], "wispr_flow");
        assert_eq!(json["engines"][1]["key"], "wisprflow");
        assert_eq!(json["reviewTitle"], "Relecture par Haiku");
    }
}
