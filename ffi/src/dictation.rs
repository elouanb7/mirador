//! « Dictée » as Swift and the Windows and Linux app see it: the cloud engines' transcription
//! of a recording, « Relecture par Haiku », and Réglages › Dictée in words. The work is in
//! `mirador_core::dictation`; this file only crosses the bridge.
//!
//! The interface records (16 kHz, 16-bit mono samples, see `dictation_sample_rate`) and runs
//! the system's own engine when it has one (Apple's on the Mac). Nothing here sends a message:
//! the text goes into the composer, the user sends it with ↩.

use super::keys::ApiKeyKind;
use super::{CoreError, MiradorCore, failed};
use mirador_core::dictation::{self, Dictation, audio};
use mirador_core::http::UreqClient;
use std::sync::{Arc, OnceLock};

/// One per process, like the core it serves.
static DICTATION: OnceLock<Arc<Dictation>> = OnceLock::new();

/// Who turns the voice into text (Réglages › Dictée).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum DictationEngine {
    /// Apple's speech recognition, on the Mac, run by the app.
    Apple,
    ElevenLabs,
    WisprFlow,
}

/// An engine in Réglages › Dictée.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DictationEngineView {
    pub engine: DictationEngine,
    /// « Apple sur le Mac », « ElevenLabs Scribe », « Wispr Flow ».
    pub name: String,
    /// Where the voice goes: « Gratuit, rien ne quitte le Mac ».
    pub summary: String,
    /// What it is, what leaves the machine, and the key when it is missing.
    pub detail: String,
    /// Usable now (a cloud engine: its key saved).
    pub available: bool,
    /// The key it needs, for « Enregistrer la clé ».
    pub key: Option<ApiKeyKind>,
}

/// Réglages › Dictée, in the core's words.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DictationSettingView {
    pub engines: Vec<DictationEngineView>,
    /// « Relecture par Haiku ».
    pub review_title: String,
    /// What it does, what is sent where, or which key is missing.
    pub review_detail: String,
    /// An Anthropic key is saved.
    pub review_available: bool,
    /// The review runs after each dictation (switched on, with a key).
    pub review_active: bool,
    /// Superwhisper has no API: its own shortcut types into the field.
    pub superwhisper_note: String,
    /// The interfaces stop recording after this long.
    pub max_seconds: u32,
}

/// What « Relecture par Haiku » gave: the corrected text, or the raw one.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DictationReviewView {
    pub text: String,
    /// Haiku answered and its text was kept (it may equal the raw one).
    pub reviewed: bool,
}

#[uniffi::export]
impl MiradorCore {
    /// Réglages › Dictée: the engines (and which can run now), the review, the note on
    /// Superwhisper. No network, no keychain.
    pub fn dictation_setting(&self) -> DictationSettingView {
        let settings = self.handle.app_settings().unwrap_or_default();
        let setting = self.dictation().setting(&settings);
        DictationSettingView {
            engines: setting
                .engines
                .into_iter()
                .map(|choice| DictationEngineView {
                    engine: engine_view(choice.engine),
                    name: choice.name,
                    summary: choice.summary,
                    detail: choice.detail,
                    available: choice.available,
                    key: choice.provider.map(super::keys::kind),
                })
                .collect(),
            review_title: setting.review_title,
            review_detail: setting.review_detail,
            review_available: setting.review_available,
            review_active: setting.review_active,
            superwhisper_note: setting.superwhisper_note,
            max_seconds: audio::MAX_SECONDS,
        }
    }

    /// The samples per second `transcribe_dictation` takes (16 000).
    pub fn dictation_sample_rate(&self) -> u32 {
        audio::SAMPLE_RATE
    }

    /// The text of a recording by the cloud engine chosen in Réglages › Dictée. `audio`:
    /// 16-bit signed samples, little-endian, one channel, at `dictation_sample_rate`;
    /// `language`: the system's (« fr_FR »), French when unreadable. An error when Apple's
    /// engine is chosen (the app runs it), when the key is missing or refused, or when the
    /// engine fails; its message is a sentence to show. Waits on the network (45 s at most):
    /// call it off the main thread.
    pub fn transcribe_dictation(
        &self,
        audio: Vec<u8>,
        language: String,
    ) -> Result<String, CoreError> {
        let settings = self.handle.app_settings().map_err(failed)?;
        let result = self
            .dictation()
            .transcribe(settings.dictation_engine, &audio, &language);
        if matches!(result, Err(dictation::DictationError::KeyRefused(_))) {
            // « Clés API » shows the refusal.
            self.handle.notify_change();
        }
        result.map_err(|error| failed(error.message()))
    }

    /// « Relecture par Haiku » on a dictated text, when it is switched on and an Anthropic key
    /// is saved; the raw text otherwise or on any failure. Waits on the network (15 s at
    /// most): call it off the main thread.
    pub fn review_dictation(&self, text: String) -> DictationReviewView {
        let enabled = self
            .handle
            .app_settings()
            .map(|s| s.dictation_review)
            .unwrap_or(false);
        let reviewed = self.dictation().review(&text, enabled);
        DictationReviewView {
            text: reviewed.text,
            reviewed: reviewed.reviewed,
        }
    }
}

impl MiradorCore {
    fn dictation(&self) -> Arc<Dictation> {
        DICTATION
            .get_or_init(|| {
                Arc::new(Dictation::new(
                    Arc::new(UreqClient::default()),
                    self.api_key_service(),
                ))
            })
            .clone()
    }
}

pub(crate) fn engine_view(engine: dictation::Engine) -> DictationEngine {
    match engine {
        dictation::Engine::Apple => DictationEngine::Apple,
        dictation::Engine::ElevenLabs => DictationEngine::ElevenLabs,
        dictation::Engine::WisprFlow => DictationEngine::WisprFlow,
    }
}

pub(crate) fn engine(view: DictationEngine) -> dictation::Engine {
    match view {
        DictationEngine::Apple => dictation::Engine::Apple,
        DictationEngine::ElevenLabs => dictation::Engine::ElevenLabs,
        DictationEngine::WisprFlow => dictation::Engine::WisprFlow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_cross_the_bridge_unchanged() {
        for core in dictation::Engine::ALL {
            assert_eq!(engine(engine_view(core)), core);
        }
    }
}
