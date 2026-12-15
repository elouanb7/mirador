//! « Réglages › Clés API » : every key Mirador uses, in one place, in the system's keychain
//! ([`crate::secrets`]).
//!
//! - Linear: the issues of the Linear page (its key is read and checked by
//!   [`crate::linear::LinearService`], which keeps it with the issues read).
//! - Anthropic: Claude Haiku through the Messages API, for the project picker and the reply
//!   suggestion (`reply_suggestion`).
//! - TypeSafe: Jev, for the project picker and the reply suggestion.
//! - ElevenLabs and Wispr Flow: the cloud engines of the dictation (`dictation`).
//!
//! A key is checked with its provider before it is saved (a list of models: no token spent),
//! and read from the keychain once per launch, never on the interface's thread (the system may
//! ask the user first), then kept in memory. A key never reaches a log.

use crate::http::{HttpClient, HttpError, HttpRequest};
use crate::secrets::{self, Keychain, SecretStore};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// Who a key is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    Linear,
    Anthropic,
    TypeSafe,
    ElevenLabs,
    WisprFlow,
}

impl Provider {
    /// In « Clés API » order.
    pub const ALL: [Provider; 5] = [
        Provider::Linear,
        Provider::Anthropic,
        Provider::TypeSafe,
        Provider::ElevenLabs,
        Provider::WisprFlow,
    ];

    /// The keychain account, under the service « Mirador ».
    pub fn account(self) -> &'static str {
        match self {
            Provider::Linear => Keychain::LINEAR_ACCOUNT,
            Provider::Anthropic => "anthropic",
            Provider::TypeSafe => "typesafe",
            Provider::ElevenLabs => "elevenlabs",
            Provider::WisprFlow => "wisprflow",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Linear => "Linear",
            Provider::Anthropic => "Anthropic",
            Provider::TypeSafe => "TypeSafe",
            Provider::ElevenLabs => "ElevenLabs",
            Provider::WisprFlow => "Wispr Flow",
        }
    }

    /// What the key is used for, and what leaves the machine with it.
    pub fn purpose(self) -> &'static str {
        match self {
            Provider::Linear => {
                tr!(
                    "Les issues de la page Linear. Une clé ouvre un seul workspace Linear : une clé pour chacun."
                )
            }
            Provider::Anthropic => {
                tr!(
                    "Claude Haiku pour le choix du projet. La demande et la liste des workspaces partent chez Anthropic ; avec « Réponse proposée », aussi la fin du message de Claude et les derniers messages envoyés à Claude ; avec « Relecture par Haiku », le texte dicté."
                )
            }
            Provider::TypeSafe => {
                tr!(
                    "Jev pour le choix du projet. La demande et la liste des workspaces partent chez TypeSafe ; avec « Réponse proposée », aussi la fin du message de Claude."
                )
            }
            Provider::ElevenLabs => {
                tr!(
                    "Dictée avec ElevenLabs Scribe, quand ce moteur est choisi dans Réglages › Dictée. L'audio de chaque dictée part chez ElevenLabs."
                )
            }
            Provider::WisprFlow => {
                tr!(
                    "Dictée avec Wispr Flow, quand ce moteur est choisi dans Réglages › Dictée. L'audio de chaque dictée part chez Wispr. Clé fournie par Wispr sur demande (accès entreprise)."
                )
            }
        }
    }

    /// The provider's page where a key is created.
    pub fn where_to_get(self) -> &'static str {
        match self {
            Provider::Linear => "https://linear.app/settings/account/security",
            Provider::Anthropic => "https://platform.claude.com/settings/keys",
            Provider::TypeSafe => "https://console.typesafe.ai/keys",
            Provider::ElevenLabs => "https://elevenlabs.io/app/settings/api-keys",
            Provider::WisprFlow => crate::dictation::wispr::DOCS_URL,
        }
    }

    /// The button that opens [`Provider::where_to_get`]: Wispr gives keys on request only.
    pub fn get_key_label(self) -> &'static str {
        match self {
            Provider::WisprFlow => tr!("Demander l'accès"),
            _ => tr!("Créer une clé"),
        }
    }

    pub fn keychain(self) -> Keychain {
        Keychain::new(self.account())
    }
}

pub const ANTHROPIC_MODELS_URL: &str = "https://api.anthropic.com/v1/models?limit=1";
/// The Messages API version Mirador speaks.
pub const ANTHROPIC_VERSION: &str = "2026-10-21";
pub const TYPESAFE_MODELS_URL: &str = "https://api.typesafe.ai/v1/models";
/// Checking a key before saving it.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(10);

// The key's state, in French: translated where shown ([`crate::i18n::translate`]).
pub const SAVED: &str = tr_key!("Enregistrée dans le trousseau.");
pub const ABSENT: &str = tr_key!("Aucune clé.");
pub const READING: &str = tr_key!("Lecture du trousseau…");
/// The keychain did not hand the key over: macOS asked and was refused, or the question went
/// unanswered. Ad hoc builds are asked again after each build.
#[cfg(target_os = "macos")]
pub const LOCKED: &str = tr_key!(
    "Clé dans le trousseau, accès refusé par macOS. « Réessayer » repose la question ; « Toujours autoriser » évite qu'elle revienne."
);
/// The system keyring did not hand the key over: still locked (Secret Service on Linux) or
/// the unlock was refused.
#[cfg(not(target_os = "macos"))]
pub const LOCKED: &str = tr_key!(
    "Clé dans le trousseau du système, encore verrouillé. « Réessayer » demande de le déverrouiller."
);

/// Anthropic's headers: the key in `x-api-key`, the API version.
pub fn with_anthropic_key(request: HttpRequest, key: &str) -> HttpRequest {
    request
        .header("x-api-key", key)
        .header("anthropic-version", ANTHROPIC_VERSION)
}

/// TypeSafe's header: the key as a bearer token.
pub fn with_typesafe_key(request: HttpRequest, key: &str) -> HttpRequest {
    request.header("Authorization", &format!("Bearer {key}"))
}

/// Asks the provider for its models with `key`: a valid key gets them, no token is spent.
/// Wispr Flow has no such list: its transcription endpoint gets a third of a second of silence. Linear's
/// key is checked by the Linear service. Errors are sentences to show.
pub fn check_key(http: &dyn HttpClient, provider: Provider, key: &str) -> Result<(), String> {
    use crate::dictation::{elevenlabs, wispr};
    let request = match provider {
        Provider::Anthropic => {
            with_anthropic_key(HttpRequest::get(ANTHROPIC_MODELS_URL, CHECK_TIMEOUT), key)
        }
        Provider::TypeSafe => {
            with_typesafe_key(HttpRequest::get(TYPESAFE_MODELS_URL, CHECK_TIMEOUT), key)
        }
        Provider::ElevenLabs => elevenlabs::key_check_request(key, CHECK_TIMEOUT),
        Provider::WisprFlow => wispr::key_check_request(key, CHECK_TIMEOUT),
        Provider::Linear => return Err(tr!("La clé Linear se vérifie auprès de Linear.").into()),
    };
    let name = provider.name();
    let passed = |status: u16, body: &serde_json::Value| match provider {
        // A restricted key without the models' permission is still a key.
        Provider::ElevenLabs => {
            (200..300).contains(&status) || (status == 401 && elevenlabs::missing_permission(body))
        }
        Provider::WisprFlow => wispr::key_check_passed(status),
        _ => (200..300).contains(&status),
    };
    match http.send(&request) {
        Ok(reply) if passed(reply.status, &reply.body) => Ok(()),
        Ok(reply) if reply.status == 401 || reply.status == 403 => Err(tr!(
            "Clé refusée par {0} : la clé n'est pas enregistrée.",
            name
        )),
        Ok(reply) => {
            eprintln!(
                "mirador: api keys: {name} answered {} to the check",
                reply.status
            );
            Err(tr!(
                "{0} ne répond pas (erreur {1}) : la clé n'est pas enregistrée.",
                name,
                reply.status
            ))
        }
        Err(HttpError::Timeout | HttpError::Network(_)) => {
            Err(tr!("{0} injoignable : la clé n'est pas enregistrée.", name))
        }
    }
}

/// Whether a key is saved, as far as the core knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    /// The keychain has not been read yet.
    Unknown,
    Absent,
    Present,
}

/// A key as « Clés API » shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyView {
    pub provider: Provider,
    pub saved: bool,
    /// The keychain refused to hand the key over: it is there, not readable now.
    pub locked: bool,
    /// [`SAVED`], [`ABSENT`], [`READING`], [`LOCKED`], or the last failure with this key.
    pub status: String,
}

#[derive(Default)]
enum Cached {
    #[default]
    Unknown,
    Absent,
    Present(String),
}

/// Why the last use of a key failed. Kept as a reason, not as a sentence: « Clés API » words
/// it in the interface's language when it shows, even after « Langue » changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    /// Refused by the provider when the project was chosen.
    RefusedForProject,
    /// Refused by the provider for a dictation.
    RefusedForDictation,
    /// The keychain's own words.
    Keychain(String),
}

impl KeyError {
    fn words(&self, provider: Provider) -> String {
        match self {
            KeyError::RefusedForProject => tr!(
                "Clé refusée par {0} au dernier choix du projet.",
                provider.name()
            ),
            KeyError::RefusedForDictation => {
                crate::dictation::DictationError::KeyRefused(provider).message()
            }
            KeyError::Keychain(words) => words.clone(),
        }
    }
}

#[derive(Default)]
struct Slot {
    key: Cached,
    /// The last failure with this key (refused by the provider, keychain error).
    error: Option<KeyError>,
    /// The last keychain read failed: the key is kept there, macOS did not hand it over.
    locked: bool,
}

/// The Anthropic, TypeSafe, ElevenLabs and Wispr Flow keys (Linear's lives in its service).
pub struct ApiKeys {
    http: Arc<dyn HttpClient>,
    stores: HashMap<Provider, Arc<dyn SecretStore>>,
    slots: Mutex<HashMap<Provider, Slot>>,
}

impl ApiKeys {
    /// `stores`: where each provider's key lives (the keychain, or memory in tests).
    pub fn new(http: Arc<dyn HttpClient>, stores: Vec<(Provider, Arc<dyn SecretStore>)>) -> Self {
        Self {
            http,
            stores: stores.into_iter().collect(),
            slots: Mutex::new(HashMap::new()),
        }
    }

    /// The Anthropic, TypeSafe, ElevenLabs and Wispr Flow keys in the system's keychain.
    pub fn in_keychain(http: Arc<dyn HttpClient>) -> Self {
        Self::new(
            http,
            Provider::ALL
                .into_iter()
                .filter(|p| *p != Provider::Linear)
                .map(|p| (p, Arc::new(p.keychain()) as Arc<dyn SecretStore>))
                .collect(),
        )
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Provider, Slot>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn store(&self, provider: Provider) -> Result<&Arc<dyn SecretStore>, String> {
        self.stores
            .get(&provider)
            .ok_or_else(|| tr!("Clé {0} gérée ailleurs.", provider.name()))
    }

    /// What is known without reading the keychain.
    pub fn state(&self, provider: Provider) -> KeyState {
        match self.lock().get(&provider).map(|s| &s.key) {
            None | Some(Cached::Unknown) => KeyState::Unknown,
            Some(Cached::Absent) => KeyState::Absent,
            Some(Cached::Present(_)) => KeyState::Present,
        }
    }

    /// The key, read from the keychain the first time. Blocks on the keychain: never on the
    /// interface's thread.
    pub fn key(&self, provider: Provider) -> Result<Option<String>, String> {
        match self.lock().get(&provider).map(|s| &s.key) {
            Some(Cached::Present(key)) => return Ok(Some(key.clone())),
            Some(Cached::Absent) => return Ok(None),
            None | Some(Cached::Unknown) => {}
        }
        // Outside the lock: the system may ask the user before answering.
        let read = self.store(provider)?.read();
        let mut slots = self.lock();
        let slot = slots.entry(provider).or_default();
        match read {
            Ok(read) => {
                slot.locked = false;
                // Saved or removed meanwhile: that wins.
                if matches!(slot.key, Cached::Unknown) {
                    slot.key = match read {
                        Some(key) => Cached::Present(key),
                        None => Cached::Absent,
                    };
                }
                Ok(match &slot.key {
                    Cached::Present(key) => Some(key.clone()),
                    _ => None,
                })
            }
            Err(error) => {
                slot.locked = matches!(slot.key, Cached::Unknown);
                slot.error = Some(KeyError::Keychain(error.clone()));
                Err(error)
            }
        }
    }

    /// Reads the keychain again after a refusal (macOS asks again). Blocks on the keychain.
    /// True when the key could be read.
    pub fn retry(&self, provider: Provider) -> bool {
        {
            let mut slots = self.lock();
            let slot = slots.entry(provider).or_default();
            if !matches!(slot.key, Cached::Unknown) {
                return true;
            }
            slot.error = None;
            slot.locked = false;
        }
        self.key(provider).is_ok()
    }

    /// Reads every key not read yet (at start, off the interface's thread). True when something
    /// changed for « Clés API ».
    pub fn warm_up(&self) -> bool {
        let mut changed = false;
        for provider in self.stores.keys().copied().collect::<Vec<_>>() {
            if self.state(provider) == KeyState::Unknown {
                let _ = self.key(provider);
                changed = true;
            }
        }
        changed
    }

    /// Checks the key with its provider, then saves it in the keychain. Blocks on the network.
    pub fn save(&self, provider: Provider, pasted: &str) -> Result<(), String> {
        let key = secrets::normalize_key(pasted)?;
        let store = self.store(provider)?;
        check_key(self.http.as_ref(), provider, &key)?;
        store.write(&key)?;
        let mut slots = self.lock();
        let slot = slots.entry(provider).or_default();
        slot.key = Cached::Present(key);
        slot.error = None;
        slot.locked = false;
        Ok(())
    }

    /// Out of the keychain.
    pub fn remove(&self, provider: Provider) -> Result<(), String> {
        self.store(provider)?.delete()?;
        let mut slots = self.lock();
        let slot = slots.entry(provider).or_default();
        slot.key = Cached::Absent;
        slot.error = None;
        slot.locked = false;
        Ok(())
    }

    /// The last use of the key failed (`Some`: refused by the provider) or worked (`None`).
    /// True when « Clés API » changed.
    pub fn report(&self, provider: Provider, error: Option<KeyError>) -> bool {
        let mut slots = self.lock();
        let slot = slots.entry(provider).or_default();
        if slot.error == error {
            return false;
        }
        slot.error = error;
        true
    }

    pub fn view(&self, provider: Provider) -> KeyView {
        let slots = self.lock();
        let slot = slots.get(&provider);
        let locked = slot.is_some_and(|s| s.locked);
        let (saved, words) = match slot.map(|s| &s.key) {
            _ if locked => (false, LOCKED),
            None | Some(Cached::Unknown) => (false, READING),
            Some(Cached::Absent) => (false, ABSENT),
            Some(Cached::Present(_)) => (true, SAVED),
        };
        let status = if locked {
            crate::i18n::translate(LOCKED)
        } else {
            slot.and_then(|s| s.error.as_ref())
                .map(|error| error.words(provider))
                .unwrap_or_else(|| crate::i18n::translate(words))
        };
        KeyView {
            provider,
            saved,
            locked,
            status,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Method;
    use crate::http::testing::FakeHttp;
    use crate::secrets::MemorySecret;
    use serde_json::json;

    fn keys(http: Arc<FakeHttp>, typesafe: Option<&str>) -> (ApiKeys, Arc<MemorySecret>) {
        let store = Arc::new(match typesafe {
            Some(key) => MemorySecret::with(key),
            None => MemorySecret::default(),
        });
        let keys = ApiKeys::new(
            http,
            vec![
                (Provider::TypeSafe, store.clone() as Arc<dyn SecretStore>),
                (Provider::Anthropic, Arc::new(MemorySecret::default())),
            ],
        );
        (keys, store)
    }

    #[test]
    fn providers_in_words() {
        assert_eq!(
            Provider::ALL.map(Provider::name),
            [
                "Linear",
                "Anthropic",
                "TypeSafe",
                "ElevenLabs",
                "Wispr Flow"
            ]
        );
        assert_eq!(Provider::ElevenLabs.account(), "elevenlabs");
        assert_eq!(Provider::WisprFlow.account(), "wisprflow");
        assert_eq!(Provider::WisprFlow.get_key_label(), "Demander l'accès");
        assert_eq!(Provider::ElevenLabs.get_key_label(), "Créer une clé");
        assert!(Provider::WisprFlow.purpose().contains("sur demande"));
        assert!(Provider::Anthropic.purpose().ends_with("le texte dicté."));
        assert_eq!(Provider::Linear.account(), "linear");
        assert_eq!(Provider::Anthropic.account(), "anthropic");
        assert_eq!(Provider::TypeSafe.account(), "typesafe");
        assert!(
            Provider::Linear
                .purpose()
                .starts_with("Les issues de la page Linear.")
        );
        assert!(
            Provider::TypeSafe
                .purpose()
                .starts_with("Jev pour le choix du projet.")
        );
        assert!(
            Provider::Anthropic
                .purpose()
                .starts_with("Claude Haiku pour le choix du projet.")
        );
        for p in Provider::ALL {
            assert!(p.where_to_get().starts_with("https://"));
        }
    }

    #[test]
    fn checks_each_key_with_a_list_of_models() {
        let http = FakeHttp::default();
        http.reply("api.anthropic.com/v1/models", 200, json!({"data": []}));
        http.reply(
            "api.typesafe.ai/v1/models",
            401,
            json!({"detail": "bad key"}),
        );
        assert_eq!(check_key(&http, Provider::Anthropic, "sk-ant-x"), Ok(()));
        assert_eq!(
            check_key(&http, Provider::TypeSafe, "ts-x"),
            Err("Clé refusée par TypeSafe : la clé n'est pas enregistrée.".into())
        );
        let sent = http.sent();
        assert_eq!(sent[0].method, Method::Get);
        assert_eq!(sent[0].header_value("x-api-key"), Some("sk-ant-x"));
        assert_eq!(
            sent[0].header_value("anthropic-version"),
            Some("2026-10-21")
        );
        assert_eq!(sent[1].url, "https://api.typesafe.ai/v1/models");
        assert_eq!(sent[1].header_value("authorization"), Some("Bearer ts-x"));
        http.fail("anthropic", HttpError::Timeout);
        assert_eq!(
            check_key(&http, Provider::Anthropic, "k"),
            Err("Anthropic injoignable : la clé n'est pas enregistrée.".into())
        );
        http.reply("typesafe", 500, json!(null));
        assert!(
            check_key(&http, Provider::TypeSafe, "k")
                .unwrap_err()
                .contains("erreur 500")
        );
    }

    #[test]
    fn dictation_keys_are_checked_without_spending() {
        let http = FakeHttp::default();
        http.reply("api.elevenlabs.io/v1/models", 200, json!([]));
        assert_eq!(check_key(&http, Provider::ElevenLabs, "el-1"), Ok(()));
        http.reply(
            "api.elevenlabs.io/v1/models",
            401,
            json!({"detail": {"status": "missing_permissions", "message": "missing models_read"}}),
        );
        assert_eq!(
            check_key(&http, Provider::ElevenLabs, "el-restricted"),
            Ok(()),
            "restricted, but a key"
        );
        http.reply(
            "api.elevenlabs.io/v1/models",
            401,
            json!({"detail": {"status": "invalid_api_key", "message": "Invalid API key"}}),
        );
        assert_eq!(
            check_key(&http, Provider::ElevenLabs, "nope"),
            Err("Clé refusée par ElevenLabs : la clé n'est pas enregistrée.".into())
        );
        http.reply(
            "wisprflow.ai/api/v1/dash/api",
            400,
            json!({"detail": "No audio data provided!"}),
        );
        assert_eq!(check_key(&http, Provider::WisprFlow, "fl-1"), Ok(()));
        http.reply(
            "wisprflow.ai",
            401,
            json!({"detail": "Invalid token, token not found in database"}),
        );
        assert_eq!(
            check_key(&http, Provider::WisprFlow, "nope"),
            Err("Clé refusée par Wispr Flow : la clé n'est pas enregistrée.".into())
        );
        let sent = http.sent();
        assert_eq!(sent[0].method, Method::Get);
        assert_eq!(sent[0].url, "https://api.elevenlabs.io/v1/models");
        assert_eq!(sent[0].header_value("xi-api-key"), Some("el-1"));
        assert_eq!(sent[3].method, Method::Post);
        assert_eq!(sent[3].header_value("authorization"), Some("Bearer fl-1"));
        assert!(
            sent[3].body.as_ref().unwrap()["audio"]
                .as_str()
                .unwrap()
                .len()
                > 1000
        );
    }

    #[test]
    fn a_key_is_checked_then_saved_then_removed() {
        let http = Arc::new(FakeHttp::default());
        let (keys, store) = keys(http.clone(), None);
        assert_eq!(keys.state(Provider::TypeSafe), KeyState::Unknown);
        assert_eq!(keys.view(Provider::TypeSafe).status, READING);
        assert!(keys.warm_up());
        assert_eq!(keys.view(Provider::TypeSafe).status, ABSENT);
        assert!(!keys.view(Provider::TypeSafe).saved);

        http.reply("typesafe", 401, json!({}));
        assert!(keys.save(Provider::TypeSafe, "  wrong ").is_err());
        assert_eq!(store.read().unwrap(), None, "a refused key is not kept");

        http.reply("typesafe", 200, json!({"models": []}));
        keys.save(Provider::TypeSafe, " ts-good\n").unwrap();
        assert_eq!(store.read().unwrap().as_deref(), Some("ts-good"));
        assert_eq!(
            keys.key(Provider::TypeSafe).unwrap().as_deref(),
            Some("ts-good")
        );
        let view = keys.view(Provider::TypeSafe);
        assert!(view.saved);
        assert_eq!(view.status, SAVED);

        assert!(keys.report(Provider::TypeSafe, Some(KeyError::RefusedForProject)));
        assert!(!keys.report(Provider::TypeSafe, Some(KeyError::RefusedForProject)));
        assert_eq!(
            keys.view(Provider::TypeSafe).status,
            "Clé refusée par TypeSafe au dernier choix du projet."
        );
        // Kept as a reason: worded again in the language of the moment.
        assert_eq!(
            crate::i18n::with_language(crate::i18n::Language::En, || keys
                .view(Provider::TypeSafe)
                .status),
            crate::i18n::with_language(crate::i18n::Language::En, || tr!(
                "Clé refusée par {0} au dernier choix du projet.",
                "TypeSafe"
            ))
        );

        keys.remove(Provider::TypeSafe).unwrap();
        assert_eq!(store.read().unwrap(), None);
        assert_eq!(keys.view(Provider::TypeSafe).status, ABSENT);
        assert_eq!(keys.key(Provider::TypeSafe).unwrap(), None);
        assert!(keys.save(Provider::Linear, "lin_api_x").is_err());
    }

    #[test]
    fn the_keychain_is_read_once() {
        let http = Arc::new(FakeHttp::default());
        let (keys, store) = keys(http, Some("ts-1"));
        assert_eq!(
            keys.key(Provider::TypeSafe).unwrap().as_deref(),
            Some("ts-1")
        );
        store.delete().unwrap();
        assert_eq!(
            keys.key(Provider::TypeSafe).unwrap().as_deref(),
            Some("ts-1"),
            "kept in memory"
        );
        assert!(keys.warm_up(), "Anthropic's not read yet");
        assert!(!keys.warm_up());
        assert_eq!(keys.state(Provider::Anthropic), KeyState::Absent);
    }

    /// The keychain refuses once (macOS asked, nobody said yes), then hands the key over.
    #[derive(Default)]
    struct RefusesOnce(Mutex<bool>);

    impl SecretStore for RefusesOnce {
        fn read(&self) -> Result<Option<String>, String> {
            let mut refused = self.0.lock().unwrap();
            if *refused {
                return Ok(Some("ts-1".into()));
            }
            *refused = true;
            Err("Le trousseau ne répond pas : refusé".into())
        }
        fn write(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn delete(&self) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn a_refused_keychain_shows_the_key_as_there_not_missing() {
        let keys = ApiKeys::new(
            Arc::new(FakeHttp::default()),
            vec![(
                Provider::TypeSafe,
                Arc::new(RefusesOnce::default()) as Arc<dyn SecretStore>,
            )],
        );
        assert!(keys.key(Provider::TypeSafe).is_err());
        let view = keys.view(Provider::TypeSafe);
        assert!(view.locked && !view.saved);
        assert_eq!(view.status, LOCKED);
        assert!(keys.retry(Provider::TypeSafe));
        let view = keys.view(Provider::TypeSafe);
        assert!(view.saved && !view.locked);
        assert_eq!(view.status, SAVED);
    }

    /// A real request with a wrong key: `cargo test -p mirador-core -- --ignored live`. With
    /// `TYPESAFE_API_KEY`, `ANTHROPIC_API_KEY`, `ELEVENLABS_API_KEY` or `WISPR_API_KEY` set,
    /// that key is checked too (never printed).
    #[test]
    #[ignore]
    fn live_providers_refuse_a_wrong_key_and_accept_a_good_one() {
        let http = crate::http::UreqClient::default();
        for provider in [
            Provider::Anthropic,
            Provider::TypeSafe,
            Provider::ElevenLabs,
            Provider::WisprFlow,
        ] {
            let refused = check_key(&http, provider, "not-a-key").unwrap_err();
            assert!(refused.starts_with("Clé refusée"), "{refused}");
        }
        if let Ok(key) = std::env::var("TYPESAFE_API_KEY") {
            assert_eq!(check_key(&http, Provider::TypeSafe, &key), Ok(()));
        }
        if let Ok(key) = std::env::var("ANTHROPIC_API_KEY") {
            assert_eq!(check_key(&http, Provider::Anthropic, &key), Ok(()));
        }
        if let Ok(key) = std::env::var("ELEVENLABS_API_KEY") {
            assert_eq!(check_key(&http, Provider::ElevenLabs, &key), Ok(()));
        }
        if let Ok(key) = std::env::var("WISPR_API_KEY") {
            assert_eq!(check_key(&http, Provider::WisprFlow, &key), Ok(()));
        }
    }
}
