//! « Réglages › Clés API » and « Réglages › Choix du projet », as Swift sees them, and the
//! command bar's cascade (keywords, Apple's model, Jev, Claude Haiku, Ollama). The work is in
//! `mirador_core::api_keys` and `mirador_core::picker::cascade`; this file only crosses the
//! bridge.

use super::linear::LinearKeyState;
use super::{CoreError, MiradorCore, ProjectSuggestion, failed};
use mirador_core::api_keys::{ABSENT, ApiKeys, Provider};
use mirador_core::http::UreqClient;
use mirador_core::model::Workspace;
use mirador_core::picker::cascade::{
    LiveModels, PickOutcome, PickRequest, PickerConfig, PickerService, Step, StepOutcome,
};
use mirador_core::picker::{self, MAX_MODEL_WORKSPACES, PickInput};
use mirador_core::session_accounts::openrouter::{self, OpenRouterModel};
use mirador_core::util::now_ms;
use std::sync::{Arc, OnceLock};

/// One of each per process, like the core they serve.
static KEYS: OnceLock<Arc<ApiKeys>> = OnceLock::new();
static PICKER: OnceLock<Arc<PickerService>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ApiKeyKind {
    Linear,
    Anthropic,
    TypeSafe,
    /// ElevenLabs Scribe, for the dictation.
    ElevenLabs,
    /// Wispr Flow, for the dictation (a key Wispr hands out on request).
    WisprFlow,
    /// This one and those below pay for sessions started in Mirador, nothing else.
    DeepSeek,
    Kimi,
    Meta,
    Zai,
    OpenRouter,
}

/// A key in « Réglages › Clés API ».
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ApiKeyView {
    pub kind: ApiKeyKind,
    /// « Linear », « Anthropic », « TypeSafe ».
    pub name: String,
    /// What it is for, in a few words: « La page Linear », « Dictée ».
    pub usage: String,
    /// What leaves the machine with it, or what to know before getting one.
    pub purpose: String,
    pub saved: bool,
    /// In the keychain, but macOS refused to hand it over: « Réessayer » rather than a new key.
    pub locked: bool,
    /// « Enregistrée dans le trousseau. », « Aucune clé. », or the last failure with it.
    pub status: String,
    /// No key, and nothing else to say: « Ajouter la clé » says it.
    pub is_absent: bool,
    /// The provider's page where a key is created.
    pub where_to_get: String,
    /// The button that opens it: « Créer une clé », « Demander l'accès » (Wispr Flow).
    #[uniffi(default = "Créer une clé")]
    pub get_key_label: String,
    /// A session started in Mirador can be paid with it (« Compte par défaut », the model list).
    #[uniffi(default = false)]
    pub runs_sessions: bool,
    /// Its account, for `SettingsView::session_account` and `ChatSessionChoice::account`.
    #[uniffi(default = "")]
    pub account: String,
}

/// A model of OpenRouter kept in the settings, offered with its key.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OpenRouterModelView {
    /// `mistralai/mistral-large-4-0`.
    pub id: String,
    /// « Mistral Large 4 ».
    pub name: String,
    /// Its window, in tokens.
    pub context: u64,
}

impl From<OpenRouterModel> for OpenRouterModelView {
    fn from(model: OpenRouterModel) -> Self {
        Self {
            id: model.id,
            name: model.name,
            context: model.context,
        }
    }
}

impl From<OpenRouterModelView> for OpenRouterModel {
    fn from(model: OpenRouterModelView) -> Self {
        Self {
            id: model.id,
            name: model.name,
            context: model.context,
        }
    }
}

/// A line of OpenRouter's list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OpenRouterChoice {
    pub model: OpenRouterModelView,
    /// « OpenAI ».
    pub maker: String,
    /// « 2 $ / 10 $ » per million tokens, sent then produced; empty when unknown.
    pub price_label: String,
}

/// Which step of the cascade a row is: a stable identifier, whatever the words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum PickerStepKind {
    Keywords,
    Apple,
    Jev,
    Haiku,
    Ollama,
}

/// A step of « Réglages › Choix du projet », in cascade order.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PickerStepView {
    pub kind: PickerStepKind,
    /// « Mots-clés », « Modèle d'Apple », « Jev (TypeSafe) », « Claude Haiku », « Ollama ».
    pub name: String,
    /// Switched on (the keywords always are).
    pub enabled: bool,
    /// Can answer now: key saved, model present, last call worked.
    pub available: bool,
    /// What it sends where, or why it is unavailable: « Jev indisponible : clé refusée. »
    pub detail: String,
    /// `detail` says what is wrong: to show, where the rest can wait under a « ? ».
    pub is_problem: bool,
}

#[uniffi::export]
impl MiradorCore {
    /// « Réglages › Clés API »: those that run sessions first. No network, no keychain: the keys
    /// are read in the background once, then the listener is told.
    pub fn api_keys(&self) -> Vec<ApiKeyView> {
        let keys = self.api_key_service();
        Provider::ALL
            .into_iter()
            .map(|provider| {
                let (saved, locked, status) = match provider {
                    Provider::Linear => {
                        let linear = self.linear_key_status();
                        let saved = linear.state == LinearKeyState::Present;
                        let status = match linear.state {
                            LinearKeyState::Absent => {
                                mirador_core::i18n::translate(mirador_core::api_keys::ABSENT)
                            }
                            _ => linear.error.unwrap_or(linear.label),
                        };
                        (saved, false, status)
                    }
                    _ => {
                        let view = keys.view(provider);
                        (view.saved, view.locked, view.status)
                    }
                };
                ApiKeyView {
                    is_absent: !saved && status == mirador_core::i18n::translate(ABSENT),
                    kind: kind(provider),
                    name: provider.name().to_string(),
                    usage: provider.usage().to_string(),
                    purpose: provider.purpose().to_string(),
                    saved,
                    locked,
                    status,
                    where_to_get: provider.where_to_get().to_string(),
                    get_key_label: provider.get_key_label().to_string(),
                    runs_sessions: provider.runs_sessions(),
                    account: provider.account().to_string(),
                }
            })
            .collect()
    }

    /// Checks the key with its provider (a list of models, or Linear's `viewer`: nothing
    /// spent), then saves it in the keychain. A refused key is not kept. Waits for the
    /// provider: call it off the main thread.
    pub fn save_api_key(&self, kind: ApiKeyKind, key: String) -> Result<(), CoreError> {
        let provider = provider(kind);
        if provider == Provider::Linear {
            return self.save_linear_key(key).map(|_| ());
        }
        self.api_key_service()
            .save(provider, &key)
            .map_err(failed)?;
        if let Some(step) = step(provider) {
            self.picker_service().forget_failure(step);
        }
        self.handle.notify_change();
        Ok(())
    }

    /// « Réessayer » after macOS refused the keychain: asks it again. Waits for the answer:
    /// call it off the main thread. True when the key could be read.
    pub fn retry_api_key(&self, kind: ApiKeyKind) -> bool {
        let provider = provider(kind);
        if provider == Provider::Linear {
            return true;
        }
        let read = self.api_key_service().retry(provider);
        self.handle.notify_change();
        read
    }

    /// « Retirer la clé »: out of the keychain.
    pub fn remove_api_key(&self, kind: ApiKeyKind) -> Result<(), CoreError> {
        let provider = provider(kind);
        if provider == Provider::Linear {
            return self.linear().remove_keys().map_err(failed);
        }
        self.api_key_service().remove(provider).map_err(failed)?;
        self.forget_default_account(provider);
        if let Some(step) = step(provider) {
            self.picker_service().forget_failure(step);
        }
        self.handle.notify_change();
        Ok(())
    }

    /// « Réglages › Choix du projet »: the five steps in cascade order, switched on or not,
    /// and what each sends where. No network, no keychain.
    pub fn picker_steps(&self) -> Vec<PickerStepView> {
        let settings = self.handle.app_settings().unwrap_or_default();
        self.picker_service()
            .steps(&PickerConfig::from_settings(&settings))
            .into_iter()
            .map(|s| PickerStepView {
                kind: step_kind(s.step),
                name: s.name,
                enabled: s.enabled,
                available: s.available,
                detail: s.detail,
                is_problem: s.is_problem,
            })
            .collect()
    }

    /// The command bar's answer once the models had their say: keywords, then Apple's model
    /// (`apple_answer`, an identifier such as `w3` from `suggest_project`'s `model_*` fields,
    /// when the app ran it), Jev, Claude Haiku, Ollama, each when switched on; preselected at
    /// the first confident answer, otherwise three choices. Waits on the network (2 s for Jev,
    /// 6 s for Haiku, more with `claude -p` or Ollama): call it off the main thread. A newer
    /// call stops an older one before its next network step.
    pub fn pick_project(
        &self,
        text: String,
        apple_answer: Option<String>,
    ) -> Result<ProjectSuggestion, CoreError> {
        let workspaces = self.registry()?;
        let apple = apple_answer.as_deref().and_then(picker::parse_model_id);
        let outcome = self.run_picker(&text, &workspaces, apple)?;
        self.project_suggestion(&text, &workspaces, &outcome.suggestion)
    }

    /// The most models of OpenRouter the settings keep.
    pub fn openrouter_models_limit(&self) -> u32 {
        openrouter::MAX_PICKED as u32
    }

    /// OpenRouter's public list, to pick the models offered with its key: those that can call
    /// tools, by maker. Nothing about the user is sent. Waits on the network: off the main
    /// thread.
    pub fn openrouter_models(&self) -> Result<Vec<OpenRouterChoice>, CoreError> {
        let listed = openrouter::list(&UreqClient::default()).map_err(failed)?;
        Ok(listed
            .into_iter()
            .map(|listed| OpenRouterChoice {
                price_label: listed.price_label(),
                maker: listed.maker,
                model: listed.model.into(),
            })
            .collect())
    }

    /// Told by the Mac app at start: whether Apple's model can run on this Mac (« Choix du
    /// projet » says so).
    pub fn set_apple_model_available(&self, available: bool) {
        if self.picker_service().set_apple_available(available) {
            self.handle.notify_change();
        }
    }
}

impl MiradorCore {
    /// Without its key, « Compte par défaut » goes back to the subscription.
    fn forget_default_account(&self, provider: Provider) {
        if let Ok(mut settings) = self.handle.app_settings() {
            if settings.session_account.as_deref() == Some(provider.account()) {
                settings.session_account = None;
                let _ = self.handle.update_app_settings(settings);
            }
        }
    }

    /// Hands the keys to the core when a session is about to need one.
    pub(crate) fn ready_keys(&self, is_needed: bool) {
        if is_needed {
            self.handle.use_api_keys(self.api_key_service());
        }
    }

    /// `mirador pick`: the cascade on a request (Apple's model aside: it runs in Swift), each
    /// step's answer in words.
    pub(crate) fn pick_report(&self, text: &str) -> Result<String, String> {
        let workspaces = self.registry().map_err(|e| e.to_string())?;
        let outcome = self
            .run_picker(text, &workspaces, None)
            .map_err(|e| e.to_string())?;
        Ok(picker::cascade::report(&outcome, |id| {
            workspaces
                .iter()
                .find(|w| w.id == id)
                .map_or_else(|| format!("#{id}"), |w| w.name.clone())
        }))
    }

    pub(crate) fn api_key_service(&self) -> Arc<ApiKeys> {
        KEYS.get_or_init(|| {
            let keys = Arc::new(ApiKeys::in_keychain(Arc::new(UreqClient::default())));
            // The keychain, off the interface's thread (macOS may ask the user first).
            let reader = keys.clone();
            let handle = self.handle.clone();
            let _ = std::thread::Builder::new()
                .name("mirador-keys".into())
                .spawn(move || {
                    if reader.warm_up() {
                        handle.notify_change();
                    }
                });
            keys
        })
        .clone()
    }

    fn picker_service(&self) -> Arc<PickerService> {
        PICKER
            .get_or_init(|| {
                Arc::new(PickerService::new(
                    Arc::new(LiveModels {
                        http: Arc::new(UreqClient::default()),
                    }),
                    self.api_key_service(),
                ))
            })
            .clone()
    }

    /// Runs the cascade on `workspaces` (most recently opened first). Blocks on the network.
    pub(crate) fn run_picker(
        &self,
        text: &str,
        workspaces: &[Workspace],
        apple: Option<i64>,
    ) -> Result<PickOutcome, CoreError> {
        let settings = self.handle.app_settings().map_err(failed)?;
        let config = PickerConfig::from_settings(&settings);
        let examples: Vec<picker::Example> = self
            .examples()?
            .into_iter()
            .map(|e| picker::Example {
                request: e.request,
                workspace_id: e.workspace_id,
            })
            .collect();
        let request = PickRequest {
            input: PickInput {
                text,
                workspaces: &workspaces[..workspaces.len().min(MAX_MODEL_WORKSPACES)],
                examples: &examples,
            },
            all: workspaces,
            apple,
            config: &config,
            now_ms: now_ms(),
        };
        let (outcome, changed) = self.picker_service().pick(&request);
        if changed {
            self.handle.notify_change();
        }
        Ok(outcome)
    }
}

/// The first workspace a model named, for `pick_with_fallback` (before `pick_project`).
pub(crate) fn first_model_pick(outcome: &PickOutcome) -> Option<i64> {
    outcome.suggestion.chosen.or_else(|| {
        outcome
            .steps
            .iter()
            .find_map(|(step, result)| match result {
                StepOutcome::Answered { pick, .. } if *step != Step::Keywords => *pick,
                _ => None,
            })
    })
}

fn provider(kind: ApiKeyKind) -> Provider {
    match kind {
        ApiKeyKind::Linear => Provider::Linear,
        ApiKeyKind::Anthropic => Provider::Anthropic,
        ApiKeyKind::TypeSafe => Provider::TypeSafe,
        ApiKeyKind::ElevenLabs => Provider::ElevenLabs,
        ApiKeyKind::WisprFlow => Provider::WisprFlow,
        ApiKeyKind::DeepSeek => Provider::DeepSeek,
        ApiKeyKind::Kimi => Provider::Kimi,
        ApiKeyKind::Meta => Provider::Meta,
        ApiKeyKind::Zai => Provider::Zai,
        ApiKeyKind::OpenRouter => Provider::OpenRouter,
    }
}

pub(crate) fn kind(provider: Provider) -> ApiKeyKind {
    match provider {
        Provider::Linear => ApiKeyKind::Linear,
        Provider::Anthropic => ApiKeyKind::Anthropic,
        Provider::TypeSafe => ApiKeyKind::TypeSafe,
        Provider::ElevenLabs => ApiKeyKind::ElevenLabs,
        Provider::WisprFlow => ApiKeyKind::WisprFlow,
        Provider::DeepSeek => ApiKeyKind::DeepSeek,
        Provider::Kimi => ApiKeyKind::Kimi,
        Provider::Meta => ApiKeyKind::Meta,
        Provider::Zai => ApiKeyKind::Zai,
        Provider::OpenRouter => ApiKeyKind::OpenRouter,
    }
}

fn step_kind(step: Step) -> PickerStepKind {
    match step {
        Step::Keywords => PickerStepKind::Keywords,
        Step::Apple => PickerStepKind::Apple,
        Step::Jev => PickerStepKind::Jev,
        Step::Haiku => PickerStepKind::Haiku,
        Step::Ollama => PickerStepKind::Ollama,
    }
}

/// The step of the cascade that uses a provider's key.
fn step(provider: Provider) -> Option<Step> {
    match provider {
        Provider::TypeSafe => Some(Step::Jev),
        Provider::Anthropic => Some(Step::Haiku),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mirador_core::picker::Suggestion;

    #[test]
    fn kinds_and_providers_match() {
        for named in Provider::ALL {
            assert_eq!(provider(kind(named)), named);
        }
        assert_eq!(step(Provider::OpenRouter), None);
        assert_eq!(step(Provider::ElevenLabs), None);
        assert_eq!(step(Provider::TypeSafe), Some(Step::Jev));
        assert_eq!(step(Provider::Anthropic), Some(Step::Haiku));
        assert_eq!(step(Provider::Linear), None);
        assert_eq!(
            Step::ALL.map(step_kind),
            [
                PickerStepKind::Keywords,
                PickerStepKind::Apple,
                PickerStepKind::Jev,
                PickerStepKind::Haiku,
                PickerStepKind::Ollama
            ]
        );
    }

    #[test]
    fn the_legacy_answer_is_the_first_model_pick() {
        let outcome = |chosen, steps| PickOutcome {
            suggestion: Suggestion {
                chosen,
                candidates: vec![1, 2, 3],
            },
            decided_by: None,
            steps,
            superseded: false,
        };
        let steps = vec![
            (
                Step::Keywords,
                StepOutcome::Answered {
                    pick: Some(1),
                    decided: false,
                },
            ),
            (Step::Jev, StepOutcome::Failed(picker::StepError::Timeout)),
            (
                Step::Haiku,
                StepOutcome::Answered {
                    pick: Some(3),
                    decided: false,
                },
            ),
        ];
        assert_eq!(first_model_pick(&outcome(None, steps.clone())), Some(3));
        assert_eq!(first_model_pick(&outcome(Some(2), steps)), Some(2));
        assert_eq!(first_model_pick(&outcome(None, vec![])), None);
    }
}
