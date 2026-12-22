//! « Dictée » in the chat's composer, for Windows and Linux. The microphone is read here with
//! cpal (WASAPI on Windows; ALSA on Linux, which PulseAudio and PipeWire serve); everything else
//! is the core's: the conversion to what the engines take (`dictation::audio::Converter`), the
//! cloud engine chosen in Réglages › Dictée, « Relecture par Haiku », and where the text goes in
//! the draft (`dictation::splice`). Only a click or Ctrl Maj D starts it; the text goes into the
//! field and nothing is sent: the user sends with ↩, as any message.
//!
//! Why cpal rather than the web view's `getUserMedia`: WebKitGTK (Linux) ships with its media
//! streams switched off, denies a page's microphone request that the app does not answer (Tauri
//! gives no way to answer it), and needs GStreamer's capture plugins on the machine. cpal reads
//! the system's own audio interface on both systems, the same way, and the samples never cross
//! into the web view.

use crate::commands::{CommandResult, core, off_main};
use crate::desktop::Mirador;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};
use mirador_core::dictation::{DictationError, Engine, audio, splice};
use mirador_core::i18n::translate;
use mirador_core::{tr, tr_key};
use mirador_ffi as ffi;
use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::State;

/// Apple's engine is the Mac's: here, a cloud engine is chosen in Réglages › Dictée. These
/// texts are French keys, translated when shown.
const APPLE_ELSEWHERE: &str = tr_key!(
    "Sur ce système, la dictée passe par ElevenLabs ou Wispr Flow : moteur à choisir dans Réglages › Dictée."
);
const NO_MICROPHONE: &str = tr_key!("Aucun micro trouvé.");
const UNREADABLE: &str = tr_key!("Le son du micro n’est pas lisible.");
const NOT_RECORDING: &str = tr_key!("Aucune dictée en cours.");
/// How long the microphone may take to open.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
/// The keychain is read once, in the background: how long the first dictation waits for it.
const KEYCHAIN_WAIT: Duration = Duration::from_millis(1500);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// MARK: - What the core says

/// Where an issue of the dictation is fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DictationFix {
    /// Réglages › Clés API: the engine's key.
    ApiKeys,
    /// Réglages › Dictée: the engine.
    Dictation,
}

/// What a dictation needs before it starts, in the core's words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationSetupView {
    /// « ElevenLabs Scribe ».
    pub engine_name: String,
    /// Why it cannot run here; `None` when it can.
    pub unavailable: Option<String>,
    pub fix: Option<DictationFix>,
    /// « Relecture par Haiku » runs after each dictation (switched on, Anthropic key saved).
    pub reviews: bool,
    /// The recording stops by itself after this long.
    pub max_seconds: u32,
}

fn engine(view: ffi::DictationEngine) -> Engine {
    match view {
        ffi::DictationEngine::Apple => Engine::Apple,
        ffi::DictationEngine::ElevenLabs => Engine::ElevenLabs,
        ffi::DictationEngine::WisprFlow => Engine::WisprFlow,
    }
}

/// The chosen engine against Réglages › Dictée: Apple's runs on the Mac only, a cloud one needs
/// its key.
fn setup_view(
    chosen: ffi::DictationEngine,
    setting: &ffi::DictationSettingView,
) -> DictationSetupView {
    let choice = setting.engines.iter().find(|e| e.engine == chosen);
    let core_engine = engine(chosen);
    let (unavailable, fix) = match (core_engine.provider(), choice) {
        (None, _) => (
            Some(translate(APPLE_ELSEWHERE)),
            Some(DictationFix::Dictation),
        ),
        (Some(_), Some(choice)) if choice.available => (None, None),
        (Some(provider), _) => (
            Some(DictationError::MissingKey(provider).message()),
            Some(DictationFix::ApiKeys),
        ),
    };
    DictationSetupView {
        engine_name: choice.map_or_else(|| core_engine.name().to_string(), |c| c.name.clone()),
        unavailable,
        fix,
        reviews: setting.review_active,
        max_seconds: setting.max_seconds,
    }
}

/// Before the microphone opens (and when the chat opens, so that the keychain is read by the
/// first click): the engine, whether it can run, the review, the longest recording.
#[tauri::command]
pub async fn dictation_setup(mirador: State<'_, Mirador>) -> CommandResult<DictationSetupView> {
    off_main(&mirador, |core| {
        let chosen = core.settings()?.dictation_engine;
        let started = Instant::now();
        loop {
            let view = setup_view(chosen, &core.dictation_setting());
            // The first reading of the keychain may still be under way.
            if view.fix != Some(DictationFix::ApiKeys) || started.elapsed() >= KEYCHAIN_WAIT {
                return Ok(view);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    })
    .await
}

// MARK: - The microphone

/// The dictation's recording: one at a time (Tauri state).
#[derive(Default)]
pub struct Microphone {
    recording: Mutex<Option<Recording>>,
}

impl Microphone {
    fn take(&self) -> Option<Recording> {
        lock(&self.recording).take()
    }
}

/// A recording under way. cpal's streams stay on the thread that made them: that thread holds
/// it until told to stop.
struct Recording {
    stop: mpsc::Sender<()>,
    thread: JoinHandle<()>,
    shared: Arc<Shared>,
}

/// What the audio thread writes and the commands read.
struct Shared {
    converter: Mutex<Option<audio::Converter>>,
    /// The last buffer's loudness, 0 to 1 (an `f32`'s bits).
    level: AtomicU32,
    /// The stream failed (the microphone unplugged…).
    failure: Mutex<Option<String>>,
}

impl Recording {
    /// Opens the default microphone and starts recording; returns once it records.
    fn open() -> Result<Self, String> {
        let shared = Arc::new(Shared {
            converter: Mutex::new(None),
            level: AtomicU32::new(0),
            failure: Mutex::new(None),
        });
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (stop, stopped) = mpsc::channel::<()>();
        let held = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("mirador-microphone".into())
            .spawn(move || {
                let stream = match stream(&held) {
                    Ok(stream) => stream,
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                        return;
                    }
                };
                if let Err(error) = stream.play() {
                    let _ = ready_tx.send(Err(describe(&error)));
                    return;
                }
                let _ = ready_tx.send(Ok(()));
                // Until « stop », or the recording dropped.
                let _ = stopped.recv();
                drop(stream);
            })
            .map_err(|e| tr!("Micro indisponible : {0}", e))?;
        match ready_rx.recv_timeout(OPEN_TIMEOUT) {
            Ok(Ok(())) => Ok(Self {
                stop,
                thread,
                shared,
            }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(RecvTimeoutError::Timeout) => {
                drop(stop);
                Err(tr!("Le micro ne répond pas.").to_string())
            }
            Err(RecvTimeoutError::Disconnected) => Err(translate(UNREADABLE)),
        }
    }

    fn level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    /// Stops the microphone: the recording, as the engines take it; the stream's failure when
    /// nothing was recorded.
    fn finish(self) -> Result<Vec<u8>, String> {
        let _ = self.stop.send(());
        let _ = self.thread.join();
        let pcm = lock(&self.shared.converter)
            .take()
            .map(audio::Converter::finish)
            .unwrap_or_default();
        match lock(&self.shared.failure).take() {
            Some(failure) if pcm.is_empty() => Err(failure),
            _ => Ok(pcm),
        }
    }

    /// Stops the microphone, the recording dropped.
    fn cancel(self) {
        let _ = self.stop.send(());
        let _ = self.thread.join();
    }
}

/// The default input device, in its own format; each buffer goes to the core's converter.
fn stream(shared: &Arc<Shared>) -> Result<cpal::Stream, String> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or_else(|| translate(NO_MICROPHONE))?;
    let supported = device.default_input_config().map_err(|e| describe(&e))?;
    let config = supported.config();
    let converter = audio::Converter::new(config.sample_rate, config.channels)
        .ok_or_else(|| translate(UNREADABLE))?;
    *lock(&shared.converter) = Some(converter);
    let shared = Arc::clone(shared);
    match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, config, shared),
        SampleFormat::I16 => build::<i16>(&device, config, shared),
        SampleFormat::I32 => build::<i32>(&device, config, shared),
        SampleFormat::U16 => build::<u16>(&device, config, shared),
        SampleFormat::I8 => build::<i8>(&device, config, shared),
        SampleFormat::U8 => build::<u8>(&device, config, shared),
        SampleFormat::F64 => build::<f64>(&device, config, shared),
        _ => Err(translate(UNREADABLE)),
    }
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let failures = Arc::clone(&shared);
    let mut buffer: Vec<f32> = Vec::new();
    device
        .build_input_stream::<T, _, _>(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                buffer.clear();
                buffer.extend(data.iter().map(|s| f32::from_sample_(*s)));
                shared
                    .level
                    .store(audio::level(&buffer).to_bits(), Ordering::Relaxed);
                if let Some(converter) = lock(&shared.converter).as_mut() {
                    converter.push(&buffer);
                }
            },
            move |error| {
                // A glitch is not a failure: the recording goes on.
                if matches!(error.kind(), ErrorKind::Xrun | ErrorKind::DeviceChanged) {
                    return;
                }
                eprintln!("mirador: microphone: {error}");
                lock(&failures.failure).get_or_insert_with(|| describe(&error));
            },
            None,
        )
        .map_err(|e| describe(&e))
}

/// The microphone's failure, in a sentence for under the composer (the system's words go to
/// the log).
fn describe(error: &cpal::Error) -> String {
    eprintln!("mirador: microphone: {error}");
    match error.kind() {
        ErrorKind::PermissionDenied => tr!("Micro refusé à Mirador : l’accès se donne dans les réglages de confidentialité du système.").to_string(),
        ErrorKind::DeviceNotAvailable => tr!("Micro débranché ou indisponible.").to_string(),
        ErrorKind::DeviceBusy => tr!("Micro occupé par une autre application.").to_string(),
        ErrorKind::HostUnavailable => tr!("Aucun service audio ne répond sur ce système.").to_string(),
        ErrorKind::UnsupportedConfig => translate(UNREADABLE),
        _ => tr!("Micro indisponible.").to_string(),
    }
}

/// The microphone button or Ctrl Maj D: the recording starts (one at a time).
#[tauri::command]
pub async fn dictation_start(microphone: State<'_, Microphone>) -> CommandResult<()> {
    if let Some(previous) = microphone.take() {
        previous.cancel();
    }
    let recording = tauri::async_runtime::spawn_blocking(Recording::open)
        .await
        .map_err(|e| e.to_string())??;
    if let Some(previous) = lock(&microphone.recording).replace(recording) {
        previous.cancel();
    }
    Ok(())
}

/// The voice's loudness now, 0 to 1, for the meter; 0 when nothing records.
#[tauri::command]
pub fn dictation_level(microphone: State<'_, Microphone>) -> f32 {
    lock(&microphone.recording)
        .as_ref()
        .map_or(0.0, Recording::level)
}

/// What the recording gave: the text, or why there is none (and where that is fixed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum TranscriptView {
    Text {
        text: String,
    },
    Issue {
        message: String,
        fix: Option<DictationFix>,
    },
}

fn issue(message: String) -> TranscriptView {
    // The core's sentences name the tab where a key is fixed, in the interface's language.
    let fix = message
        .contains(tr!("Clés API"))
        .then_some(DictationFix::ApiKeys);
    TranscriptView::Issue { message, fix }
}

/// The button again, ↩, Échap or the time limit: the microphone stops, and the chosen engine
/// turns the recording into text (`language`: the system's, « fr-FR »). Waits on the network.
#[tauri::command]
pub async fn dictation_stop(
    mirador: State<'_, Mirador>,
    microphone: State<'_, Microphone>,
    language: String,
) -> CommandResult<TranscriptView> {
    let recording = microphone.take().ok_or_else(|| translate(NOT_RECORDING))?;
    let core = core(&mirador);
    tauri::async_runtime::spawn_blocking(move || {
        let pcm = match recording.finish() {
            Ok(pcm) => pcm,
            Err(failure) => return issue(failure),
        };
        let core = match core {
            Ok(core) => core,
            Err(error) => return issue(error),
        };
        match core.transcribe_dictation(pcm, language) {
            Ok(text) => TranscriptView::Text { text },
            Err(error) => issue(error.to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// Annuler, or the chat goes away before the microphone opened: nothing is kept.
#[tauri::command]
pub fn dictation_cancel(microphone: State<'_, Microphone>) {
    if let Some(recording) = microphone.take() {
        recording.cancel();
    }
}

// MARK: - The text

/// What « Relecture par Haiku » gave: the corrected text, or the raw one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationReviewView {
    pub text: String,
    /// Haiku answered and its text was kept (it may equal the raw one).
    pub reviewed: bool,
}

/// « Relecture par Haiku » on the dictated text, when switched on with a key; the raw text
/// otherwise or on any failure. Waits on the network (15 s at most).
#[tauri::command]
pub async fn dictation_review(
    mirador: State<'_, Mirador>,
    text: String,
) -> CommandResult<DictationReviewView> {
    off_main(&mirador, move |core| {
        let review = core.review_dictation(text);
        Ok(DictationReviewView {
            text: review.text,
            reviewed: review.reviewed,
        })
    })
    .await
}

/// A draft with a dictated text in it (core `dictation::splice`), offsets in UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplicedView {
    pub draft: String,
    /// Where the text went, the spaces added around it included; the caret goes to `end`.
    pub start: usize,
    pub end: usize,
}

fn spliced(view: splice::Spliced) -> SplicedView {
    SplicedView {
        draft: view.draft,
        start: view.start,
        end: view.end,
    }
}

/// The dictated `text` in place of the field's selection (`start..end`, the caret when empty),
/// spaced from the words around it.
#[tauri::command]
pub fn dictation_insert(draft: String, start: usize, end: usize, text: String) -> SplicedView {
    spliced(splice::insert(&draft, start, end, &text))
}

/// The dictated `text` at the end of `draft`: the field it started in is gone.
#[tauri::command]
pub fn dictation_append(draft: String, text: String) -> String {
    splice::appended(&text, &draft)
}

/// The reviewed `text` in place of the dictated one (`start..end`), if the draft still has
/// `expected` there; `None` when the user changed it meanwhile.
#[tauri::command]
pub fn dictation_replace(
    draft: String,
    start: usize,
    end: usize,
    expected: String,
    text: String,
) -> Option<SplicedView> {
    splice::replace(&draft, start, end, &expected, &text).map(spliced)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(eleven_available: bool) -> ffi::DictationSettingView {
        let engine = |engine, name: &str, available| ffi::DictationEngineView {
            engine,
            name: name.to_string(),
            summary: String::new(),
            detail: String::new(),
            available,
            key: None,
        };
        ffi::DictationSettingView {
            engines: vec![
                engine(ffi::DictationEngine::Apple, "Apple sur le Mac", true),
                engine(
                    ffi::DictationEngine::ElevenLabs,
                    "ElevenLabs Scribe",
                    eleven_available,
                ),
                engine(ffi::DictationEngine::WisprFlow, "Wispr Flow", false),
            ],
            review_title: "Relecture par Haiku".into(),
            review_detail: String::new(),
            review_available: true,
            review_active: true,
            superwhisper_note: String::new(),
            max_seconds: 300,
        }
    }

    #[test]
    fn apple_s_engine_is_the_mac_s() {
        let view = setup_view(ffi::DictationEngine::Apple, &setting(true));
        assert_eq!(view.unavailable.as_deref(), Some(APPLE_ELSEWHERE));
        assert_eq!(view.fix, Some(DictationFix::Dictation));
    }

    #[test]
    fn a_cloud_engine_needs_its_key() {
        let ready = setup_view(ffi::DictationEngine::ElevenLabs, &setting(true));
        assert_eq!(ready.unavailable, None);
        assert_eq!(ready.engine_name, "ElevenLabs Scribe");
        assert!(ready.reviews);
        assert_eq!(ready.max_seconds, 300);
        let missing = setup_view(ffi::DictationEngine::WisprFlow, &setting(true));
        assert_eq!(
            missing.unavailable.as_deref(),
            Some("Dictée avec Wispr Flow : clé à enregistrer dans Réglages › Clés API.")
        );
        assert_eq!(missing.fix, Some(DictationFix::ApiKeys));
    }

    #[test]
    fn a_refused_key_points_to_the_keys() {
        assert_eq!(
            issue("Clé refusée par ElevenLabs : à vérifier dans Réglages › Clés API.".into()),
            TranscriptView::Issue {
                message: "Clé refusée par ElevenLabs : à vérifier dans Réglages › Clés API.".into(),
                fix: Some(DictationFix::ApiKeys),
            }
        );
        let json = serde_json::to_value(issue("Aucune parole reconnue.".into())).unwrap();
        assert_eq!(json["kind"], "issue");
        assert_eq!(json["fix"], serde_json::Value::Null);
    }

    #[test]
    fn the_text_goes_where_the_caret_was() {
        let view = dictation_insert("Corrige le bug".into(), 7, 7, "vite".into());
        assert_eq!(view.draft, "Corrige vite le bug");
        assert_eq!((view.start, view.end), (7, 12));
        assert_eq!(
            dictation_append("Corrige".into(), "vite".into()),
            "Corrige vite"
        );
        let reviewed = dictation_replace(
            view.draft.clone(),
            view.start,
            view.end,
            " vite".into(),
            "rapidement".into(),
        )
        .unwrap();
        assert_eq!(reviewed.draft, "Corrige rapidement le bug");
        assert_eq!(
            dictation_replace(view.draft, 0, 4, "autre".into(), "x".into()),
            None
        );
    }
}
