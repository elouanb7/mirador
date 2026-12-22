//! « Dictée » : the microphone of the chat's composer. The interface records the user's voice;
//! the text goes into the composer, and only there: dictation never sends anything, the user
//! sends with ↩ as for any message.
//!
//! - Engines ([`Engine`], Réglages › Dictée): Apple's speech recognition on the Mac, run by the
//!   app itself (on the device, free, nothing leaves the Mac); or a cloud engine with its key
//!   (« Clés API »): ElevenLabs Scribe ([`elevenlabs`]) or Wispr Flow ([`wispr`]). The cloud
//!   engines get the recording from the interface ([`audio`]: 16 kHz, 16-bit mono samples)
//!   and are called here, the same for every system.
//! - « Relecture par Haiku » ([`review`]): once the dictation is over, Claude Haiku corrects
//!   the transcript, with an Anthropic key. Any failure keeps the raw text.
//!
//! Superwhisper has no public API: its own shortcut types into Mirador's field like into any
//! other app, and Réglages says so ([`SUPERWHISPER_NOTE`]).

pub mod audio;
pub mod elevenlabs;
pub mod review;
pub mod splice;
pub mod wispr;

use crate::api_keys::{ApiKeys, KeyState, Provider};
use crate::http::{HttpClient, HttpError};
use crate::picker::haiku;
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Who turns the voice into text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Engine {
    /// Apple's speech recognition (`SpeechAnalyzer`), on the Mac, run by the app.
    #[default]
    #[serde(rename = "apple")]
    Apple,
    /// ElevenLabs Scribe, with an ElevenLabs key.
    #[serde(rename = "elevenlabs")]
    ElevenLabs,
    /// Wispr Flow, with a key Wispr hands out.
    #[serde(rename = "wispr_flow")]
    WisprFlow,
}

impl Engine {
    /// In Réglages order.
    pub const ALL: [Engine; 3] = [Engine::Apple, Engine::ElevenLabs, Engine::WisprFlow];

    pub fn name(self) -> &'static str {
        match self {
            Engine::Apple => tr!("Apple sur le Mac"),
            Engine::ElevenLabs => "ElevenLabs Scribe",
            Engine::WisprFlow => "Wispr Flow",
        }
    }

    /// The key a cloud engine needs; `None` for Apple's.
    pub fn provider(self) -> Option<Provider> {
        match self {
            Engine::Apple => None,
            Engine::ElevenLabs => Some(Provider::ElevenLabs),
            Engine::WisprFlow => Some(Provider::WisprFlow),
        }
    }

    /// Where the voice goes, in a few words.
    pub fn summary(self) -> &'static str {
        match self {
            Engine::Apple => tr!("Gratuit, rien ne quitte le Mac"),
            Engine::ElevenLabs => tr!("En ligne, l'audio part chez ElevenLabs"),
            Engine::WisprFlow => tr!("En ligne, l'audio part chez Wispr"),
        }
    }

    /// What it is, and what leaves the machine.
    pub fn about(self) -> &'static str {
        match self {
            Engine::Apple => {
                tr!(
                    "La reconnaissance vocale de macOS, sur l'appareil : gratuite, sans clé, rien ne quitte le Mac. Le texte s'écrit pendant la dictée."
                )
            }
            Engine::ElevenLabs => {
                tr!(
                    "En ligne, le meilleur sur le français mêlé d'anglais. L'audio de chaque dictée part chez ElevenLabs ; le texte arrive à la fin."
                )
            }
            Engine::WisprFlow => {
                tr!(
                    "En ligne. L'audio de chaque dictée part chez Wispr ; le texte arrive à la fin. Clé fournie par Wispr sur demande (accès entreprise)."
                )
            }
        }
    }

    /// Whether an interface can offer it. Apple's engine is run by the interface itself, and
    /// only the Mac app has Apple's speech recognition; the cloud engines are called by the
    /// core, for every interface. `apple_speech`: the interface runs Apple's engine (false on
    /// Windows and Linux).
    pub fn offered(self, apple_speech: bool) -> bool {
        apple_speech || self.provider().is_some()
    }

    /// The engine a dictation uses: `chosen` (Réglages › Dictée) when the interface offers it.
    /// `None` on Windows and Linux until a cloud engine is chosen: Apple's, the default, does
    /// not run there, and no cloud engine takes its place unasked (the audio would leave the
    /// machine).
    pub fn in_use(chosen: Engine, apple_speech: bool) -> Option<Engine> {
        chosen.offered(apple_speech).then_some(chosen)
    }
}

/// The note under the engines: Superwhisper needs nothing from Mirador (translated where shown:
/// [`crate::i18n::translate`]).
pub const SUPERWHISPER_NOTE: &str = tr_key!(
    "Superwhisper n'a pas d'API : son propre raccourci écrit directement dans le champ de Mirador."
);

/// The user's language, as the cloud engines take it (ISO 639-1): the system's (« fr_FR »,
/// « en-US », « fr »), English when it cannot be read.
pub fn language_code(system: &str) -> String {
    let primary = system
        .split(['-', '_', '.', '@'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if (2..=3).contains(&primary.len()) && primary.bytes().all(|b| b.is_ascii_lowercase()) {
        primary
    } else {
        "en".to_string()
    }
}

/// Why a recording gave no text. [`DictationError::message`] says it in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictationError {
    /// Apple's engine runs in the app, not here.
    LocalEngine,
    MissingKey(Provider),
    /// 401 or 403.
    KeyRefused(Provider),
    /// A restricted key without the speech-to-text permission (ElevenLabs).
    MissingPermission(Provider),
    QuotaExceeded(Provider),
    TooShort,
    TooLong,
    /// Not whole 16-bit samples.
    BadAudio,
    /// The engine heard no words.
    Nothing,
    Timeout(Provider),
    Unreachable(Provider),
    /// 429, 503, 529.
    Busy(Provider),
    /// Any other status.
    Failed(Provider, u16),
    Unreadable(Provider),
}

impl DictationError {
    /// An error status of a provider.
    pub fn from_status(provider: Provider, status: u16) -> Self {
        match status {
            401 | 403 => DictationError::KeyRefused(provider),
            408 | 504 => DictationError::Timeout(provider),
            429 | 503 | 529 => DictationError::Busy(provider),
            _ => DictationError::Failed(provider, status),
        }
    }

    pub fn from_http(provider: Provider, error: &HttpError) -> Self {
        match error {
            HttpError::Timeout => DictationError::Timeout(provider),
            HttpError::Network(_) => DictationError::Unreachable(provider),
        }
    }

    /// One sentence for under the composer.
    pub fn message(&self) -> String {
        match *self {
            DictationError::LocalEngine => {
                tr!("La dictée d'Apple se fait dans l'app, pas dans le cœur.").into()
            }
            DictationError::MissingKey(p) => tr!(
                "Dictée avec {0} : clé à enregistrer dans Réglages › Clés API.",
                p.name()
            ),
            DictationError::KeyRefused(p) => tr!(
                "Clé refusée par {0} : à vérifier dans Réglages › Clés API.",
                p.name()
            ),
            DictationError::MissingPermission(p) => tr!(
                "La clé {0} n'a pas l'accès à la transcription (Speech to Text).",
                p.name()
            ),
            DictationError::QuotaExceeded(p) => tr!("Crédit {0} épuisé.", p.name()),
            DictationError::TooShort => tr!("Enregistrement trop court.").into(),
            DictationError::TooLong => tr!("Enregistrement trop long : 5 minutes au plus.").into(),
            DictationError::BadAudio => tr!("Enregistrement illisible.").into(),
            DictationError::Nothing => tr!("Aucune parole reconnue.").into(),
            DictationError::Timeout(p) => tr!("{0} n'a pas répondu à temps.", p.name()),
            DictationError::Unreachable(p) => tr!("{0} injoignable.", p.name()),
            DictationError::Busy(p) => tr!("{0} est saturé pour l'instant.", p.name()),
            DictationError::Failed(p, status) => {
                tr!(
                    "{0} a refusé l'enregistrement (erreur {1}).",
                    p.name(),
                    status
                )
            }
            DictationError::Unreadable(p) => tr!("Réponse de {0} illisible.", p.name()),
        }
    }
}

/// The transcript as the composer takes it: one paragraph per line the engine gave, spaces
/// tidied. Empty: [`DictationError::Nothing`].
pub fn clean(text: &str) -> Result<String, DictationError> {
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return Err(DictationError::Nothing);
    }
    Ok(lines.join("\n"))
}

/// What « Relecture par Haiku » gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewed {
    /// The corrected text, or the raw one.
    pub text: String,
    /// Haiku answered and its text was kept (it may equal the raw one).
    pub reviewed: bool,
}

/// One engine in Réglages › Dictée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineChoice {
    pub engine: Engine,
    pub name: String,
    /// Where the voice goes, in a few words.
    pub summary: String,
    /// What it is, what leaves the machine, and the key when it is missing.
    pub detail: String,
    /// Usable now: Apple's always (the app knows whether this Mac runs it), a cloud engine
    /// with its key saved.
    pub available: bool,
    /// The key it needs.
    pub provider: Option<Provider>,
}

/// Réglages › Dictée, in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictationSetting {
    pub engines: Vec<EngineChoice>,
    pub review_title: String,
    pub review_detail: String,
    /// An Anthropic key is saved.
    pub review_available: bool,
    /// The review runs after each dictation: switched on, with a key.
    pub review_active: bool,
    pub superwhisper_note: String,
}

/// The cloud engines and the review, with their keys.
pub struct Dictation {
    http: Arc<dyn HttpClient>,
    keys: Arc<ApiKeys>,
}

impl Dictation {
    pub fn new(http: Arc<dyn HttpClient>, keys: Arc<ApiKeys>) -> Self {
        Self { http, keys }
    }

    /// The text of a recording (`pcm16`, see [`audio`]) by a cloud engine, in `language` (the
    /// system's, see [`language_code`]). Blocks on the keychain and the network (45 s at
    /// most): never on the interface's thread.
    pub fn transcribe(
        &self,
        engine: Engine,
        pcm16: &[u8],
        language: &str,
    ) -> Result<String, DictationError> {
        let provider = engine.provider().ok_or(DictationError::LocalEngine)?;
        audio::check(pcm16)?;
        let key = self
            .keys
            .key(provider)
            .ok()
            .flatten()
            .ok_or(DictationError::MissingKey(provider))?;
        let wav = audio::wav(pcm16);
        let language = language_code(language);
        let request = match engine {
            Engine::ElevenLabs => {
                elevenlabs::request(&wav, &language, &key, &elevenlabs::boundary())
            }
            Engine::WisprFlow => wispr::request(&wav, &language, &key),
            Engine::Apple => return Err(DictationError::LocalEngine),
        };
        let reply = self.http.send(&request).map_err(|error| {
            eprintln!("mirador: dictation: {}: {error:?}", provider.name());
            DictationError::from_http(provider, &error)
        })?;
        let text = match engine {
            Engine::ElevenLabs => elevenlabs::parse(&reply),
            _ => wispr::parse(&reply),
        };
        match &text {
            Err(DictationError::KeyRefused(_)) => {
                self.keys.report(
                    provider,
                    Some(crate::api_keys::KeyError::RefusedForDictation),
                );
            }
            Err(error) => eprintln!(
                "mirador: dictation: {}: status {}: {error:?}",
                provider.name(),
                reply.status
            ),
            Ok(_) => {
                self.keys.report(provider, None);
            }
        }
        clean(&text?)
    }

    /// « Relecture par Haiku » on `raw`, when `enabled` and an Anthropic key is saved; the raw
    /// text on any failure (no key, timeout, refusal, a reply that strays from it). Blocks on
    /// the keychain and the network (15 s at most): never on the interface's thread.
    pub fn review(&self, raw: &str, enabled: bool) -> Reviewed {
        let unchanged = || Reviewed {
            text: raw.to_string(),
            reviewed: false,
        };
        let trimmed = raw.trim();
        if !enabled || trimmed.is_empty() || trimmed.chars().count() > review::MAX_CHARS {
            return unchanged();
        }
        let Some(key) = self.keys.key(Provider::Anthropic).ok().flatten() else {
            return unchanged();
        };
        let reviewed = haiku::post_api(
            self.http.as_ref(),
            &key,
            review::request(trimmed),
            review::timeout(trimmed),
        )
        .and_then(|reply| review::parse(&reply));
        match reviewed {
            Ok(text) if review::plausible(trimmed, &text) => Reviewed {
                text,
                reviewed: true,
            },
            Ok(_) => {
                eprintln!("mirador: dictation: review strayed from the transcript, not kept");
                unchanged()
            }
            Err(error) => {
                eprintln!("mirador: dictation: review: {error:?}");
                unchanged()
            }
        }
    }

    /// Réglages › Dictée: the engines, the review, the note on Superwhisper. No network, no
    /// keychain.
    pub fn setting(&self, settings: &AppSettings) -> DictationSetting {
        let engines = Engine::ALL
            .into_iter()
            .map(|engine| {
                let state = engine.provider().map(|p| self.keys.state(p));
                let available = state.is_none_or(|s| s == KeyState::Present);
                let mut detail = engine.about().to_string();
                match (engine.provider(), state) {
                    (Some(_), Some(KeyState::Unknown)) => {
                        detail.push(' ');
                        detail.push_str(tr!("Lecture du trousseau…"));
                    }
                    (Some(p), Some(KeyState::Absent)) => {
                        detail.push(' ');
                        detail.push_str(&tr!("Clé {0} à enregistrer dans Clés API.", p.name()));
                    }
                    _ => {}
                }
                EngineChoice {
                    engine,
                    name: engine.name().to_string(),
                    summary: engine.summary().to_string(),
                    detail,
                    available,
                    provider: engine.provider(),
                }
            })
            .collect();
        let anthropic = self.keys.state(Provider::Anthropic);
        let gist = tr!(
            "À la fin de la dictée, Claude Haiku corrige le texte : termes techniques et anglais, ponctuation, erreurs évidentes, sans reformuler ni rien ajouter. Annuler revient au texte brut."
        );
        let review_detail = match anthropic {
            KeyState::Present => format!(
                "{gist} {}",
                tr!("Le texte dicté part chez Anthropic ; en cas d'erreur, le texte brut reste.")
            ),
            KeyState::Unknown => format!("{gist} {}", tr!("Lecture du trousseau…")),
            KeyState::Absent => format!(
                "{gist} {}",
                tr!("Clé Anthropic à enregistrer dans Clés API. Sans clé, rien n'est envoyé.")
            ),
        };
        DictationSetting {
            engines,
            review_title: crate::i18n::translate(review::TITLE),
            review_detail,
            review_available: anthropic == KeyState::Present,
            review_active: settings.dictation_review && anthropic == KeyState::Present,
            superwhisper_note: crate::i18n::translate(SUPERWHISPER_NOTE),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::testing::FakeHttp;
    use crate::secrets::{MemorySecret, SecretStore};
    use serde_json::json;

    fn dictation(http: Arc<FakeHttp>, saved: &[(Provider, &str)]) -> (Dictation, Arc<ApiKeys>) {
        let stores = [
            Provider::Anthropic,
            Provider::ElevenLabs,
            Provider::WisprFlow,
        ]
        .into_iter()
        .map(|p| {
            let store = match saved.iter().find(|(q, _)| *q == p) {
                Some((_, key)) => MemorySecret::with(key),
                None => MemorySecret::default(),
            };
            (p, Arc::new(store) as Arc<dyn SecretStore>)
        })
        .collect();
        let keys = Arc::new(ApiKeys::new(http.clone(), stores));
        (Dictation::new(http, keys.clone()), keys)
    }

    fn haiku_reply(text: &str) -> serde_json::Value {
        json!({
            "type": "message",
            "content": [{"type": "text", "text": json!({"text": text}).to_string()}],
            "stop_reason": "end_turn",
        })
    }

    #[test]
    fn engines_in_words() {
        assert_eq!(Engine::default(), Engine::Apple);
        assert_eq!(
            Engine::ALL.map(Engine::name),
            ["Apple sur le Mac", "ElevenLabs Scribe", "Wispr Flow"]
        );
        assert_eq!(Engine::Apple.provider(), None);
        assert_eq!(
            serde_json::to_value(Engine::ALL).unwrap(),
            json!(["apple", "elevenlabs", "wispr_flow"])
        );
        assert!(Engine::WisprFlow.about().contains("sur demande"));
        assert!(SUPERWHISPER_NOTE.contains("raccourci"));
    }

    #[test]
    fn without_apple_speech_only_the_cloud_engines_are_offered() {
        let offered = |apple_speech| {
            Engine::ALL
                .into_iter()
                .filter(|engine| engine.offered(apple_speech))
                .collect::<Vec<_>>()
        };
        assert_eq!(offered(true), Engine::ALL);
        assert_eq!(offered(false), [Engine::ElevenLabs, Engine::WisprFlow]);
        assert_eq!(Engine::in_use(Engine::Apple, true), Some(Engine::Apple));
        assert_eq!(
            Engine::in_use(Engine::Apple, false),
            None,
            "no cloud engine in its place"
        );
        assert_eq!(
            Engine::in_use(Engine::WisprFlow, false),
            Some(Engine::WisprFlow)
        );
        assert_eq!(
            Engine::in_use(Engine::ElevenLabs, true),
            Some(Engine::ElevenLabs)
        );
    }

    #[test]
    fn the_language_follows_the_system_french_otherwise() {
        assert_eq!(language_code("fr_FR"), "fr");
        assert_eq!(language_code("en-US"), "en");
        assert_eq!(language_code("de"), "de");
        assert_eq!(language_code("zh-Hans-CN"), "zh");
        assert_eq!(language_code(""), "en");
        assert_eq!(language_code("C.UTF-8"), "en");
    }

    #[test]
    fn the_transcript_is_tidied() {
        assert_eq!(
            clean("  Lance   cargo test.\n\n Puis  relis. "),
            Ok("Lance cargo test.\nPuis relis.".into())
        );
        assert_eq!(clean("  \n "), Err(DictationError::Nothing));
    }

    #[test]
    fn a_cloud_engine_gets_the_recording_with_its_key() {
        let http = Arc::new(FakeHttp::default());
        let (dictation, keys) = dictation(http.clone(), &[(Provider::ElevenLabs, "el-1")]);
        let audio = audio::silence(1.0);
        http.reply(
            "api.elevenlabs.io/v1/speech-to-text",
            200,
            json!({"language_code": "fra", "text": " Lance  cargo test. ", "words": []}),
        );
        assert_eq!(
            dictation.transcribe(Engine::ElevenLabs, &audio, "fr_FR"),
            Ok("Lance cargo test.".into())
        );
        let sent = http.sent();
        assert_eq!(sent[0].header_value("xi-api-key"), Some("el-1"));
        let form = String::from_utf8_lossy(&sent[0].raw_body.as_ref().unwrap().bytes).to_string();
        assert!(form.contains("name=\"language_code\"\r\n\r\nfr\r\n"));

        // No Wispr key: nothing sent.
        assert_eq!(
            dictation.transcribe(Engine::WisprFlow, &audio, "fr"),
            Err(DictationError::MissingKey(Provider::WisprFlow))
        );
        assert_eq!(http.sent().len(), 1);
        assert_eq!(
            dictation.transcribe(Engine::Apple, &audio, "fr"),
            Err(DictationError::LocalEngine)
        );
        assert_eq!(
            dictation.transcribe(Engine::ElevenLabs, &audio::silence(0.1), "fr"),
            Err(DictationError::TooShort)
        );

        // A refused key shows in Clés API.
        http.reply(
            "elevenlabs",
            401,
            json!({"detail": {"status": "invalid_api_key"}}),
        );
        assert_eq!(
            dictation.transcribe(Engine::ElevenLabs, &audio, "fr"),
            Err(DictationError::KeyRefused(Provider::ElevenLabs))
        );
        assert!(
            keys.view(Provider::ElevenLabs)
                .status
                .starts_with("Clé refusée par ElevenLabs")
        );
        http.fail("elevenlabs", HttpError::Timeout);
        assert_eq!(
            dictation.transcribe(Engine::ElevenLabs, &audio, "fr"),
            Err(DictationError::Timeout(Provider::ElevenLabs))
        );
        http.reply("elevenlabs", 200, json!({"text": "  "}));
        assert_eq!(
            dictation.transcribe(Engine::ElevenLabs, &audio, "fr"),
            Err(DictationError::Nothing)
        );
    }

    #[test]
    fn wispr_gets_the_recording_in_json() {
        let http = Arc::new(FakeHttp::default());
        let (dictation, _) = dictation(http.clone(), &[(Provider::WisprFlow, "fl-1")]);
        http.reply(
            "wisprflow.ai",
            200,
            json!({"text": "Bonjour.", "detected_language": "fr"}),
        );
        assert_eq!(
            dictation.transcribe(Engine::WisprFlow, &audio::silence(0.5), "en-GB"),
            Ok("Bonjour.".into())
        );
        let sent = &http.sent()[0];
        assert_eq!(sent.header_value("authorization"), Some("Bearer fl-1"));
        assert_eq!(sent.body.as_ref().unwrap()["language"], json!(["en"]));
    }

    #[test]
    fn the_review_corrects_or_keeps_the_raw_text() {
        let http = Arc::new(FakeHttp::default());
        let raw = "la fonction par setting dans le cœur russe plante";
        let (without_key, _) = dictation(http.clone(), &[]);
        assert_eq!(
            without_key.review(raw, true),
            Reviewed {
                text: raw.into(),
                reviewed: false
            }
        );
        assert!(http.sent().is_empty(), "no key, nothing sent");

        let (dictation, _) = dictation(http.clone(), &[(Provider::Anthropic, "sk-ant-1")]);
        assert!(!dictation.review(raw, false).reviewed, "switched off");
        assert!(http.sent().is_empty());

        http.reply(
            "/v1/messages",
            200,
            haiku_reply("La fonction parse_settings dans le cœur Rust plante."),
        );
        assert_eq!(
            dictation.review(raw, true),
            Reviewed {
                text: "La fonction parse_settings dans le cœur Rust plante.".into(),
                reviewed: true
            }
        );
        assert_eq!(http.sent()[0].header_value("x-api-key"), Some("sk-ant-1"));

        // An answer instead of a correction, a timeout, an overload: the raw text.
        http.reply(
            "/v1/messages",
            200,
            haiku_reply("Il faut d'abord vérifier que le fichier de réglages existe, puis renvoyer une erreur claire à l'appelant."),
        );
        assert_eq!(dictation.review(raw, true).text, raw);
        http.fail("/v1/messages", HttpError::Timeout);
        assert!(!dictation.review(raw, true).reviewed);
        http.reply("/v1/messages", 529, json!({"type": "error"}));
        assert_eq!(dictation.review(raw, true).text, raw);
        let long = "mot ".repeat(2000);
        let before = http.sent().len();
        assert!(
            !dictation.review(&long, true).reviewed,
            "too long to wait for"
        );
        assert_eq!(http.sent().len(), before);
    }

    #[test]
    fn the_setting_says_what_is_missing() {
        let http = Arc::new(FakeHttp::default());
        let (dictation, keys) = dictation(http, &[(Provider::ElevenLabs, "el-1")]);
        let settings = AppSettings::default();
        let before = dictation.setting(&settings);
        assert!(before.engines[0].available);
        assert!(!before.engines[1].available, "keychain not read yet");
        assert!(before.engines[1].detail.ends_with("Lecture du trousseau…"));
        keys.warm_up();
        let setting = dictation.setting(&settings);
        assert_eq!(setting.engines.len(), 3);
        assert_eq!(setting.engines[0].name, "Apple sur le Mac");
        assert!(setting.engines[1].available);
        assert!(!setting.engines[2].available);
        assert!(
            setting.engines[2]
                .detail
                .ends_with("Clé Wispr Flow à enregistrer dans Clés API.")
        );
        assert_eq!(setting.review_title, "Relecture par Haiku");
        assert!(!setting.review_available && !setting.review_active);
        assert!(
            setting
                .review_detail
                .contains("Clé Anthropic à enregistrer")
        );
        assert_eq!(setting.superwhisper_note, SUPERWHISPER_NOTE);
    }

    #[test]
    fn errors_in_words() {
        assert_eq!(
            DictationError::MissingKey(Provider::ElevenLabs).message(),
            "Dictée avec ElevenLabs : clé à enregistrer dans Réglages › Clés API."
        );
        assert_eq!(
            DictationError::from_status(Provider::WisprFlow, 503).message(),
            "Wispr Flow est saturé pour l'instant."
        );
        assert_eq!(
            DictationError::from_http(Provider::ElevenLabs, &HttpError::Network("dns".into())),
            DictationError::Unreachable(Provider::ElevenLabs)
        );
        for error in [
            DictationError::TooShort,
            DictationError::Nothing,
            DictationError::Failed(Provider::ElevenLabs, 422),
        ] {
            let words = error.message();
            assert!(words.ends_with('.') && !words.contains('!'), "{words}");
        }
    }

    /// Real calls with real keys, on a second of silence (a few cents at most):
    /// `ELEVENLABS_API_KEY=… WISPR_API_KEY=… cargo test -p mirador-core -- --ignored
    /// live_dictation`. Checks the request's shape: silence gives no words, never an error about
    /// the form, the key or the audio. Keys are never printed.
    #[test]
    #[ignore]
    fn live_dictation_engines_take_the_recording() {
        let http: Arc<dyn HttpClient> = Arc::new(crate::http::UreqClient::default());
        for (engine, variable) in [
            (Engine::ElevenLabs, "ELEVENLABS_API_KEY"),
            (Engine::WisprFlow, "WISPR_API_KEY"),
        ] {
            let Ok(key) = std::env::var(variable) else {
                eprintln!("{variable} not set: {} skipped", engine.name());
                continue;
            };
            let provider = engine.provider().unwrap();
            let keys = Arc::new(ApiKeys::new(
                http.clone(),
                vec![(
                    provider,
                    Arc::new(MemorySecret::with(&key)) as Arc<dyn SecretStore>,
                )],
            ));
            let dictation = Dictation::new(http.clone(), keys);
            let started = std::time::Instant::now();
            let result = dictation.transcribe(engine, &audio::silence(1.0), "fr_FR");
            eprintln!("{}: {result:?} in {:?}", engine.name(), started.elapsed());
            assert!(
                matches!(result, Ok(_) | Err(DictationError::Nothing)),
                "{result:?}"
            );
        }
    }
}
