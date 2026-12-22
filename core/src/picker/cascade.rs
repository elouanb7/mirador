//! « Choix du projet » (Réglages): keywords, then each step switched on, in this order: Apple's
//! model (Mac only, run by the app, which hands its answer over), Jev, Claude Haiku, Ollama.
//! The first confident answer is preselected; otherwise the best three workspaces are offered.
//!
//! Confident means:
//! - keywords: one workspace clearly ahead ([`super::suggest_by_keywords`]);
//! - Apple's model, Claude Haiku, Ollama: their pick agrees with the keywords' lead or with an
//!   earlier step (their own confidence is not trusted, docs/verifications.md, question 6);
//! - Jev: the probability of its pick ([`jev::MIN_PROBABILITY`], lower when it agrees).
//!
//! A step that fails (no key, refused key, timeout…) is passed over silently; Réglages shows
//! why ([`PickerService::steps`]). The request and the workspace list leave the machine only
//! for the steps switched on, and for Jev and the Haiku API only with a key saved.

use super::jev::{self, JevAnswer};
use super::{
    CHOICES, PickInput, StepError, Suggestion, haiku, keyword_lead, ollama, parse_model_id,
    rank_by_keywords, suggest_by_keywords,
};
use crate::api_keys::{ApiKeys, KeyState, Provider};
use crate::http::HttpClient;
use crate::model::Workspace;
use crate::settings::AppSettings;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// A step of the cascade, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    Keywords,
    Apple,
    Jev,
    Haiku,
    Ollama,
}

impl Step {
    pub const ALL: [Step; 5] = [
        Step::Keywords,
        Step::Apple,
        Step::Jev,
        Step::Haiku,
        Step::Ollama,
    ];

    /// As Réglages names it.
    pub fn label(self) -> &'static str {
        match self {
            Step::Keywords => tr!("Mots-clés"),
            Step::Apple => tr!("Modèle d'Apple"),
            Step::Jev => "Jev (TypeSafe)",
            Step::Haiku => "Claude Haiku",
            Step::Ollama => "Ollama",
        }
    }

    /// In « Jev indisponible : clé refusée. ».
    fn short_name(self) -> &'static str {
        match self {
            Step::Keywords => tr!("Mots-clés"),
            Step::Apple => tr!("Modèle d'Apple"),
            Step::Jev => "Jev",
            Step::Haiku => "Claude Haiku",
            Step::Ollama => "Ollama",
        }
    }
}

/// The steps switched on in Réglages.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PickerConfig {
    pub apple: bool,
    pub jev: bool,
    pub haiku: bool,
    pub ollama: bool,
    pub ollama_model: String,
}

impl PickerConfig {
    pub fn from_settings(settings: &AppSettings) -> Self {
        Self {
            apple: settings.picker_apple,
            jev: settings.picker_jev,
            haiku: settings.picker_haiku,
            ollama: settings.picker_ollama,
            ollama_model: settings.ollama_model.clone(),
        }
    }
}

/// What one step did.
#[derive(Debug, Clone, PartialEq)]
pub enum StepOutcome {
    /// Off, or its answer was not handed over (Apple's model unavailable or failed).
    Skipped,
    /// Its pick (`None`: no workspace fits), and whether it decided.
    Answered { pick: Option<i64>, decided: bool },
    /// No answer, and why: passed over.
    Failed(StepError),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PickOutcome {
    pub suggestion: Suggestion,
    /// The step whose answer was preselected.
    pub decided_by: Option<Step>,
    /// The steps reached, in order.
    pub steps: Vec<(Step, StepOutcome)>,
    /// A newer request came before the end: the steps left were not asked.
    pub superseded: bool,
}

/// `mirador pick`: what each step reached said, then the suggestion. `name`: a workspace's
/// name from its id.
pub fn report(outcome: &PickOutcome, name: impl Fn(i64) -> String) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for (step, result) in &outcome.steps {
        let said = match result {
            StepOutcome::Skipped => tr!("non utilisé").to_string(),
            StepOutcome::Answered {
                pick: Some(id),
                decided: true,
            } => tr!("{0} (retenu)", name(*id)),
            StepOutcome::Answered { pick: Some(id), .. } => name(*id),
            StepOutcome::Answered { pick: None, .. } => tr!("aucun workspace ne va").to_string(),
            StepOutcome::Failed(error) => tr!("indisponible : {0}", error),
        };
        let _ = writeln!(out, "  {:<16} {said}", step.label());
    }
    if outcome.superseded {
        let _ = writeln!(out, "  {}", tr!("(remplacée par une demande plus récente)"));
    }
    let names: Vec<String> = outcome
        .suggestion
        .candidates
        .iter()
        .map(|id| name(*id))
        .collect();
    let _ = match outcome.suggestion.chosen {
        Some(id) => writeln!(out, "{}", tr!("Projet choisi : {0}", name(id))),
        None if names.is_empty() => writeln!(out, "{}", tr!("Aucun projet proposé.")),
        None => writeln!(out, "{}", tr!("À choisir parmi : {0}", names.join(", "))),
    };
    out
}

/// One request to the cascade.
pub struct PickRequest<'a> {
    /// The request, the workspaces offered to the models, the last corrections.
    pub input: PickInput<'a>,
    /// Every workspace, most recently opened first (the keywords look at all of them).
    pub all: &'a [Workspace],
    /// Apple's model's pick (`w3`), when the app ran it.
    pub apple: Option<i64>,
    pub config: &'a PickerConfig,
    pub now_ms: i64,
}

/// The models the cascade asks (network, processes). Tests answer instead.
pub trait Models: Send + Sync {
    fn jev(&self, key: &str, input: &PickInput, now_ms: i64) -> Result<JevAnswer, StepError>;
    /// The identifier, or `None` for « none of these ».
    fn haiku_api(&self, key: &str, input: &PickInput) -> Result<Option<String>, StepError>;
    fn haiku_cli(&self, input: &PickInput) -> Result<String, StepError>;
    fn ollama(&self, model: &str, input: &PickInput) -> Result<String, StepError>;
    /// `claude` is on this machine (Haiku without a key goes through it).
    fn claude_code_found(&self) -> bool;
}

/// The real models.
pub struct LiveModels {
    pub http: Arc<dyn HttpClient>,
}

impl Models for LiveModels {
    fn jev(&self, key: &str, input: &PickInput, now_ms: i64) -> Result<JevAnswer, StepError> {
        jev::ask(self.http.as_ref(), key, input, now_ms)
    }

    fn haiku_api(&self, key: &str, input: &PickInput) -> Result<Option<String>, StepError> {
        haiku::ask_api(self.http.as_ref(), key, &input.prompt(), &input.ids())
    }

    fn haiku_cli(&self, input: &PickInput) -> Result<String, StepError> {
        haiku::ask_cli(&input.prompt(), &input.ids())
    }

    fn ollama(&self, model: &str, input: &PickInput) -> Result<String, StepError> {
        ollama::ask(model, &input.prompt(), &input.ids())
    }

    fn claude_code_found(&self) -> bool {
        haiku::claude_path().is_some()
    }
}

/// Runs the cascade. `keys` reads a key only when its step is reached; `proceed` says whether
/// this request is still the latest (when not, the network steps left are not asked). Blocks
/// on the network: never on the interface's thread.
pub fn run(
    request: &PickRequest,
    keys: &dyn Fn(Provider) -> Option<String>,
    models: &dyn Models,
    proceed: &dyn Fn() -> bool,
) -> PickOutcome {
    let input = &request.input;
    let config = request.config;
    let keywords = suggest_by_keywords(input.text, request.all);
    let mut run = Run {
        keywords: keywords.clone(),
        lead: None,
        votes: Vec::new(),
        jev_ranking: Vec::new(),
        steps: Vec::new(),
    };
    if keywords.candidates.is_empty() {
        return run.finish(None, None, false);
    }
    if let Some(id) = keywords.chosen {
        run.steps.push((
            Step::Keywords,
            StepOutcome::Answered {
                pick: Some(id),
                decided: true,
            },
        ));
        return run.finish(Some(id), Some(Step::Keywords), false);
    }
    run.lead = keyword_lead(&rank_by_keywords(input.text, request.all));
    run.steps.push((
        Step::Keywords,
        StepOutcome::Answered {
            pick: run.lead,
            decided: false,
        },
    ));
    let offered = |id: i64| input.workspaces.iter().any(|w| w.id == id);

    if config.apple {
        match request.apple.filter(|id| offered(*id)) {
            Some(id) => {
                if run.vote(Step::Apple, Some(id), run.agrees(id)) {
                    return run.finish(Some(id), Some(Step::Apple), false);
                }
            }
            None => run.steps.push((Step::Apple, StepOutcome::Skipped)),
        }
    }

    if config.jev {
        if !proceed() {
            return run.finish(None, None, true);
        }
        match keys(Provider::TypeSafe) {
            None => run.fail(Step::Jev, StepError::NoKey),
            Some(key) => match models.jev(&key, input, request.now_ms) {
                Ok(answer) => {
                    let decided = answer.choice.is_some_and(|id| {
                        answer.probability >= jev::MIN_PROBABILITY
                            || answer.probability >= jev::MIN_PROBABILITY_WITH_AGREEMENT
                                && run.agrees(id)
                    });
                    run.jev_ranking = answer
                        .ranking
                        .iter()
                        .filter(|(_, p)| *p >= jev::MIN_CHIP_PROBABILITY)
                        .map(|(id, _)| *id)
                        .collect();
                    if run.vote(Step::Jev, answer.choice, decided) {
                        return run.finish(answer.choice, Some(Step::Jev), false);
                    }
                }
                Err(error) => run.fail(Step::Jev, error),
            },
        }
    }

    if config.haiku {
        if !proceed() {
            return run.finish(None, None, true);
        }
        let answer = match keys(Provider::Anthropic) {
            Some(key) => models.haiku_api(&key, input),
            None => models.haiku_cli(input).map(Some),
        };
        match answer {
            Ok(id) => {
                let pick = id
                    .as_deref()
                    .and_then(parse_model_id)
                    .filter(|id| offered(*id));
                let decided = pick.is_some_and(|id| run.agrees(id));
                if run.vote(Step::Haiku, pick, decided) {
                    return run.finish(pick, Some(Step::Haiku), false);
                }
            }
            Err(error) => run.fail(Step::Haiku, error),
        }
    }

    if config.ollama {
        if !proceed() {
            return run.finish(None, None, true);
        }
        match models.ollama(&config.ollama_model, input) {
            Ok(id) => {
                let pick = parse_model_id(&id).filter(|id| offered(*id));
                let decided = pick.is_some_and(|id| run.agrees(id));
                if run.vote(Step::Ollama, pick, decided) {
                    return run.finish(pick, Some(Step::Ollama), false);
                }
            }
            Err(error) => run.fail(Step::Ollama, error),
        }
    }
    run.finish(None, None, false)
}

/// What the cascade knows so far.
struct Run {
    keywords: Suggestion,
    /// The keywords' best workspace, even weakly.
    lead: Option<i64>,
    /// The models' picks, in cascade order.
    votes: Vec<i64>,
    /// Jev's other likely workspaces, most likely first.
    jev_ranking: Vec<i64>,
    steps: Vec<(Step, StepOutcome)>,
}

impl Run {
    /// The keywords' lead or an earlier model points to `id` too.
    fn agrees(&self, id: i64) -> bool {
        self.lead == Some(id) || self.votes.contains(&id)
    }

    /// Records a step's answer; true when it decided.
    fn vote(&mut self, step: Step, pick: Option<i64>, decided: bool) -> bool {
        let decided = decided && pick.is_some();
        self.steps
            .push((step, StepOutcome::Answered { pick, decided }));
        if let Some(id) = pick {
            self.votes.push(id);
        }
        decided
    }

    fn fail(&mut self, step: Step, error: StepError) {
        if error != StepError::NoKey {
            eprintln!("mirador: picker: {step:?} passed over: {error:?}");
        }
        self.steps.push((step, StepOutcome::Failed(error)));
    }

    /// The suggestion: the decided workspace first, then the models' picks in cascade order,
    /// Jev's other likely workspaces, and the keywords' candidates; three at most.
    fn finish(
        self,
        chosen: Option<i64>,
        decided_by: Option<Step>,
        superseded: bool,
    ) -> PickOutcome {
        let mut candidates: Vec<i64> = Vec::new();
        let ordered = chosen
            .into_iter()
            .chain(self.votes.iter().copied())
            .chain(self.jev_ranking.iter().copied())
            .chain(self.keywords.candidates.iter().copied());
        for id in ordered {
            if !candidates.contains(&id) {
                candidates.push(id);
            }
        }
        candidates.truncate(CHOICES);
        PickOutcome {
            suggestion: Suggestion { chosen, candidates },
            decided_by,
            steps: self.steps,
            superseded,
        }
    }
}

/// A step as « Réglages › Choix du projet » shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepView {
    pub step: Step,
    pub name: String,
    /// Switched on in Réglages (the keywords always are).
    pub enabled: bool,
    /// Can answer now: key saved, model present, last call worked.
    pub available: bool,
    /// What it sends where, or why it is unavailable.
    pub detail: String,
    /// `detail` says what is wrong.
    pub is_problem: bool,
}

/// Results kept so that a pause on the same text does not ask the models again.
const CACHE_SIZE: usize = 16;
const CACHE_TTL_MS: i64 = 10 * 60_000;

#[derive(Default)]
struct State {
    /// The last failure of each step (cleared when it works again), for Réglages.
    failures: HashMap<Step, StepError>,
    apple_available: bool,
    cache: VecDeque<(u64, i64, PickOutcome)>,
}

/// The cascade with its memory: the last failure of each step (Réglages), the latest request
/// (an older one stops before its next network step), a few recent results.
pub struct PickerService {
    models: Arc<dyn Models>,
    keys: Arc<ApiKeys>,
    latest: AtomicU64,
    state: Mutex<State>,
}

impl PickerService {
    pub fn new(models: Arc<dyn Models>, keys: Arc<ApiKeys>) -> Self {
        Self {
            models,
            keys,
            latest: AtomicU64::new(0),
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Told by the Mac app (Foundation Models). True when it changed.
    pub fn set_apple_available(&self, available: bool) -> bool {
        let mut state = self.lock();
        let changed = state.apple_available != available;
        state.apple_available = available;
        changed
    }

    /// Forgets a step's last failure (its key was just saved or removed).
    pub fn forget_failure(&self, step: Step) {
        self.lock().failures.remove(&step);
    }

    /// Runs the cascade for `request`. Blocks on the network (Jev 2 s, Haiku 6 s, `claude -p`
    /// 12 s, Ollama 8 s at most): never on the interface's thread. Returns the outcome, and
    /// whether Réglages' words changed (a step failed, or worked again).
    pub fn pick(&self, request: &PickRequest) -> (PickOutcome, bool) {
        // Taken first: even an answer from memory stops an older request still running.
        let ticket = self.latest.fetch_add(1, Ordering::SeqCst) + 1;
        let fingerprint = self.fingerprint(request);
        {
            let state = self.lock();
            if let Some((_, _, outcome)) = state
                .cache
                .iter()
                .find(|(fp, at, _)| *fp == fingerprint && request.now_ms - at < CACHE_TTL_MS)
            {
                return (outcome.clone(), false);
            }
        }
        let proceed = || self.latest.load(Ordering::SeqCst) == ticket;
        let keys = |provider: Provider| self.keys.key(provider).ok().flatten();
        let outcome = run(request, &keys, self.models.as_ref(), &proceed);

        let mut changed = false;
        let used_anthropic_key = self.keys.state(Provider::Anthropic) == KeyState::Present;
        {
            let mut state = self.lock();
            for (step, result) in &outcome.steps {
                match result {
                    StepOutcome::Answered { .. } => {
                        changed |= state.failures.remove(step).is_some();
                    }
                    StepOutcome::Failed(StepError::NoKey) => {
                        changed |= state.failures.remove(step).is_some();
                    }
                    StepOutcome::Failed(error) => {
                        changed |=
                            state.failures.insert(*step, error.clone()).as_ref() != Some(error);
                    }
                    StepOutcome::Skipped => {}
                }
            }
            let failed = outcome
                .steps
                .iter()
                .any(|(_, r)| matches!(r, StepOutcome::Failed(e) if *e != StepError::NoKey));
            if !outcome.superseded && !failed {
                state
                    .cache
                    .retain(|(_, at, _)| request.now_ms - at < CACHE_TTL_MS);
                if state.cache.len() >= CACHE_SIZE {
                    state.cache.pop_front();
                }
                state
                    .cache
                    .push_back((fingerprint, request.now_ms, outcome.clone()));
            }
        }
        for (step, result) in &outcome.steps {
            let provider = match step {
                Step::Jev => Provider::TypeSafe,
                Step::Haiku if used_anthropic_key => Provider::Anthropic,
                _ => continue,
            };
            let report = match result {
                StepOutcome::Failed(StepError::KeyRefused) => {
                    Some(Some(crate::api_keys::KeyError::RefusedForProject))
                }
                StepOutcome::Answered { .. } => Some(None),
                _ => None,
            };
            if let Some(report) = report {
                changed |= self.keys.report(provider, report);
            }
        }
        (outcome, changed)
    }

    /// Everything the answer depends on: the text, the steps on, the workspaces and their
    /// words, the corrections, Apple's pick, which keys are saved.
    fn fingerprint(&self, request: &PickRequest) -> u64 {
        let mut hasher = DefaultHasher::new();
        request.input.text.trim().hash(&mut hasher);
        request.config.hash(&mut hasher);
        request.apple.hash(&mut hasher);
        for w in request.all {
            (w.id, &w.name, &w.client, &w.keywords, &w.description).hash(&mut hasher);
        }
        request.input.workspaces.len().hash(&mut hasher);
        for e in request.input.examples {
            (&e.request, e.workspace_id).hash(&mut hasher);
        }
        for provider in [Provider::TypeSafe, Provider::Anthropic] {
            (self.keys.state(provider) == KeyState::Present).hash(&mut hasher);
        }
        hasher.finish()
    }

    /// « Réglages › Choix du projet », in cascade order. No network, no keychain: a few
    /// `stat` calls to find `claude`.
    pub fn steps(&self, config: &PickerConfig) -> Vec<StepView> {
        let state = self.lock();
        let failure = |step: Step| {
            state
                .failures
                .get(&step)
                .map(|error| tr!("{0} indisponible : {1}.", step.short_name(), error))
        };
        let typesafe = self.keys.state(Provider::TypeSafe);
        let anthropic = self.keys.state(Provider::Anthropic);
        let claude_code = self.models.claude_code_found();
        let reading = || tr!("Lecture du trousseau…").to_string();
        Step::ALL
            .iter()
            .map(|&step| {
                let (enabled, available, detail) = match step {
                    Step::Keywords => (
                        true,
                        true,
                        tr!("Toujours en premier, sans réseau : nom, client, mots-clés et dossiers de chaque workspace.")
                            .to_string(),
                    ),
                    Step::Apple => {
                        let detail = if !cfg!(target_os = "macos") {
                            tr!("Seulement sur Mac.").to_string()
                        } else if !state.apple_available {
                            tr!("Indisponible sur ce Mac : Apple Intelligence est nécessaire.")
                                .to_string()
                        } else {
                            tr!("Sur le Mac, hors ligne : rien ne sort du Mac. Présélection quand il rejoint les mots-clés.")
                                .to_string()
                        };
                        (config.apple, state.apple_available, detail)
                    }
                    Step::Jev => {
                        let available = typesafe == KeyState::Present;
                        let detail = failure(step).unwrap_or_else(|| match typesafe {
                            KeyState::Unknown => reading(),
                            KeyState::Absent => tr!("Clé TypeSafe à enregistrer dans Clés API. Sans clé, rien n'est envoyé.").to_string(),
                            KeyState::Present => tr!(
                                "La demande et la liste des workspaces partent chez TypeSafe. Présélection à partir de {0} % de probabilité.",
                                format!("{:.0}", jev::MIN_PROBABILITY * 100.0)
                            ),
                        });
                        (config.jev, available, detail)
                    }
                    Step::Haiku => {
                        let available = anthropic == KeyState::Present || claude_code;
                        let detail = failure(step).unwrap_or_else(|| match anthropic {
                            KeyState::Present => tr!("Par l'API Anthropic, avec la clé enregistrée : la demande et la liste des workspaces partent chez Anthropic. Présélection quand il rejoint les mots-clés ou Jev.").to_string(),
                            _ if claude_code => tr!("Sans clé Anthropic : par Claude Code (claude -p), quelques centaines de tokens sur l'abonnement. Présélection quand il rejoint les mots-clés ou Jev.").to_string(),
                            KeyState::Unknown => reading(),
                            KeyState::Absent => tr!("Aucune clé Anthropic, et Claude Code introuvable.").to_string(),
                        });
                        (config.haiku, available, detail)
                    }
                    Step::Ollama => {
                        let available = !state.failures.contains_key(&step);
                        let detail = failure(step).unwrap_or_else(|| {
                            tr!(
                                "Modèle local {0}, servi par Ollama : rien ne sort de la machine. Présélection quand il rejoint une autre étape.",
                                config.ollama_model
                            )
                        });
                        (config.ollama, available, detail)
                    }
                };
                StepView {
                    step,
                    name: step.label().to_string(),
                    enabled,
                    available,
                    detail,
                    is_problem: !available || state.failures.contains_key(&step),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_each_step_then_the_pick() {
        let outcome = PickOutcome {
            suggestion: Suggestion {
                chosen: Some(2),
                candidates: vec![2, 1],
            },
            decided_by: Some(Step::Jev),
            steps: vec![
                (
                    Step::Keywords,
                    StepOutcome::Answered {
                        pick: None,
                        decided: false,
                    },
                ),
                (Step::Apple, StepOutcome::Skipped),
                (
                    Step::Jev,
                    StepOutcome::Answered {
                        pick: Some(2),
                        decided: true,
                    },
                ),
            ],
            superseded: false,
        };
        let text = report(&outcome, |id| format!("w{id}"));
        assert!(text.contains("Jev (TypeSafe)"), "{text}");
        assert!(text.contains("w2 (retenu)"), "{text}");
        assert!(text.contains("non utilisé"), "{text}");
        assert!(text.ends_with("Projet choisi : w2\n"), "{text}");
    }
    use crate::http::testing::FakeHttp;
    use crate::picker::Example;
    use crate::picker::tests::registry;
    use crate::secrets::{MemorySecret, SecretStore};
    use std::sync::Mutex as StdMutex;

    /// Models answering from a script, remembering who was asked.
    #[derive(Default)]
    struct Scripted {
        jev: StdMutex<Option<Result<JevAnswer, StepError>>>,
        haiku_api: StdMutex<Option<Result<Option<String>, StepError>>>,
        haiku_cli: StdMutex<Option<Result<String, StepError>>>,
        ollama: StdMutex<Option<Result<String, StepError>>>,
        asked: StdMutex<Vec<&'static str>>,
        claude_code: bool,
    }

    impl Scripted {
        fn asked(&self) -> Vec<&'static str> {
            self.asked.lock().unwrap().clone()
        }

        fn take<T>(
            &self,
            slot: &StdMutex<Option<Result<T, StepError>>>,
            name: &'static str,
        ) -> Result<T, StepError> {
            self.asked.lock().unwrap().push(name);
            slot.lock()
                .unwrap()
                .take()
                .unwrap_or(Err(StepError::Unreachable))
        }
    }

    impl Models for Scripted {
        fn jev(&self, key: &str, _: &PickInput, _: i64) -> Result<JevAnswer, StepError> {
            assert_eq!(key, "ts-key");
            self.take(&self.jev, "jev")
        }
        fn haiku_api(&self, key: &str, _: &PickInput) -> Result<Option<String>, StepError> {
            assert_eq!(key, "sk-ant-key");
            self.take(&self.haiku_api, "haiku_api")
        }
        fn haiku_cli(&self, _: &PickInput) -> Result<String, StepError> {
            self.take(&self.haiku_cli, "haiku_cli")
        }
        fn ollama(&self, model: &str, _: &PickInput) -> Result<String, StepError> {
            assert_eq!(model, "llama3.2:3b");
            self.take(&self.ollama, "ollama")
        }
        fn claude_code_found(&self) -> bool {
            self.claude_code
        }
    }

    fn jev_answer(choice: Option<i64>, ranking: &[(i64, f64)]) -> JevAnswer {
        let probability = match choice {
            Some(id) => ranking.iter().find(|r| r.0 == id).map_or(0.0, |r| r.1),
            None => 1.0 - ranking.iter().map(|r| r.1).sum::<f64>(),
        };
        JevAnswer {
            choice,
            probability,
            ranking: ranking.to_vec(),
            model: "jev-1.14.0".into(),
        }
    }

    fn all_on() -> PickerConfig {
        PickerConfig {
            apple: true,
            jev: true,
            haiku: true,
            ollama: true,
            ollama_model: "llama3.2:3b".into(),
        }
    }

    struct Case {
        text: &'static str,
        apple: Option<i64>,
        config: PickerConfig,
        typesafe: bool,
        anthropic: bool,
    }

    impl Case {
        fn new(text: &'static str) -> Self {
            Self {
                text,
                apple: None,
                config: all_on(),
                typesafe: true,
                anthropic: true,
            }
        }

        fn run(&self, models: &Scripted) -> PickOutcome {
            let workspaces = registry();
            let request = PickRequest {
                input: PickInput {
                    text: self.text,
                    workspaces: &workspaces,
                    examples: &[],
                },
                all: &workspaces,
                apple: self.apple,
                config: &self.config,
                now_ms: 0,
            };
            let keys = |p: Provider| match p {
                Provider::TypeSafe if self.typesafe => Some("ts-key".to_string()),
                Provider::Anthropic if self.anthropic => Some("sk-ant-key".to_string()),
                _ => None,
            };
            run(&request, &keys, models, &|| true)
        }
    }

    /// No keyword in the request: « export des commissions » names no workspace.
    const VAGUE: &str = "Corrige le bug d'export des commissions";
    /// « play » (the name of w3) and « oidc » (a keyword of w1): w3 leads, not clearly.
    const WEAK: &str = "Le jeu play plante après le login oidc";

    #[test]
    fn clear_keywords_ask_no_model() {
        let models = Scripted::default();
        let outcome = Case::new("Corrige le refresh token OIDC du portail").run(&models);
        assert_eq!(outcome.suggestion.chosen, Some(1));
        assert_eq!(outcome.decided_by, Some(Step::Keywords));
        assert!(models.asked().is_empty());
    }

    #[test]
    fn a_probable_jev_answer_decides_and_stops_the_cascade() {
        let models = Scripted::default();
        *models.jev.lock().unwrap() =
            Some(Ok(jev_answer(Some(2), &[(2, 0.86), (1, 0.08), (3, 0.04)])));
        let outcome = Case::new(VAGUE).run(&models);
        assert_eq!(outcome.suggestion.chosen, Some(2));
        assert_eq!(
            outcome.suggestion.candidates,
            vec![2, 1, 3],
            "w3 is under 5 % for Jev, but the keywords still offer it"
        );
        assert_eq!(outcome.decided_by, Some(Step::Jev));
        assert_eq!(models.asked(), vec!["jev"], "Haiku and Ollama not asked");
    }

    #[test]
    fn an_unsure_jev_answer_goes_on_and_haiku_agreeing_decides() {
        let models = Scripted::default();
        *models.jev.lock().unwrap() =
            Some(Ok(jev_answer(Some(3), &[(3, 0.55), (2, 0.3), (1, 0.1)])));
        *models.haiku_api.lock().unwrap() = Some(Ok(Some("w3".into())));
        let outcome = Case::new(VAGUE).run(&models);
        assert_eq!(outcome.suggestion.chosen, Some(3));
        assert_eq!(outcome.decided_by, Some(Step::Haiku));
        assert_eq!(models.asked(), vec!["jev", "haiku_api"]);
        assert_eq!(
            outcome.steps[2],
            (
                Step::Jev,
                StepOutcome::Answered {
                    pick: Some(3),
                    decided: false
                }
            )
        );
    }

    #[test]
    fn jev_agreeing_with_the_keywords_needs_less() {
        let models = Scripted::default();
        *models.jev.lock().unwrap() = Some(Ok(jev_answer(Some(3), &[(3, 0.6), (1, 0.3)])));
        let outcome = Case::new(WEAK).run(&models);
        assert_eq!(outcome.decided_by, Some(Step::Jev));
        assert_eq!(outcome.suggestion.chosen, Some(3));
        // The same probability without the keywords' support is not enough.
        let models = Scripted::default();
        *models.jev.lock().unwrap() = Some(Ok(jev_answer(Some(1), &[(1, 0.6), (3, 0.3)])));
        let mut case = Case::new(WEAK);
        case.config.haiku = false;
        case.config.ollama = false;
        let outcome = case.run(&models);
        assert_eq!(outcome.decided_by, None);
        assert_eq!(outcome.suggestion.candidates, vec![1, 3, 2]);
    }

    #[test]
    fn disagreement_everywhere_offers_three_chips() {
        let models = Scripted::default();
        *models.jev.lock().unwrap() =
            Some(Ok(jev_answer(Some(3), &[(3, 0.4), (2, 0.35), (1, 0.2)])));
        *models.haiku_api.lock().unwrap() = Some(Ok(Some("w2".into())));
        *models.ollama.lock().unwrap() = Some(Ok("w1".into()));
        let mut case = Case::new(VAGUE);
        case.config.apple = false;
        let outcome = case.run(&models);
        // Ollama's w1 agrees with Jev's ranking but not with Jev's pick, Haiku's or the
        // keywords (no lead): no preselection.
        assert_eq!(outcome.suggestion.chosen, None);
        assert_eq!(outcome.decided_by, None);
        assert_eq!(outcome.suggestion.candidates, vec![3, 2, 1]);
        assert_eq!(models.asked(), vec!["jev", "haiku_api", "ollama"]);
    }

    #[test]
    fn failures_fall_through_to_the_next_step() {
        let models = Scripted::default();
        *models.jev.lock().unwrap() = Some(Err(StepError::KeyRefused));
        *models.haiku_api.lock().unwrap() = Some(Err(StepError::Timeout));
        *models.ollama.lock().unwrap() = Some(Ok("w3".into()));
        let outcome = Case::new(WEAK).run(&models);
        assert_eq!(
            outcome.decided_by,
            Some(Step::Ollama),
            "agrees with the lead"
        );
        assert_eq!(outcome.suggestion.chosen, Some(3));
        assert_eq!(
            outcome.steps[2],
            (Step::Jev, StepOutcome::Failed(StepError::KeyRefused))
        );
        assert_eq!(
            outcome.steps[3],
            (Step::Haiku, StepOutcome::Failed(StepError::Timeout))
        );
    }

    #[test]
    fn apple_agreeing_with_the_keywords_decides_before_the_network() {
        let models = Scripted::default();
        let mut case = Case::new(WEAK);
        case.apple = Some(3);
        let outcome = case.run(&models);
        assert_eq!(outcome.decided_by, Some(Step::Apple));
        assert!(models.asked().is_empty());
        // Off in Réglages: the app's answer is ignored.
        case.config.apple = false;
        case.config.jev = false;
        case.config.haiku = false;
        case.config.ollama = false;
        let outcome = case.run(&models);
        assert_eq!(outcome.decided_by, None);
        assert_eq!(
            outcome.suggestion.candidates,
            vec![3, 1, 2],
            "keywords' order"
        );
    }

    #[test]
    fn haiku_agreeing_with_apple_decides() {
        let models = Scripted::default();
        *models.jev.lock().unwrap() = Some(Ok(jev_answer(None, &[(2, 0.2), (3, 0.1)])));
        *models.haiku_api.lock().unwrap() = Some(Ok(Some("w3".into())));
        let mut case = Case::new(VAGUE);
        case.apple = Some(3);
        let outcome = case.run(&models);
        assert_eq!(outcome.decided_by, Some(Step::Haiku));
        assert_eq!(outcome.suggestion.chosen, Some(3));
        assert_eq!(outcome.suggestion.candidates, vec![3, 2, 1]);
    }

    #[test]
    fn without_keys_nothing_is_sent_but_claude_code_may_answer() {
        let models = Scripted::default();
        *models.haiku_cli.lock().unwrap() = Some(Ok("w2".into()));
        let mut case = Case::new(VAGUE);
        case.typesafe = false;
        case.anthropic = false;
        case.config.ollama = false;
        let outcome = case.run(&models);
        assert_eq!(
            models.asked(),
            vec!["haiku_cli"],
            "no Jev call without a key"
        );
        assert_eq!(
            outcome.steps[2],
            (Step::Jev, StepOutcome::Failed(StepError::NoKey))
        );
        assert_eq!(outcome.decided_by, None, "Haiku alone is not trusted");
        assert_eq!(outcome.suggestion.candidates, vec![2, 1, 3]);
    }

    #[test]
    fn a_newer_request_stops_the_older_one() {
        let models = Scripted::default();
        let workspaces = registry();
        let config = all_on();
        let request = PickRequest {
            input: PickInput {
                text: VAGUE,
                workspaces: &workspaces,
                examples: &[],
            },
            all: &workspaces,
            apple: None,
            config: &config,
            now_ms: 0,
        };
        let outcome = run(&request, &|_| Some("ts-key".into()), &models, &|| false);
        assert!(outcome.superseded);
        assert!(models.asked().is_empty());
        assert_eq!(outcome.suggestion.candidates, vec![1, 2, 3]);
    }

    fn service(models: Arc<Scripted>, typesafe: Option<&str>) -> PickerService {
        let store = Arc::new(match typesafe {
            Some(key) => MemorySecret::with(key),
            None => MemorySecret::default(),
        });
        let keys = Arc::new(ApiKeys::new(
            Arc::new(FakeHttp::default()),
            vec![
                (Provider::TypeSafe, store as Arc<dyn SecretStore>),
                (Provider::Anthropic, Arc::new(MemorySecret::default())),
            ],
        ));
        PickerService::new(models, keys)
    }

    fn request<'a>(
        workspaces: &'a [Workspace],
        examples: &'a [Example],
        config: &'a PickerConfig,
    ) -> PickRequest<'a> {
        PickRequest {
            input: PickInput {
                text: VAGUE,
                workspaces,
                examples,
            },
            all: workspaces,
            apple: None,
            config,
            now_ms: 1_000,
        }
    }

    #[test]
    fn the_service_remembers_failures_for_reglages_and_reuses_answers() {
        let models = Arc::new(Scripted {
            claude_code: true,
            ..Scripted::default()
        });
        *models.jev.lock().unwrap() = Some(Err(StepError::KeyRefused));
        *models.haiku_cli.lock().unwrap() = Some(Ok("w2".into()));
        let service = service(models.clone(), Some("ts-key"));
        let workspaces = registry();
        let config = PickerConfig {
            ollama: false,
            apple: false,
            ..all_on()
        };
        let (outcome, changed) = service.pick(&request(&workspaces, &[], &config));
        assert!(changed);
        assert_eq!(outcome.suggestion.candidates[0], 2);
        let steps = service.steps(&config);
        assert_eq!(
            steps.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            [
                "Mots-clés",
                "Modèle d'Apple",
                "Jev (TypeSafe)",
                "Claude Haiku",
                "Ollama"
            ]
        );
        assert_eq!(steps[2].detail, "Jev indisponible : clé refusée.");
        assert!(steps[2].enabled && steps[2].available);
        assert!(
            steps[3]
                .detail
                .starts_with("Sans clé Anthropic : par Claude Code (claude -p)")
        );
        assert!(!steps[4].enabled);
        assert_eq!(
            service.keys.view(Provider::TypeSafe).status,
            "Clé refusée par TypeSafe au dernier choix du projet."
        );

        // A failed cascade is not kept: asked again (Jev now answers, probably enough).
        *models.jev.lock().unwrap() = Some(Ok(jev_answer(Some(3), &[(3, 0.9)])));
        let (outcome, changed) = service.pick(&request(&workspaces, &[], &config));
        assert!(changed, "Jev works again");
        assert_eq!(outcome.decided_by, Some(Step::Jev));
        assert_eq!(
            service.steps(&config)[2].detail,
            "La demande et la liste des workspaces partent chez TypeSafe. Présélection à partir de 80 % de probabilité."
        );
        assert_eq!(
            service.keys.view(Provider::TypeSafe).status,
            "Enregistrée dans le trousseau."
        );
        // Same text, same everything: from memory, no call.
        let asked = models.asked().len();
        let (again, changed) = service.pick(&request(&workspaces, &[], &config));
        assert!(!changed);
        assert_eq!(again, outcome);
        assert_eq!(models.asked().len(), asked);
        // A new correction changes the input: asked again.
        let examples = [Example {
            request: "Export".into(),
            workspace_id: 1,
        }];
        let _ = service.pick(&request(&workspaces, &examples, &config));
        assert!(models.asked().len() > asked);
    }

    #[test]
    fn steps_say_what_leaves_the_machine() {
        let service = service(Arc::new(Scripted::default()), None);
        service.keys.warm_up();
        let config = PickerConfig {
            apple: true,
            ..all_on()
        };
        assert!(service.set_apple_available(true));
        assert!(!service.set_apple_available(true));
        let steps = service.steps(&config);
        assert!(steps[0].enabled && steps[0].available);
        if cfg!(target_os = "macos") {
            assert!(steps[1].detail.contains("rien ne sort du Mac"));
        }
        assert!(!steps[2].available);
        assert_eq!(
            steps[2].detail,
            "Clé TypeSafe à enregistrer dans Clés API. Sans clé, rien n'est envoyé."
        );
        assert!(!steps[3].available);
        assert_eq!(
            steps[3].detail,
            "Aucune clé Anthropic, et Claude Code introuvable."
        );
        assert!(steps[4].detail.contains("llama3.2:3b"));
        assert!(steps[4].detail.contains("rien ne sort de la machine"));
    }
}
